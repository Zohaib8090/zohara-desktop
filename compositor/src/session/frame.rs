//! The frame this compositor draws around a window whose program leaves that to it (`xdg-decoration`): a title bar with
//! the title and the minimise, maximise and close buttons, and a thin border. Each has a size of its own in the preset
//! (`[ui.titlebar]`, `[ui.buttons]`, `[ui.border]`), and `[windows] buttons` says on which side the buttons are.
//! A program that draws its own title bar keeps it.

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use smithay::{
    backend::input::TouchSlot,
    desktop::Window,
    reexports::calloop::timer::{TimeoutAction, Timer},
    input::{
        pointer::{CursorIcon, CursorImageStatus, Focus, GrabStartData as PointerStart},
        touch::GrabStartData as TouchStart,
    },
    reexports::wayland_protocols::xdg::{
        decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as DecoMode, shell::server::xdg_toplevel::ResizeEdge,
    },
    utils::{Logical, Point, Rectangle, SERIAL_COUNTER},
    wayland::shell::xdg::{ToplevelSurface, decoration::XdgDecorationHandler},
};

use crate::{
    grabs::{MoveSurfaceGrab, Resize, ResizeSurfaceGrab, TouchMoveSurfaceGrab, TouchResizeSurfaceGrab},
    sizes::Look,
    state::State,
    windows::{self, Hit, Mode, Target},
};

pub mod buttons;
mod desktop_menu;
mod displays;
mod menu;
mod overview;
pub mod layouts;
mod picture;
pub mod size_label;
mod switcher;
mod switcher_grid;
pub use desktop_menu::{DesktopMenus, draw as draw_desktop_menu};
pub use displays::{DisplayPanel, draw as draw_displays};
pub use layouts::{Picker, Strip, draw as draw_layouts};
pub use menu::{MenuKey, WindowMenu, draw as draw_menu};
mod side_panel;
pub use overview::{Overview, OverviewKey, draw as draw_overview};
pub use switcher::{Held, Switcher, SwitcherKey, draw as draw_switcher, of_program, own_of_staying};
pub use buttons::Button;
use buttons::Row;
pub use picture::{Pictures, elements, elements_of};
use picture::{Rgb, blend};

const BTN_LEFT: u32 = 0x110;
/// How near to a corner a hold on an edge takes both edges.
const CORNER: i32 = 16;
/// The least width of the strip along an edge that resizes, however thin the border is.
const GRIP: i32 = 6;
/// A title bar held and moved less than this was only clicked or tapped.
const DRAG_POINTER: f64 = 6.0;
pub(crate) const DRAG_FINGER: f64 = 12.0;
const DOUBLE: Duration = Duration::from_millis(500);
pub(crate) const LONG_PRESS: Duration = Duration::from_millis(600);
/// The width of title bar kept free of buttons, to take hold of the window by.
const HOLD: i32 = 40;

/// The least title bar, window button and room between buttons in tablet mode, in points.
const TOUCH_TITLE: i32 = 44;
const TOUCH_BUTTON: i32 = 32;
const TOUCH_SPACING: i32 = 12;

/// The sizes of a frame, in points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Metrics {
    pub title: i32,
    pub text: i32,
    pub button: i32,
    pub spacing: i32,
    pub border: i32,
    /// The buttons at each end of the title bar.
    pub left: Row,
    pub right: Row,
    pub light: bool,
    /// Room around snapped windows.
    pub gap: i32,
    /// What a new window is asked to be; 0 leaves that side to the program.
    pub new_size: (i32, i32),
    /// The window menu.
    pub menu: menu::MenuMetrics,
}

impl From<&Look> for Metrics {
    fn from(look: &Look) -> Self {
        let sizes = &look.sizes;
        let title = sizes.titlebar.height.map_or(32, i32::from);
        let (left, right) = match (&sizes.buttons.left, &sizes.buttons.right) {
            // neither listed: the usual three, on the side the preset names
            (None, None) if look.buttons_left => (buttons::row(&["close", "minimise", "maximise"]), Row::default()),
            (None, None) => (Row::default(), buttons::row(&["minimise", "maximise", "close"])),
            (left, right) => (buttons::row(left.as_deref().unwrap_or_default()), buttons::row(right.as_deref().unwrap_or_default())),
        };
        Self {
            title,
            text: sizes.titlebar.text.map_or(13, i32::from),
            // never taller than the bar they sit in
            button: sizes.buttons.size.map_or(20, i32::from).min(title - 4),
            spacing: sizes.buttons.spacing.map_or(8, i32::from),
            border: sizes.border.width.map_or(1, i32::from),
            left,
            right,
            gap: sizes.window.gap.map_or(0, i32::from),
            new_size: (sizes.window.width.map_or(0, i32::from), sizes.window.height.map_or(0, i32::from)),
            light: look.light,
            menu: menu::MenuMetrics::from(&sizes.window_menu),
        }
    }
}

impl Metrics {
    /// The sizes at a text size (`text_size`): the title's text grows with it, and the bar grows to keep the text whole.
    /// At 1 nothing changes.
    pub fn at_text(self, factor: f64) -> Self {
        if factor == 1.0 {
            return self;
        }
        let text = (f64::from(self.text) * factor).round() as i32;
        Self { title: self.title.max(grown(text)), text, menu: self.menu.at_text(factor), ..self }
    }

    /// The sizes in tablet mode: a title bar and buttons a finger can hit.
    pub fn for_touch(self) -> Self {
        let title = self.title.max(TOUCH_TITLE);
        Self { title, button: self.button.max(TOUCH_BUTTON).min(title - 4), spacing: self.spacing.max(TOUCH_SPACING), ..self }
    }
}

/// A bar tall enough for text of this size: a little more than its height.
pub fn grown(text: i32) -> i32 {
    (f64::from(text) * 1.6).ceil() as i32
}

/// The room a frame takes on each side of a window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Insets {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Insets {
    /// What is left of `area` for the window itself.
    pub fn inside(&self, area: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
        Rectangle::new(
            (area.loc.x + self.left, area.loc.y + self.top).into(),
            ((area.size.w - self.left - self.right).max(1), (area.size.h - self.top - self.bottom).max(1)).into(),
        )
    }
}

/// A full-screen window has no frame; a maximised or snapped one has its title bar only.
pub fn insets(metrics: &Metrics, mode: Mode) -> Insets {
    let border = if mode == Mode::Normal { metrics.border } else { 0 };
    match mode {
        Mode::Fullscreen => Insets::default(),
        _ => Insets { left: border, top: metrics.title + border, right: border, bottom: border },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Title,
    Button(&'static Button),
    Edge(ResizeEdge),
}

/// Where the pieces of one frame are, on the desktop.
#[derive(Debug, Clone)]
pub struct Layout {
    pub client: Rectangle<i32, Logical>,
    pub title: Rectangle<i32, Logical>,
    pub buttons: Vec<(&'static Button, Rectangle<i32, Logical>)>,
    /// Width taken by the buttons at each end of the title bar.
    pub taken: (i32, i32),
    /// Width of the border; 0 when maximised or snapped.
    pub border: i32,
    resizable: bool,
    spacing: i32,
}

impl Layout {
    pub fn new(metrics: &Metrics, client: Rectangle<i32, Logical>, mode: Mode) -> Option<Self> {
        if mode == Mode::Fullscreen {
            return None;
        }
        let title = Rectangle::new((client.loc.x, client.loc.y - metrics.title).into(), (client.size.w, metrics.title).into());
        let (size, step) = (metrics.button, metrics.button + metrics.spacing);
        let y = title.loc.y + (title.size.h - size) / 2;
        // each side from its outer end inwards
        let left: Vec<_> = metrics.left.iter().flatten().copied().collect();
        let right: Vec<_> = metrics.right.iter().rev().flatten().copied().collect();
        // a narrow window has room for only some: the essential ones first, then from the outer ends
        let mut room = (title.size.w - HOLD - 2 * metrics.spacing).max(0) / step.max(1);
        let mut kept: Vec<&'static Button> = Vec::new();
        for essential in [true, false] {
            for button in right.iter().chain(&left).filter(|b| b.essential == essential) {
                if (room > 0 || essential) && !kept.contains(button) {
                    kept.push(button);
                    room -= 1;
                }
            }
        }
        let mut placed = Vec::new();
        let mut taken = [0, 0];
        for (end, side) in [&left, &right].into_iter().enumerate() {
            let mut at = 0;
            for button in side.iter().copied().filter(|b| kept.contains(b)) {
                if placed.iter().any(|(other, _)| *other == button) {
                    continue;
                }
                let from_end = metrics.spacing + at * step;
                at += 1;
                let x = if end == 0 { title.loc.x + from_end } else { title.loc.x + title.size.w - from_end - size };
                placed.push((button, Rectangle::new((x, y).into(), (size, size).into())));
            }
            if at > 0 {
                taken[end] = metrics.spacing + at * step;
            }
        }
        let resizable = mode == Mode::Normal;
        Some(Self {
            client,
            title,
            buttons: placed,
            taken: (taken[0], taken[1]),
            border: if resizable { metrics.border } else { 0 },
            resizable,
            spacing: metrics.spacing,
        })
    }

    /// All that is drawn of the window: its content, title bar and border. The room beside it where an edge can be
    /// taken is not.
    pub fn outer(&self) -> Rectangle<i32, Logical> {
        let b = self.border;
        Rectangle::new(
            (self.title.loc.x - b, self.title.loc.y - b).into(),
            (self.title.size.w + 2 * b, self.title.size.h + self.client.size.h + 2 * b).into(),
        )
    }

    /// Which piece is at `pos`; nothing inside the window itself.
    pub fn part_at(&self, pos: Point<f64, Logical>) -> Option<Part> {
        if self.client.to_f64().contains(pos) {
            return None;
        }
        let (x, y) = (pos.x.floor() as i32, pos.y.floor() as i32);
        let (left, right) = (self.client.loc.x, self.client.loc.x + self.client.size.w);
        let (top, bottom) = (self.title.loc.y, self.client.loc.y + self.client.size.h);
        let grip = if self.resizable { self.border.max(GRIP) } else { 0 };
        let above = if self.resizable { self.border.max(3) } else { 0 };
        if x < left - grip || x >= right + grip || y < top - above || y >= bottom + grip {
            return None;
        }
        // a button takes half of the room beside it too, but nothing outside the bar
        let more = self.spacing / 2;
        for &(button, area) in &self.buttons {
            let wide = Rectangle::<i32, Logical>::new((area.loc.x - more, top).into(), (area.size.w + 2 * more, self.title.size.h).into());
            if wide.contains((x, y)) && self.title.contains((x, y)) {
                return Some(Part::Button(button));
            }
        }
        if self.resizable {
            let mut l = x < left;
            let mut r = x >= right;
            let mut t = y < top + 3;
            let mut b = y >= bottom;
            // near a corner both edges are taken
            if l || r {
                t |= y < top + CORNER;
                b |= y >= bottom - CORNER;
            }
            if t || b {
                l |= x < left + CORNER;
                r |= x >= right - CORNER;
            }
            let edge = match (t, b, l, r) {
                (true, _, true, _) => Some(ResizeEdge::TopLeft),
                (true, _, _, true) => Some(ResizeEdge::TopRight),
                (_, true, true, _) => Some(ResizeEdge::BottomLeft),
                (_, true, _, true) => Some(ResizeEdge::BottomRight),
                (true, ..) => Some(ResizeEdge::Top),
                (_, true, ..) => Some(ResizeEdge::Bottom),
                (_, _, true, _) => Some(ResizeEdge::Left),
                (_, _, _, true) => Some(ResizeEdge::Right),
                _ => None,
            };
            if let Some(edge) = edge {
                return Some(Part::Edge(edge));
            }
        }
        self.title.contains((x, y)).then_some(Part::Title)
    }
}

/// A pointer button or a finger held on a frame.
struct Press {
    /// `None` for the pointer.
    finger: Option<TouchSlot>,
    window: Window,
    part: Part,
    at: Point<f64, Logical>,
}

/// What the compositor keeps about frames.
pub struct Frames {
    pub metrics: Metrics,
    /// The preset's look, kept so that the metrics can be made again at another text size.
    look: Look,
    /// Tablet mode: larger title bars.
    tablet: bool,
    /// The text size in use, as a factor (`text_size`).
    pub text: f64,
    press: Option<Press>,
    last_click: Option<(Window, Instant)>,
    /// Counts the holds, so that a late long press is for the right one.
    presses: u64,
    /// The pointer shows what a frame under it does.
    own_cursor: bool,
    /// The maximise button under the pointer, with the count of the rest on it (see `maximise_hover`).
    pub hover: Option<(Window, u64)>,
    pub hovers: u64,
    pub pictures: Pictures,
}

impl Frames {
    pub fn new() -> Self {
        Self { metrics: Metrics::from(&Look::default()), look: Look::default(), text: 1.0, tablet: false, press: None, last_click: None, presses: 0, own_cursor: false, hover: None, hovers: 0, pictures: Pictures::new() }
    }

    /// Takes the preset's look; true when the frames changed.
    pub fn set_look(&mut self, look: &Look) -> bool {
        self.look = look.clone();
        self.remake()
    }

    /// Takes the size of all text; true when the frames changed.
    pub fn set_text_size(&mut self, factor: f64) -> bool {
        self.text = factor;
        self.remake()
    }

    /// Enters or leaves tablet mode's sizes; true when the frames changed.
    pub fn set_tablet(&mut self, on: bool) -> bool {
        self.tablet = on;
        self.remake()
    }

    /// The sizes from the look, the text size and tablet mode.
    fn remake(&mut self) -> bool {
        let metrics = Metrics::from(&self.look).at_text(self.text);
        let metrics = if self.tablet { metrics.for_touch() } else { metrics };
        let changed = metrics != self.metrics;
        self.metrics = metrics;
        changed
    }

    /// Forgets anything held, as when the screen locks.
    pub fn let_go(&mut self) {
        self.press = None;
        self.last_click = None;
    }

    pub fn let_go_of_fingers(&mut self) {
        if self.press.as_ref().is_some_and(|p| p.finger.is_some()) {
            self.press = None;
        }
    }
}

/// Whether the program left the frame to us.
pub fn framed(window: &Window) -> bool {
    window.toplevel().is_some_and(|t| t.with_pending_state(|s| s.decoration_mode) == Some(DecoMode::ServerSide))
}

fn cursor_for(part: Part) -> CursorIcon {
    match part {
        Part::Edge(ResizeEdge::Top) => CursorIcon::NResize,
        Part::Edge(ResizeEdge::Bottom) => CursorIcon::SResize,
        Part::Edge(ResizeEdge::Left) => CursorIcon::WResize,
        Part::Edge(ResizeEdge::Right) => CursorIcon::EResize,
        Part::Edge(ResizeEdge::TopLeft) => CursorIcon::NwResize,
        Part::Edge(ResizeEdge::TopRight) => CursorIcon::NeResize,
        Part::Edge(ResizeEdge::BottomLeft) => CursorIcon::SwResize,
        Part::Edge(ResizeEdge::BottomRight) => CursorIcon::SeResize,
        _ => CursorIcon::Default,
    }
}

impl State {
    /// The room around this window that its frame takes in the given state.
    pub fn insets(&self, window: &Window, mode: Mode) -> Insets {
        if framed(window) { insets(&self.frames.metrics, mode) } else { Insets::default() }
    }

    /// The frame of a window that is on the screen.
    pub fn frame_of(&self, window: &Window) -> Option<Layout> {
        self.frame_at_place(window, self.space.element_location(window)?)
    }

    /// The frame a window has when it stands at `at`: also for one that is drawn while it is not on the screen.
    pub fn frame_at_place(&self, window: &Window, at: Point<i32, Logical>) -> Option<Layout> {
        if !framed(window) || !windows::has_picture(window.toplevel()?.wl_surface()) {
            return None;
        }
        Layout::new(&self.frames.metrics, Rectangle::new(at, window.geometry().size), windows::mode(window))
    }

    /// The radius of this frame's outer corners, in points: none for a maximised or snapped window, and never more
    /// than the title bar and border leave room for.
    pub fn corner_radius(&self, window: &Window, layout: &Layout) -> i32 {
        // a window rule's radius first
        let set = windows::corner_radius_of(window).or(self.config.appearance.corner_radius).unwrap_or(8);
        let set = i32::from(set.min(24));
        if layout.border == 0 {
            return 0;
        }
        set.min(layout.title.size.h + layout.border).min(layout.title.size.w / 2)
    }

    /// The piece of a frame that is on top at a point.
    pub fn frame_at(&self, pos: Point<f64, Logical>) -> Option<(Window, Part)> {
        // the overview covers the frames
        if self.lock.locked || self.overview.is_some() {
            return None;
        }
        match self.hit(pos) {
            Some(Hit { target: Target::Frame(window, part), .. }) => Some((window, part)),
            _ => None,
        }
    }

    /// A press of the main button, or a finger put down, on a frame. The window already has the keyboard.
    pub fn frame_press(&mut self, window: Window, part: Part, at: Point<f64, Logical>, finger: Option<TouchSlot>) {
        self.frames.press = None;
        match part {
            Part::Edge(edge) => self.resize_by_frame(window, edge, at, finger),
            Part::Title => {
                let again = self.frames.last_click.take().is_some_and(|(w, when)| w == window && when.elapsed() < self.config.double_click().unwrap_or(DOUBLE));
                if again {
                    match windows::mode(&window) {
                        Mode::Maximized => self.unmaximize(&window),
                        Mode::Normal | Mode::Snapped(_) | Mode::Columns(_) => self.maximize(&window),
                        Mode::Fullscreen => {}
                    }
                } else {
                    self.frames.last_click = Some((window.clone(), Instant::now()));
                    self.frames.press = Some(Press { finger, window, part, at });
                    if finger.is_some() {
                        self.wait_for_long_press();
                    }
                }
            }
            Part::Button(_) => self.frames.press = Some(Press { finger, window, part, at }),
        }
    }

    /// A finger that stays on a title bar opens the window's menu.
    fn wait_for_long_press(&mut self) {
        self.frames.presses = self.frames.presses.wrapping_add(1);
        let this = self.frames.presses;
        let added = self.handle.insert_source(Timer::from_duration(LONG_PRESS), move |_, _, state| {
            // still the same finger, held where it was (a drag or lifting it ends the press)
            let held = state.frames.presses == this && state.frames.press.as_ref().is_some_and(|p| p.finger.is_some() && p.part == Part::Title);
            if held {
                if let Some(press) = state.frames.press.take() {
                    state.frames.last_click = None;
                    state.open_window_menu(press.window, press.at);
                }
            }
            TimeoutAction::Drop
        });
        if let Err(e) = added {
            eprintln!("zohara-session: holding a title bar will not open its menu: {e}");
        }
    }

    /// The window whose maximise button is at a point.
    pub fn maximise_at(&self, pos: Point<f64, Logical>) -> Option<Window> {
        match self.frame_at(pos) {
            Some((window, Part::Button(button))) if button.name == "maximise" => Some(window),
            _ => None,
        }
    }

    /// The window whose title bar (buttons included) is at a point.
    pub fn title_at(&self, pos: Point<f64, Logical>) -> Option<Window> {
        self.frame_at(pos).filter(|(_, part)| matches!(part, Part::Title | Part::Button(_))).map(|(window, _)| window)
    }

    /// The pointer or a finger moved: a held title bar starts to move its window.
    pub fn frame_motion(&mut self, finger: Option<TouchSlot>, to: Point<f64, Logical>) {
        let Some(press) = self.frames.press.as_ref().filter(|p| p.finger == finger && p.part == Part::Title) else { return };
        let far = if finger.is_some() { DRAG_FINGER } else { DRAG_POINTER };
        if (to.x - press.at.x).abs().max((to.y - press.at.y).abs()) < far {
            return;
        }
        let (window, pressed) = (press.window.clone(), press.at);
        self.frames.let_go();
        // minimised or closed while held
        if self.space.element_location(&window).is_none() {
            return;
        }
        // from where it was taken hold of, so that it follows exactly; a maximised window first becomes its old size
        // under the pointer
        let to = if windows::mode(&window) == Mode::Normal { pressed } else { to };
        let Some(initial_window_location) = self.pull_out_of_maximized(&window, to) else { return };
        match finger {
            None => {
                let start_data = PointerStart { focus: None, button: BTN_LEFT, location: to };
                let pointer = self.seat.get_pointer().unwrap();
                pointer.set_grab(self, MoveSurfaceGrab { start_data, window, initial_window_location }, SERIAL_COUNTER.next_serial(), Focus::Clear);
            }
            Some(slot) => {
                let start_data = TouchStart { focus: None, slot, location: to };
                let touch = self.seat.get_touch().unwrap();
                touch.set_grab(self, TouchMoveSurfaceGrab { start_data, window, initial_window_location, last: to }, SERIAL_COUNTER.next_serial());
            }
        }
    }

    /// Let go: a button does its work when still under the pointer or finger.
    pub fn frame_release(&mut self, finger: Option<TouchSlot>, at: Point<f64, Logical>) {
        if self.frames.press.as_ref().is_none_or(|p| p.finger != finger) {
            return;
        }
        let Some(press) = self.frames.press.take() else { return };
        let Part::Button(button) = press.part else { return };
        if !self.frame_at(at).is_some_and(|(w, part)| w == press.window && part == press.part) {
            return;
        }
        (button.press)(self, &press.window);
    }

    fn resize_by_frame(&mut self, window: Window, edge: ResizeEdge, at: Point<f64, Logical>, finger: Option<TouchSlot>) {
        if windows::mode(&window) != Mode::Normal {
            return;
        }
        // resized by hand: a stretch ends and the window keeps the size it has
        windows::forget_stretch(&window);
        let Some(location) = self.space.element_location(&window) else { return };
        let rect = Rectangle::new(location, window.geometry().size);
        let serial = SERIAL_COUNTER.next_serial();
        match finger {
            None => {
                let start_data = PointerStart { focus: None, button: BTN_LEFT, location: at };
                let pointer = self.seat.get_pointer().unwrap();
                let resize = Resize::begin(window, edge, rect).centred(self.resize_from_middle());
                let grab = ResizeSurfaceGrab { start_data, resize };
                pointer.set_grab(self, grab, serial, Focus::Clear);
            }
            Some(slot) => {
                let start_data = TouchStart { focus: None, slot, location: at };
                let touch = self.seat.get_touch().unwrap();
                touch.set_grab(self, TouchResizeSurfaceGrab { start_data, resize: Resize::begin(window, edge, rect) }, serial);
            }
        }
    }

    /// Over a frame the pointer shows what a hold there would do.
    pub fn frame_cursor(&mut self) {
        // the window menu has the plain pointer
        if self.window_menu.is_some() || self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) {
            return;
        }
        match self.frame_at(self.pointer_location) {
            Some((_, part)) => {
                self.cursor_status = CursorImageStatus::Named(cursor_for(part));
                self.frames.own_cursor = true;
            }
            None if self.frames.own_cursor => {
                // a program under the pointer sets its own again
                self.cursor_status = CursorImageStatus::default_named();
                self.frames.own_cursor = false;
            }
            None => {}
        }
    }

    /// The program draws its own frame, as a `no_border` rule asks: it is told so before its first configure, and keeps it.
    pub fn let_program_frame(&mut self, toplevel: &ToplevelSurface) {
        self.set_decoration(toplevel, Some(DecoMode::ClientSide));
    }

    fn set_decoration(&mut self, toplevel: &ToplevelSurface, mode: Option<DecoMode>) {
        // a window whose rule says it has no frame keeps none, whatever the program asks for
        let no_frame = self.window_of(toplevel.wl_surface()).is_some_and(|w| windows::no_border(&w));
        let mode = if no_frame { Some(DecoMode::ClientSide) } else { mode };
        toplevel.with_pending_state(|s| s.decoration_mode = mode);
        if let Some(window) = self.window_of(toplevel.wl_surface()) {
            remember(&window, mode);
        }
        // before the first configure the answer goes out with that one
        if toplevel.is_initial_configure_sent() {
            toplevel.send_configure();
        }
        self.frame_changed(toplevel);
    }

    /// The frame appearing or going leaves the window another room.
    fn frame_changed(&mut self, toplevel: &ToplevelSurface) {
        if let Some(window) = self.window_of(toplevel.wl_surface()) {
            if self.space.element_location(&window).is_some() {
                if windows::mode(&window) == Mode::Normal {
                    self.keep_reachable(&window);
                } else {
                    self.fit_to_screen(&window);
                }
            }
        }
    }
}

/// What was agreed about a window's frame: kept, because a window that is taken off the screen and shown again would
/// otherwise come back without it.
#[derive(Default)]
struct Agreed(Cell<Option<DecoMode>>);

fn remember(window: &Window, mode: Option<DecoMode>) {
    window.user_data().insert_if_missing(Agreed::default);
    if let Some(agreed) = window.user_data().get::<Agreed>() {
        agreed.0.set(mode);
    }
}

/// Puts what was agreed into the settings about to be sent first to a window.
pub fn restate(window: &Window) {
    let agreed = window.user_data().get::<Agreed>().and_then(|a| a.0.get());
    if let (Some(mode), Some(toplevel)) = (agreed, window.toplevel()) {
        toplevel.with_pending_state(|s| s.decoration_mode = Some(mode));
    }
}

impl XdgDecorationHandler for State {
    // a program that asks is framed by us, unless it says it draws its own
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        self.set_decoration(&toplevel, Some(DecoMode::ServerSide));
    }

    fn request_mode(&mut self, toplevel: ToplevelSurface, mode: DecoMode) {
        self.set_decoration(&toplevel, Some(mode));
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        self.set_decoration(&toplevel, Some(DecoMode::ServerSide));
    }

    fn decoration_destroyed(&mut self, toplevel: ToplevelSurface) {
        if toplevel.alive() {
            self.set_decoration(&toplevel, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(left: bool) -> Look {
        Look { buttons_left: left, ..Default::default() }
    }

    fn metrics(left: bool) -> Metrics {
        Metrics::from(&look(left))
    }

    fn listed(left: &[&str], right: &[&str]) -> Metrics {
        let mut look = Look::default();
        look.sizes.buttons.left = Some(left.iter().map(|n| n.to_string()).collect());
        look.sizes.buttons.right = Some(right.iter().map(|n| n.to_string()).collect());
        Metrics::from(&look)
    }

    fn window() -> Rectangle<i32, Logical> {
        Rectangle::new((100, 100).into(), (400, 300).into())
    }

    fn part(layout: &Layout, x: i32, y: i32) -> Option<Part> {
        layout.part_at((f64::from(x) + 0.5, f64::from(y) + 0.5).into())
    }

    fn button(name: &str) -> Option<Part> {
        buttons::named(name).map(Part::Button)
    }

    fn names(layout: &Layout) -> Vec<&str> {
        let mut found: Vec<_> = layout.buttons.iter().map(|(b, a)| (a.loc.x, b.name)).collect();
        found.sort_unstable();
        found.into_iter().map(|f| f.1).collect()
    }

    #[test]
    fn what_is_drawn_takes_in_the_border_and_not_the_room_beside_it() {
        let metrics = metrics(false);
        let l = Layout::new(&metrics, window(), Mode::Normal).unwrap();
        let (b, t) = (metrics.border, metrics.title);
        assert_eq!(l.outer(), Rectangle::new((100 - b, 100 - t - b).into(), (400 + 2 * b, 300 + t + 2 * b).into()));
        // a maximised window has no border
        let l = Layout::new(&metrics, window(), Mode::Maximized).unwrap();
        assert_eq!(l.outer(), Rectangle::new((100, 100 - t).into(), (400, 300 + t).into()));
    }

    #[test]
    fn buttons_title_and_edges_are_where_they_are_drawn() {
        let l = Layout::new(&metrics(false), window(), Mode::Normal).unwrap();
        // close is outermost at the right, then maximise, then minimise
        assert_eq!(part(&l, 482, 84), button("close"));
        assert_eq!(part(&l, 454, 84), button("maximise"));
        assert_eq!(part(&l, 426, 84), button("minimise"));
        assert_eq!(part(&l, 250, 84), Some(Part::Title));
        assert_eq!(part(&l, 250, 69), Some(Part::Edge(ResizeEdge::Top)));
        assert_eq!(part(&l, 97, 250), Some(Part::Edge(ResizeEdge::Left)));
        assert_eq!(part(&l, 502, 250), Some(Part::Edge(ResizeEdge::Right)));
        assert_eq!(part(&l, 250, 402), Some(Part::Edge(ResizeEdge::Bottom)));
        assert_eq!(part(&l, 502, 398), Some(Part::Edge(ResizeEdge::BottomRight)));
        assert_eq!(part(&l, 97, 70), Some(Part::Edge(ResizeEdge::TopLeft)));
        assert_eq!(part(&l, 200, 200), None, "inside the window");
        assert_eq!(part(&l, 600, 250), None, "far outside");
    }

    #[test]
    fn buttons_at_the_left_and_none_of_the_edges_when_maximised() {
        let l = Layout::new(&metrics(true), window(), Mode::Maximized).unwrap();
        assert_eq!(part(&l, 112, 84), button("close"));
        assert_eq!(part(&l, 140, 84), button("minimise"));
        assert_eq!(part(&l, 168, 84), button("maximise"));
        assert_eq!(part(&l, 250, 69), Some(Part::Title));
        assert_eq!(part(&l, 97, 250), None);
        assert_eq!(part(&l, 250, 402), None);
        assert!(Layout::new(&metrics(true), window(), Mode::Fullscreen).is_none());
    }

    #[test]
    fn a_preset_chooses_the_buttons_their_order_and_sides() {
        let m = listed(&["snap-left", "snap-right", "not-made-yet", "snap-left"], &["fullscreen", "close"]);
        let l = Layout::new(&m, window(), Mode::Normal).unwrap();
        assert_eq!(names(&l), ["snap-left", "snap-right", "fullscreen", "close"]);
        assert_eq!(l.taken, (8 + 2 * 28, 8 + 2 * 28));
        // none at all is allowed
        let none = Layout::new(&listed(&[], &[]), window(), Mode::Normal).unwrap();
        assert!(none.buttons.is_empty() && none.taken == (0, 0));
        assert_eq!(part(&none, 482, 84), Some(Part::Title));
        // every button in the table can be named, and each only once
        let all: Vec<&str> = buttons::BUTTONS.iter().map(|b| b.name).collect();
        assert_eq!(buttons::row(&all).iter().flatten().count(), all.len());
    }

    #[test]
    fn a_narrow_window_keeps_close_and_room_to_take_hold() {
        for width in [60, 90, 120, 200] {
            let narrow = Rectangle::new((100, 100).into(), (width, 100).into());
            let l = Layout::new(&metrics(false), narrow, Mode::Normal).unwrap();
            assert!(names(&l).contains(&"close"), "{width}");
            if width >= 90 {
                assert!(width - l.taken.0 - l.taken.1 >= HOLD, "{width}: {:?}", l.taken);
            }
        }
    }

    #[test]
    fn frames_leave_the_window_the_rest_of_the_room() {
        let area = Rectangle::new((0, 0).into(), (1280, 752).into());
        assert_eq!(insets(&metrics(false), Mode::Maximized).inside(area), Rectangle::new((0, 32).into(), (1280, 720).into()));
        assert_eq!(insets(&metrics(false), Mode::Normal).inside(area), Rectangle::new((1, 33).into(), (1278, 718).into()));
        assert_eq!(insets(&metrics(false), Mode::Fullscreen).inside(area), area);
        let mut look = Look::default();
        look.sizes.titlebar.height = Some(16);
        look.sizes.buttons.size = Some(48);
        assert_eq!(Metrics::from(&look).button, 12);
    }

    #[test]
    fn text_at_another_size_grows_the_bar_and_leaves_one_alone() {
        let m = metrics(false);
        assert_eq!(m.at_text(1.0), m, "the usual size changes nothing");
        let big = m.at_text(2.0);
        assert_eq!(big.text, m.text * 2);
        assert!(big.title >= grown(big.text), "the bar is tall enough for the text: {big:?}");
        assert_eq!(big.menu.text, m.menu.text * 2);
        assert!(big.menu.row >= grown(big.menu.text));
        assert_eq!(big.menu.width, m.menu.width * 2);
        let small = m.at_text(0.8);
        assert!(small.text < m.text && small.title == m.title, "a smaller text keeps the bar");
    }


    #[test]
    fn tablet_mode_makes_the_title_bar_and_its_buttons_large_enough_for_a_finger() {
        let usual = Metrics::from(&crate::sizes::Look::default());
        let touch = usual.for_touch();
        assert!(touch.title >= 44 && touch.button >= 32 && touch.button <= touch.title - 4 && touch.spacing >= 12);
        let large = Metrics { title: 60, button: 40, spacing: 20, ..usual };
        assert_eq!(large.for_touch(), large, "sizes that are larger already stay");
        let mut frames = Frames::new();
        assert!(frames.set_tablet(true));
        assert!(!frames.set_text_size(1.0), "another change keeps the tablet sizes");
        assert!(frames.set_tablet(false));
        assert_eq!(frames.metrics, usual);
    }
}
