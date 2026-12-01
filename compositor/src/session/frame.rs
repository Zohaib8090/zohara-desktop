//! The frame this compositor draws around a window whose program leaves that to it (`xdg-decoration`): a title bar with
//! the title and the minimise, maximise and close buttons, and a thin border. Each has a size of its own in the preset
//! (`[ui.titlebar]`, `[ui.buttons]`, `[ui.border]`), and `[windows] buttons` says on which side the buttons are.
//! A program that draws its own title bar keeps it.

use std::time::{Duration, Instant};

use smithay::{
    backend::input::TouchSlot,
    desktop::Window,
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

mod picture;
pub use picture::{Pictures, elements};

const BTN_LEFT: u32 = 0x110;
/// How near to a corner a hold on an edge takes both edges.
const CORNER: i32 = 16;
/// The least width of the strip along an edge that resizes, however thin the border is.
const GRIP: i32 = 6;
/// A title bar held and moved less than this was only clicked or tapped.
const DRAG_POINTER: f64 = 6.0;
const DRAG_FINGER: f64 = 12.0;
const DOUBLE: Duration = Duration::from_millis(500);

/// The sizes of a frame, in points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Metrics {
    pub title: i32,
    pub text: i32,
    pub button: i32,
    pub spacing: i32,
    pub border: i32,
    pub buttons_left: bool,
    pub light: bool,
}

impl From<&Look> for Metrics {
    fn from(look: &Look) -> Self {
        let sizes = &look.sizes;
        let title = sizes.titlebar.height.map_or(32, i32::from);
        Self {
            title,
            text: sizes.titlebar.text.map_or(13, i32::from),
            // never taller than the bar they sit in
            button: sizes.buttons.size.map_or(20, i32::from).min(title - 4),
            spacing: sizes.buttons.spacing.map_or(8, i32::from),
            border: sizes.border.width.map_or(1, i32::from),
            buttons_left: look.buttons_left,
            light: look.light,
        }
    }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    Minimise,
    Maximise,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Title,
    Button(Button),
    Edge(ResizeEdge),
}

/// Where the pieces of one frame are, on the desktop.
#[derive(Debug, Clone, Copy)]
pub struct Layout {
    pub client: Rectangle<i32, Logical>,
    pub title: Rectangle<i32, Logical>,
    pub buttons: [(Button, Rectangle<i32, Logical>); 3],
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
        // from the outer end of the bar inwards
        let order = if metrics.buttons_left {
            [Button::Close, Button::Minimise, Button::Maximise]
        } else {
            [Button::Close, Button::Maximise, Button::Minimise]
        };
        let mut at = 0;
        let buttons = order.map(|button| {
            let from_end = metrics.spacing + at * step;
            at += 1;
            let x = if metrics.buttons_left { title.loc.x + from_end } else { title.loc.x + title.size.w - from_end - size };
            (button, Rectangle::new((x, y).into(), (size, size).into()))
        });
        let resizable = mode == Mode::Normal;
        Some(Self { client, title, buttons, border: if resizable { metrics.border } else { 0 }, resizable, spacing: metrics.spacing })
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
        for (button, area) in self.buttons {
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
    press: Option<Press>,
    last_click: Option<(Window, Instant)>,
    /// The pointer shows what a frame under it does.
    own_cursor: bool,
    pub pictures: Pictures,
}

impl Frames {
    pub fn new() -> Self {
        Self { metrics: Metrics::from(&Look::default()), press: None, last_click: None, own_cursor: false, pictures: Pictures::new() }
    }

    /// Takes the preset's look; true when the frames changed.
    pub fn set_look(&mut self, look: &Look) -> bool {
        let metrics = Metrics::from(look);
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
        if !framed(window) || !windows::has_picture(window.toplevel()?.wl_surface()) {
            return None;
        }
        Layout::new(&self.frames.metrics, self.space.element_geometry(window)?, windows::mode(window))
    }

    /// The piece of a frame that is on top at a point.
    pub fn frame_at(&self, pos: Point<f64, Logical>) -> Option<(Window, Part)> {
        if self.lock.locked {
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
                let again = self.frames.last_click.take().is_some_and(|(w, when)| w == window && when.elapsed() < DOUBLE);
                if again {
                    match windows::mode(&window) {
                        Mode::Maximized => self.unmaximize(&window),
                        Mode::Normal | Mode::Snapped(_) => self.maximize(&window),
                        Mode::Fullscreen => {}
                    }
                } else {
                    self.frames.last_click = Some((window.clone(), Instant::now()));
                    self.frames.press = Some(Press { finger, window, part, at });
                }
            }
            Part::Button(_) => self.frames.press = Some(Press { finger, window, part, at }),
        }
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
        match button {
            Button::Close => {
                if let Some(t) = press.window.toplevel() {
                    t.send_close();
                }
            }
            Button::Minimise => self.minimize(&press.window),
            Button::Maximise => match windows::mode(&press.window) {
                Mode::Maximized => self.unmaximize(&press.window),
                _ => self.maximize(&press.window),
            },
        }
    }

    fn resize_by_frame(&mut self, window: Window, edge: ResizeEdge, at: Point<f64, Logical>, finger: Option<TouchSlot>) {
        if windows::mode(&window) != Mode::Normal {
            return;
        }
        let Some(location) = self.space.element_location(&window) else { return };
        let rect = Rectangle::new(location, window.geometry().size);
        let serial = SERIAL_COUNTER.next_serial();
        match finger {
            None => {
                let start_data = PointerStart { focus: None, button: BTN_LEFT, location: at };
                let pointer = self.seat.get_pointer().unwrap();
                let grab = ResizeSurfaceGrab { start_data, resize: Resize::begin(window, edge, rect) };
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
        if self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) {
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

    fn set_decoration(&mut self, toplevel: &ToplevelSurface, mode: Option<DecoMode>) {
        toplevel.with_pending_state(|s| s.decoration_mode = mode);
        // before the first configure the answer goes out with that one
        if toplevel.is_initial_configure_sent() {
            toplevel.send_configure();
        }
        // the frame appearing or going leaves the window another room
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
            toplevel.with_pending_state(|s| s.decoration_mode = None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metrics(left: bool) -> Metrics {
        Metrics { title: 32, text: 13, button: 20, spacing: 8, border: 1, buttons_left: left, light: false }
    }

    fn window() -> Rectangle<i32, Logical> {
        Rectangle::new((100, 100).into(), (400, 300).into())
    }

    fn part(layout: &Layout, x: i32, y: i32) -> Option<Part> {
        layout.part_at((f64::from(x) + 0.5, f64::from(y) + 0.5).into())
    }

    #[test]
    fn buttons_title_and_edges_are_where_they_are_drawn() {
        let l = Layout::new(&metrics(false), window(), Mode::Normal).unwrap();
        // close is outermost at the right, then maximise, then minimise
        assert_eq!(part(&l, 482, 84), Some(Part::Button(Button::Close)));
        assert_eq!(part(&l, 454, 84), Some(Part::Button(Button::Maximise)));
        assert_eq!(part(&l, 426, 84), Some(Part::Button(Button::Minimise)));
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
        assert_eq!(part(&l, 112, 84), Some(Part::Button(Button::Close)));
        assert_eq!(part(&l, 140, 84), Some(Part::Button(Button::Minimise)));
        assert_eq!(part(&l, 168, 84), Some(Part::Button(Button::Maximise)));
        assert_eq!(part(&l, 250, 69), Some(Part::Title));
        assert_eq!(part(&l, 97, 250), None);
        assert_eq!(part(&l, 250, 402), None);
        assert!(Layout::new(&metrics(true), window(), Mode::Fullscreen).is_none());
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
}
