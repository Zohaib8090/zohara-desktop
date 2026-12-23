//! Where windows are and how big: maximised, full screen and minimised windows, the part of the screen windows may use
//! (what the bars leave free), what is under a point, and who has the keyboard.

use std::cell::{RefCell, RefMut};

use smithay::{
    backend::renderer::utils::with_renderer_surface_state,
    desktop::{LayerSurface, Window, WindowSurfaceType, layer_map_for_output},
    output::Output,
    reexports::{wayland_protocols::xdg::shell::server::xdg_toplevel, wayland_server::{Resource, protocol::wl_surface::WlSurface}},
    utils::{IsAlive, Logical, Point, Rectangle, SERIAL_COUNTER, Size},
    wayland::shell::wlr_layer::{KeyboardInteractivity, Layer},
};

use crate::{
    config::Start,
    frame::Part,
    state::State,
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Normal,
    Maximized,
    /// Half or a quarter of the screen, beside other windows.
    Snapped(Side),
    Fullscreen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Side {
    fn on_the_left(self) -> bool {
        matches!(self, Side::Left | Side::TopLeft | Side::BottomLeft)
    }

    /// `true` the upper quarter, `false` the lower one, `None` the whole height.
    fn upper(self) -> Option<bool> {
        match self {
            Side::Left | Side::Right => None,
            Side::TopLeft | Side::TopRight => Some(true),
            Side::BottomLeft | Side::BottomRight => Some(false),
        }
    }

    fn of(left: bool, upper: Option<bool>) -> Self {
        match (left, upper) {
            (true, None) => Side::Left,
            (false, None) => Side::Right,
            (true, Some(true)) => Side::TopLeft,
            (false, Some(true)) => Side::TopRight,
            (true, Some(false)) => Side::BottomLeft,
            (false, Some(false)) => Side::BottomRight,
        }
    }

    /// The same height on the other side of the screen: a quarter stays a quarter.
    pub fn moved(self, left: bool) -> Self {
        Side::of(left, self.upper())
    }

    /// One step up: a half becomes the upper quarter, a lower quarter the half. `None`: the whole screen.
    pub fn up(self) -> Option<Self> {
        match self.upper() {
            None => Some(Side::of(self.on_the_left(), Some(true))),
            Some(false) => Some(Side::of(self.on_the_left(), None)),
            Some(true) => None,
        }
    }

    /// One step down: a half becomes the lower quarter, an upper quarter the half. `None`: not snapped any more.
    pub fn down(self) -> Option<Self> {
        match self.upper() {
            None => Some(Side::of(self.on_the_left(), Some(false))),
            Some(true) => Some(Side::of(self.on_the_left(), None)),
            Some(false) => None,
        }
    }
}

/// How close to the edge of a screen a window must be dropped: a finger cannot be as exact as a pointer.
const EDGE_POINTER: f64 = 2.0;
const EDGE_FINGER: f64 = 24.0;
/// Dropped at a side edge this close to the top or bottom, the window takes a quarter.
const CORNER: f64 = 80.0;
/// A window moved less than this was not meant to go anywhere.
const MEANT: f64 = 24.0;

#[derive(Clone, Copy)]
enum DropAt {
    Part(Side),
    Whole,
}

/// The outline of where a dragged window would land.
pub struct SnapHint {
    pub rect: Option<Rectangle<i32, Logical>>,
    pub id: smithay::backend::renderer::element::Id,
    pub commit: smithay::backend::renderer::utils::CommitCounter,
}

impl Default for SnapHint {
    fn default() -> Self {
        Self { rect: None, id: smithay::backend::renderer::element::Id::new(), commit: Default::default() }
    }
}

impl SnapHint {
    pub fn set(&mut self, rect: Option<Rectangle<i32, Logical>>) {
        if self.rect != rect {
            self.rect = rect;
            self.commit.increment();
        }
    }
}

/// What the compositor remembers about one window.
#[derive(Default)]
struct Placement {
    mode: Mode,
    /// What a full-screen window goes back to.
    before_fullscreen: Mode,
    /// Where the window was, and how big, before it was maximised or made full screen.
    restore: Option<Rectangle<i32, Logical>>,
    /// Where a minimised window, or one on another desktop, was.
    hidden_at: Point<i32, Logical>,
    /// The virtual desktop it is on, counted from 0.
    desktop: usize,
    /// Whether the window has been moved fully onto the screen once its size was known.
    placed: bool,
}

fn placement(window: &Window) -> RefMut<'_, Placement> {
    window.user_data().insert_if_missing(RefCell::<Placement>::default);
    window.user_data().get::<RefCell<Placement>>().unwrap().borrow_mut()
}

/// Changes where a window that is maximised, snapped or full screen goes back to.
pub fn move_restore(window: &Window, change: impl FnOnce(Rectangle<i32, Logical>) -> Rectangle<i32, Logical>) {
    let mut p = placement(window);
    p.restore = p.restore.map(change);
}

pub fn desktop_of(window: &Window) -> usize {
    placement(window).desktop
}

pub fn set_desktop(window: &Window, desktop: usize) {
    placement(window).desktop = desktop;
}

/// Where the window is to come back to after it is taken off the screen.
pub fn remember_place(window: &Window, at: Point<i32, Logical>) {
    placement(window).hidden_at = at;
}

pub fn mode(window: &Window) -> Mode {
    placement(window).mode
}

/// What is under a point.
pub enum Target {
    /// A bar, menu or wallpaper of the shell.
    Layer(LayerSurface),
    Window(Window),
    /// The title bar, a button or an edge of the frame drawn around a window.
    Frame(Window, Part),
}

pub struct Hit {
    pub target: Target,
    /// The exact surface under the point, and where it starts.
    pub surface: WlSurface,
    pub origin: Point<f64, Logical>,
}

/// `value` kept between `low` and `high`; `low` wins when there is no room for both.
fn keep_between(value: i32, low: i32, high: i32) -> i32 {
    value.min(high).max(low)
}

/// The half or quarter of `area` a snapped window takes, with `gap` around it and between neighbours.
fn part_of(area: Rectangle<i32, Logical>, side: Side, gap: i32) -> Rectangle<i32, Logical> {
    let width = (area.size.w - 3 * gap).max(2);
    let left = width / 2;
    let (x, w) = if side.on_the_left() { (area.loc.x + gap, left) } else { (area.loc.x + 2 * gap + left, width - left) };
    let (y, h) = match side.upper() {
        None => (area.loc.y + gap, (area.size.h - 2 * gap).max(1)),
        Some(upper) => {
            let height = (area.size.h - 3 * gap).max(2);
            let top = height / 2;
            if upper { (area.loc.y + gap, top) } else { (area.loc.y + 2 * gap + top, height - top) }
        }
    };
    Rectangle::new((x, y).into(), (w, h).into())
}

/// Tells the program the size and state its window now has.
fn configure(window: &Window, mode: Mode, size: Option<Size<i32, Logical>>) {
    let Some(toplevel) = window.toplevel() else { return };
    toplevel.with_pending_state(|s| {
        s.size = size;
        let mut set = |flag, on: bool| {
            if on {
                s.states.set(flag);
            } else {
                s.states.unset(flag);
            }
        };
        set(xdg_toplevel::State::Maximized, mode == Mode::Maximized);
        set(xdg_toplevel::State::Fullscreen, mode == Mode::Fullscreen);
        // told that its edges touch something, a program draws square corners and no shadow there
        let snapped = matches!(mode, Mode::Snapped(_));
        set(xdg_toplevel::State::TiledLeft, snapped);
        set(xdg_toplevel::State::TiledRight, snapped);
        set(xdg_toplevel::State::TiledTop, snapped);
        set(xdg_toplevel::State::TiledBottom, snapped);
    });
    // before the first configure, the state goes out with that one
    if toplevel.is_initial_configure_sent() {
        toplevel.send_configure();
    }
}

pub fn has_picture(surface: &WlSurface) -> bool {
    with_renderer_surface_state(surface, |s| s.buffer().is_some()).unwrap_or(false)
}

impl State {
    pub fn window_of(&self, surface: &WlSurface) -> Option<Window> {
        self.space.elements().chain(self.minimized.iter()).chain(self.parked.iter()).find(|w| w.toplevel().is_some_and(|t| t.wl_surface() == surface)).cloned()
    }

    fn shown(&self, window: &Window) -> bool {
        self.space.element_location(window).is_some()
    }

    /// The window that has the keyboard, itself or through one of its menus.
    pub fn focused_window(&self) -> Option<Window> {
        let focus = match &self.popup_grab {
            Some((root, _)) => root.clone(),
            None => self.seat.get_keyboard()?.current_focus()?,
        };
        self.space.elements().find(|w| w.toplevel().is_some_and(|t| t.wl_surface() == &focus)).cloned()
    }

    /// The screen a window is mostly on. A window with no size yet counts where it stands; one on no screen belongs to
    /// the first.
    pub fn output_for(&self, window: &Window) -> Option<Output> {
        let area = self.space.element_geometry(window);
        let most = area.and_then(|area| {
            self.space
                .outputs()
                .filter_map(|o| {
                    let part = self.space.output_geometry(o)?.intersection(area)?;
                    Some((i64::from(part.size.w) * i64::from(part.size.h), o))
                })
                .filter(|(size, _)| *size > 0)
                .max_by_key(|(size, _)| *size)
                .map(|(_, o)| o.clone())
        });
        most.or_else(|| self.space.element_location(window).and_then(|at| self.output_at(at.to_f64())))
            .or_else(|| self.space.outputs().next().cloned())
    }

    fn output_at(&self, pos: Point<f64, Logical>) -> Option<Output> {
        self.space.outputs().find(|o| self.space.output_geometry(o).is_some_and(|g| g.to_f64().contains(pos))).cloned()
    }

    /// The part of a screen that bars leave free, in desktop coordinates.
    pub fn usable(&self, output: &Output) -> Rectangle<i32, Logical> {
        let Some(geo) = self.space.output_geometry(output) else { return Rectangle::default() };
        let mut zone = layer_map_for_output(output).non_exclusive_zone();
        if zone.size.w <= 0 || zone.size.h <= 0 {
            return geo;
        }
        zone.loc += geo.loc;
        zone
    }

    /// The full-screen window that covers a screen: it is the topmost window there.
    pub fn fullscreen_on(&self, output: &Output) -> Option<Window> {
        let geo = self.space.output_geometry(output)?;
        let top = self.space.elements().rev().find(|w| self.space.element_geometry(w).is_some_and(|g| g.overlaps(geo)))?;
        (mode(top) == Mode::Fullscreen && self.output_for(top).as_ref() == Some(output)).then(|| top.clone())
    }

    /// What is under a point: bars and menus, then windows, then the wallpaper. A full-screen window covers all but the
    /// overlay layer.
    pub fn hit(&self, pos: Point<f64, Logical>) -> Option<Hit> {
        let output = self.output_at(pos);
        let full = output.as_ref().and_then(|o| self.fullscreen_on(o));
        let layer_hit = |layers: &[Layer]| -> Option<Hit> {
            let output = output.as_ref()?;
            let geo = self.space.output_geometry(output)?;
            let map = layer_map_for_output(output);
            let rel = pos - geo.loc.to_f64();
            for &layer in layers {
                // topmost first; a surface whose input region does not take the point lets it through to the next one
                for l in map.layers_on(layer).rev() {
                    let lgeo = map.layer_geometry(l).unwrap_or_default();
                    if let Some((surface, p)) = l.surface_under(rel - lgeo.loc.to_f64(), WindowSurfaceType::ALL) {
                        let origin = (p + lgeo.loc + geo.loc).to_f64();
                        return Some(Hit { target: Target::Layer(l.clone()), surface, origin });
                    }
                }
            }
            None
        };
        let above: &[Layer] = if full.is_some() { &[Layer::Overlay] } else { &[Layer::Overlay, Layer::Top] };
        if let Some(hit) = layer_hit(above) {
            return Some(hit);
        }
        // from the front: a window's own surfaces (its menus reach over its frame), then its frame
        let candidates: Vec<&Window> = match &full {
            Some(w) => vec![w],
            None => self.space.elements().rev().collect(),
        };
        for window in candidates {
            let Some(location) = self.space.element_location(window).map(|loc| loc - window.geometry().loc) else { continue };
            if let Some((surface, p)) = window.surface_under(pos - location.to_f64(), WindowSurfaceType::ALL) {
                return Some(Hit { target: Target::Window(window.clone()), surface, origin: (p + location).to_f64() });
            }
            if let Some(part) = self.frame_of(window).and_then(|f| f.part_at(pos)) {
                let surface = window.toplevel()?.wl_surface().clone();
                return Some(Hit { target: Target::Frame(window.clone(), part), surface, origin: location.to_f64() });
            }
        }
        if full.is_some() {
            return None;
        }
        layer_hit(&[Layer::Bottom, Layer::Background])
    }

    /// An open menu holds the keyboard and ignores every other change, so it is closed before focus goes elsewhere.
    fn close_menu_unless(&mut self, target: Option<&WlSurface>) {
        if self.popup_grab.as_ref().is_some_and(|(root, _)| Some(root) != target) {
            self.dismiss_popups();
        }
    }

    /// Puts a window that was taken off the screen back where it was.
    pub fn map_back(&mut self, window: &Window) {
        self.leaving.retain(|l| l.window != *window);
        self.arrive_now(window);
        let at = placement(window).hidden_at;
        self.space.map_element(window.clone(), at, false);
        if mode(window) == Mode::Normal {
            self.keep_reachable(window);
        } else {
            self.fit_to_screen(window);
        }
    }

    /// Gives the keyboard to this window and raises it. A minimised window comes back, and the desktop changes to the
    /// window's own.
    pub fn focus_window(&mut self, window: &Window) {
        if desktop_of(window) != self.desktop {
            self.switch_desktop(desktop_of(window));
            if desktop_of(window) != self.desktop {
                return;
            }
        }
        self.close_menu_unless(window.toplevel().map(|t| t.wl_surface()));
        if let Some(i) = self.minimized.iter().position(|w| w == window) {
            let window = self.minimized.remove(i);
            self.map_back(&window);
        }
        self.space.raise_element(window, true);
        // while locked a window may come forward behind the lock, but the keyboard stays where it is
        if let Some(t) = window.toplevel().filter(|_| !self.lock.locked) {
            let keyboard = self.seat.get_keyboard().unwrap();
            keyboard.set_focus(self, Some(t.wl_surface().clone()), SERIAL_COUNTER.next_serial());
        }
        self.send_window_states();
    }

    pub fn send_window_states(&self) {
        self.space.elements().chain(self.minimized.iter()).chain(self.parked.iter()).for_each(|w| {
            if let Some(t) = w.toplevel() {
                if t.is_initial_configure_sent() {
                    t.send_pending_configure();
                }
            }
        });
    }

    /// Gives the keyboard to the topmost window, or to nobody.
    pub fn focus_top(&mut self) {
        let top = self.space.elements().rev().find(|w| w.alive()).cloned();
        match top {
            Some(top) => self.focus_window(&top),
            None => {
                if self.lock.locked {
                    return;
                }
                self.close_menu_unless(None);
                let keyboard = self.seat.get_keyboard().unwrap();
                keyboard.set_focus(self, None, SERIAL_COUNTER.next_serial());
            }
        }
    }

    /// A click or a touch on empty ground: no window is active. When every window is minimised, the last one comes
    /// back, so none can be lost while there is no list of windows on a bar.
    pub fn focus_ground(&mut self) {
        self.close_menu_unless(None);
        if self.space.elements().next().is_none() {
            if let Some(last) = self.minimized.iter().rev().find(|w| desktop_of(w) == self.desktop).cloned() {
                self.focus_window(&last);
                return;
            }
        }
        self.space.elements().for_each(|w| {
            w.set_activated(false);
        });
        self.send_window_states();
        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard.set_focus(self, None, SERIAL_COUNTER.next_serial());
    }

    /// Shows the next window: minimised ones first, then the one longest left alone.
    pub fn next_window(&mut self) {
        let minimised = self.minimized.iter().find(|w| desktop_of(w) == self.desktop).cloned();
        let next = minimised.or_else(|| self.space.elements().next().cloned());
        if let Some(next) = next {
            self.focus_window(&next);
        }
    }

    pub fn minimize(&mut self, window: &Window) {
        let Some(at) = self.space.element_location(window) else { return };
        self.dismiss_popups();
        placement(window).hidden_at = at;
        window.set_activated(false);
        self.space.unmap_elem(window);
        self.minimized.push(window.clone());
        self.leave(window, at);
        self.focus_top();
        self.send_window_states();
    }

    /// The window's place and size now, to come back to.
    fn current_rect(&self, window: &Window) -> Rectangle<i32, Logical> {
        // a minimised window's place is the one it will come back to
        let at = self.space.element_location(window).unwrap_or_else(|| placement(window).hidden_at);
        Rectangle::new(at, window.geometry().size)
    }

    /// Moves and sizes a maximised or full-screen window to fit its screen as it is now.
    pub fn fit_to_screen(&mut self, window: &Window) {
        let Some(output) = self.output_for(window) else { return };
        let mode = mode(window);
        let area = match mode {
            Mode::Normal => return,
            Mode::Maximized => self.usable(&output),
            Mode::Snapped(side) => part_of(self.usable(&output), side, self.frames.metrics.gap),
            Mode::Fullscreen => self.space.output_geometry(&output).unwrap_or_default(),
        };
        if !self.shown(window) {
            return;
        }
        let area = self.insets(window, mode).inside(area);
        self.space.relocate_element(window, area.loc);
        configure(window, mode, Some(area.size));
    }

    pub fn maximize(&mut self, window: &Window) {
        let now = self.current_rect(window);
        {
            let mut p = placement(window);
            match p.mode {
                // it will be maximised when it leaves full screen
                Mode::Fullscreen => p.before_fullscreen = Mode::Maximized,
                Mode::Normal => {
                    p.restore = Some(now);
                    p.mode = Mode::Maximized;
                }
                // the size from before it was snapped stays the one to go back to
                Mode::Snapped(_) => p.mode = Mode::Maximized,
                Mode::Maximized => {}
            }
        }
        if !self.shown(window) {
            // a minimised window: remembered, and fitted when it comes back
            return;
        }
        self.fit_to_screen(window);
    }

    pub fn unmaximize(&mut self, window: &Window) {
        let restore = {
            let mut p = placement(window);
            match p.mode {
                Mode::Fullscreen => {
                    p.before_fullscreen = Mode::Normal;
                    None
                }
                Mode::Maximized => {
                    p.mode = Mode::Normal;
                    Some(p.restore.take())
                }
                Mode::Normal | Mode::Snapped(_) => None,
            }
        };
        match restore {
            Some(restore) => self.go_back(window, restore),
            // the program asked, so it gets an answer even when nothing changes
            None => {
                self.answer_later(window);
            }
        }
    }

    /// Answers a request that changes nothing, after everything else the program sent with it has been handled.
    /// GTK asks to leave full screen before every drag: answered at once, it would hear "still maximised" and then,
    /// for the drag, "no longer maximised", and it sometimes keeps the first of the two sizes.
    fn answer_later(&self, window: &Window) {
        let Some(toplevel) = window.toplevel().cloned() else { return };
        if toplevel.is_initial_configure_sent() {
            self.handle.insert_idle(move |_| {
                toplevel.send_configure();
            });
        }
    }

    /// Puts a window on one half of its screen.
    pub fn snap(&mut self, window: &Window, side: Side) {
        let now = self.current_rect(window);
        {
            let mut p = placement(window);
            match p.mode {
                Mode::Fullscreen => p.before_fullscreen = Mode::Snapped(side),
                Mode::Normal => {
                    p.restore = Some(now);
                    p.mode = Mode::Snapped(side);
                }
                Mode::Maximized | Mode::Snapped(_) => p.mode = Mode::Snapped(side),
            }
        }
        self.fit_to_screen(window);
    }

    /// A snapped window gets its old place and size again.
    pub fn unsnap(&mut self, window: &Window) {
        let restore = {
            let mut p = placement(window);
            if !matches!(p.mode, Mode::Snapped(_)) {
                return;
            }
            p.mode = Mode::Normal;
            p.restore.take()
        };
        self.go_back(window, restore);
    }

    /// Where a window being dragged `from` to `at` would go if let go now: at a side edge to that half of the screen,
    /// at the top to all of it. `None`: it stays where it is.
    fn drop_target(&self, window: &Window, from: Point<f64, Logical>, at: Point<f64, Logical>, finger: bool) -> Option<(DropAt, Output)> {
        let moved = (at.x - from.x).abs().max((at.y - from.y).abs());
        if moved < MEANT || !self.shown(window) || mode(window) != Mode::Normal {
            return None;
        }
        let output = self.output_at(at)?;
        let screen = self.space.output_geometry(&output)?.to_f64();
        let edge = if finger { EDGE_FINGER } else { EDGE_POINTER };
        // an edge shared with a neighbouring screen is a way through, not a place to snap to
        let open = |x: f64| self.output_at((x, at.y).into()).is_none();
        let corner = if finger { CORNER * 1.5 } else { CORNER };
        let upper = if at.y <= screen.loc.y + corner {
            Some(true)
        } else if at.y >= screen.loc.y + screen.size.h - 1.0 - corner {
            Some(false)
        } else {
            None
        };
        let target = if at.x <= screen.loc.x + edge && open(screen.loc.x - 1.0) {
            DropAt::Part(Side::of(true, upper))
        } else if at.x >= screen.loc.x + screen.size.w - 1.0 - edge && open(screen.loc.x + screen.size.w) {
            DropAt::Part(Side::of(false, upper))
        } else if at.y <= screen.loc.y + edge {
            DropAt::Whole
        } else {
            return None;
        };
        Some((target, output))
    }

    /// Shows, or takes away, the outline of where the dragged window would land.
    pub fn show_drop(&mut self, window: &Window, from: Point<f64, Logical>, at: Point<f64, Logical>, finger: bool) {
        let rect = self.drop_target(window, from, at, finger).map(|(target, output)| {
            let area = self.usable(&output);
            match target {
                DropAt::Part(side) => part_of(area, side, self.frames.metrics.gap),
                DropAt::Whole => area,
            }
        });
        self.snap_hint.set(rect);
    }

    /// A window was let go after being dragged.
    pub fn dropped_window(&mut self, window: &Window, from: Point<f64, Logical>, at: Point<f64, Logical>, finger: bool) {
        self.snap_hint.set(None);
        match self.drop_target(window, from, at, finger) {
            Some((DropAt::Part(side), _)) => self.snap(window, side),
            Some((DropAt::Whole, _)) => self.maximize(window),
            None => {}
        }
    }

    /// Puts a window back as it was before it was maximised or made full screen.
    fn go_back(&mut self, window: &Window, restore: Option<Rectangle<i32, Logical>>) {
        let size = restore.map(|r| r.size).filter(|s| s.w > 0 && s.h > 0);
        // a window that never had a size of its own picks one now, and is placed once it has
        placement(window).placed = size.is_some();
        configure(window, Mode::Normal, size);
        if let Some(restore) = restore {
            if self.shown(window) {
                self.space.relocate_element(window, restore.loc);
                self.keep_reachable(window);
            } else {
                placement(window).hidden_at = restore.loc;
            }
        }
    }

    pub fn fullscreen(&mut self, window: &Window, wanted: Option<Output>) {
        let now = self.current_rect(window);
        {
            let mut p = placement(window);
            if p.mode != Mode::Fullscreen {
                p.before_fullscreen = p.mode;
                if p.mode == Mode::Normal {
                    p.restore = Some(now);
                }
                p.mode = Mode::Fullscreen;
            }
        }
        if !self.shown(window) {
            return;
        }
        if let Some(geo) = wanted.and_then(|o| self.space.output_geometry(&o)) {
            self.space.relocate_element(window, geo.loc);
        }
        self.fit_to_screen(window);
        self.focus_window(window);
    }

    pub fn unfullscreen(&mut self, window: &Window) {
        let (was, restore) = {
            let mut p = placement(window);
            if p.mode != Mode::Fullscreen {
                (None, None)
            } else {
                p.mode = p.before_fullscreen;
                let restore = if p.mode == Mode::Normal { p.restore.take() } else { p.restore };
                (Some(p.mode), restore)
            }
        };
        match was {
            Some(Mode::Normal) => self.go_back(window, restore),
            Some(_) => self.fit_to_screen(window),
            None => {
                self.answer_later(window);
            }
        }
    }

    /// A maximised window being dragged by its title bar becomes its old size again, still under the pointer or finger.
    /// Returns where it is now.
    pub fn pull_out_of_maximized(&mut self, window: &Window, at: Point<f64, Logical>) -> Option<Point<i32, Logical>> {
        let now = self.current_rect(window);
        match mode(window) {
            Mode::Fullscreen => return None,
            Mode::Normal => return Some(now.loc),
            Mode::Maximized | Mode::Snapped(_) => {}
        }
        let restore = {
            let mut p = placement(window);
            p.mode = Mode::Normal;
            p.restore.take()
        };
        let size = restore.map(|r| r.size).filter(|s| s.w > 0 && s.h > 0).unwrap_or_else(|| (now.size.w / 2, now.size.h / 2).into());
        let along = if now.size.w > 0 { ((at.x - f64::from(now.loc.x)) / f64::from(now.size.w)).clamp(0.0, 1.0) } else { 0.5 };
        let location: Point<i32, Logical> = ((at.x - along * f64::from(size.w)).round() as i32, now.loc.y).into();
        configure(window, Mode::Normal, Some(size));
        self.space.relocate_element(window, location);
        Some(location)
    }

    /// Keeps enough of a window's top edge on the screen, and below the bars, to take hold of it again.
    pub fn keep_reachable(&mut self, window: &Window) {
        if mode(window) != Mode::Normal {
            return;
        }
        let Some(location) = self.space.element_location(window) else { return };
        let Some(output) = self.output_for(window) else { return };
        // the title bar above the window is what must stay reachable
        let area = self.insets(window, Mode::Normal).inside(self.usable(&output));
        let width = window.geometry().size.w.max(1);
        // of a frame of ours, part of the title bar that has no button must stay on the screen at whichever side the
        // window hangs out
        let (left, right) = self.frame_of(window).map_or((0, 0), |f| f.taken);
        let off_left = (80.max(right + 48)).min(width);
        let off_right = (80.max(left + 48)).min(width);
        let x = keep_between(location.x, area.loc.x - width + off_left, area.loc.x + area.size.w - off_right);
        let y = keep_between(location.y, area.loc.y, area.loc.y + area.size.h - 40);
        if (x, y) != (location.x, location.y) {
            self.space.relocate_element(window, (x, y));
        }
    }

    /// Where a new window goes: on the screen the pointer is on, each a little lower and further right than the last.
    pub fn place_new(&mut self, window: Window) {
        let output = self.output_at(self.pointer_location).or_else(|| self.space.outputs().next().cloned());
        let area = output.map(|o| self.usable(&o)).unwrap_or_default();
        let n = (self.space.elements().count() % 8) as i32;
        if let Some(t) = window.toplevel() {
            // a hint for how big the window may usefully be
            if area.size.w > 0 && area.size.h > 0 {
                t.with_pending_state(|s| s.bounds = Some(area.size));
            }
        }
        set_desktop(&window, self.desktop);
        self.await_arrival(&window);
        self.space.map_element(window.clone(), (area.loc.x + 80 + 32 * n, area.loc.y + 60 + 32 * n), true);
        self.focus_window(&window);
    }

    /// The settings' rule for this program's new windows, by its `app_id`. Called before the first configure; a dialog
    /// is left alone.
    pub fn apply_window_rule(&mut self, window: &Window) {
        let Some(toplevel) = window.toplevel() else { return };
        if self.config.window_rules.is_empty() || toplevel.parent().is_some() || mode(window) != Mode::Normal {
            return;
        }
        let id = smithay::wayland::compositor::with_states(toplevel.wl_surface(), |s| {
            s.data_map.get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>().and_then(|d| d.lock().ok()?.app_id.clone())
        });
        match id.and_then(|id| self.config.window_rules.get(&id).copied()) {
            Some(Start::Maximised) => self.maximize(window),
            Some(Start::Left) => self.snap(window, Side::Left),
            Some(Start::Right) => self.snap(window, Side::Right),
            None => {}
        }
    }

    /// Asks a new window to be the size the preset sets, within its screen. Called before its first configure; a dialog
    /// keeps its own size.
    pub fn ask_new_size(&mut self, window: &Window) {
        let (width, height) = self.frames.metrics.new_size;
        let Some(toplevel) = window.toplevel() else { return };
        if (width, height) == (0, 0) || mode(window) != Mode::Normal || toplevel.parent().is_some() {
            return;
        }
        let Some(output) = self.output_for(window) else { return };
        let area = self.insets(window, Mode::Normal).inside(self.usable(&output));
        toplevel.with_pending_state(|s| s.size = Some((width.min(area.size.w), height.min(area.size.h)).into()));
    }

    /// Once a new window has a size: a dialog is centred over its parent, and every window is moved onto the screen.
    pub fn settle(&mut self, window: &Window) {
        let size = window.geometry().size;
        if !self.shown(window) || size.w <= 0 || size.h <= 0 {
            return;
        }
        {
            let mut p = placement(window);
            if p.placed || p.mode != Mode::Normal {
                return;
            }
            p.placed = true;
        }
        let parent = window.toplevel().and_then(|t| t.parent()).and_then(|s| self.window_of(&s));
        if let Some(parent) = parent.and_then(|p| self.space.element_geometry(&p)) {
            let centred = (parent.loc.x + (parent.size.w - size.w) / 2, parent.loc.y + (parent.size.h - size.h) / 2);
            self.space.relocate_element(window, centred);
        }
        let Some(location) = self.space.element_location(window) else { return };
        let Some(output) = self.output_for(window) else { return };
        let area = self.insets(window, Mode::Normal).inside(self.usable(&output));
        let x = keep_between(location.x, area.loc.x, area.loc.x + area.size.w - size.w);
        let y = keep_between(location.y, area.loc.y, area.loc.y + area.size.h - size.h);
        self.space.relocate_element(window, (x, y));
    }

    /// The screens and the parts of them left free by bars.
    pub fn layout(&self) -> Vec<(Rectangle<i32, Logical>, Rectangle<i32, Logical>)> {
        self.space.outputs().map(|o| (self.space.output_geometry(o).unwrap_or_default(), self.usable(o))).collect()
    }

    /// Screens or bars changed: maximised and full-screen windows follow, and no window is left outside.
    pub fn refit(&mut self) {
        let windows: Vec<Window> = self.space.elements().cloned().collect();
        for window in windows {
            if mode(&window) == Mode::Normal {
                self.keep_reachable(&window);
            } else {
                self.fit_to_screen(&window);
            }
        }
    }

    /// A shell surface drew or dropped its picture. A menu or launcher (on the overlay layer, able to take the keyboard)
    /// gets the keyboard as it appears, so it can be typed into at once. Bars are on the top layer and wait for a click.
    pub fn layer_committed(&mut self, surface: &WlSurface) {
        // a launcher appearing behind the lock gets nothing
        if self.lock.locked {
            return;
        }
        let found = self.space.outputs().find_map(|o| {
            layer_map_for_output(o).layer_for_surface(surface, WindowSurfaceType::TOPLEVEL).cloned()
        });
        let Some(layer) = found else { return };
        if !has_picture(surface) {
            self.shown_layers.remove(surface);
            return;
        }
        let appeared = self.shown_layers.insert(surface.clone());
        if appeared {
            layer.user_data().insert_if_missing(crate::animation::Mark::default);
            if let Some(mark) = layer.user_data().get::<crate::animation::Mark>() {
                mark.set(crate::animation::Arrival::Since(std::time::Instant::now()));
            }
        }
        if appeared && layer.layer() == Layer::Overlay && layer.can_receive_keyboard_focus() {
            self.close_menu_unless(Some(surface));
            let keyboard = self.seat.get_keyboard().unwrap();
            keyboard.set_focus(self, Some(surface.clone()), SERIAL_COUNTER.next_serial());
        }
    }

    /// A shell surface that asks for the whole keyboard (a launcher, a menu), topmost first.
    fn exclusive_layer(&self) -> Option<WlSurface> {
        for layer in [Layer::Overlay, Layer::Top] {
            for output in self.space.outputs() {
                // a full-screen window hides the top layer, so it cannot hold the keyboard there
                if layer == Layer::Top && self.fullscreen_on(output).is_some() {
                    continue;
                }
                let map = layer_map_for_output(output);
                let found = map
                    .layers_on(layer)
                    .rev()
                    .find(|l| l.cached_state().keyboard_interactivity == KeyboardInteractivity::Exclusive && has_picture(l.wl_surface()));
                if let Some(l) = found {
                    return Some(l.wl_surface().clone());
                }
            }
        }
        None
    }

    /// Keeps the keyboard where it belongs as shell surfaces and windows come and go.
    pub fn sync_keyboard(&mut self) {
        let keyboard = self.seat.get_keyboard().unwrap();
        // an open program menu holds the keyboard itself
        if keyboard.is_grabbed() {
            return;
        }
        let focus = keyboard.current_focus();
        if let Some(wanted) = self.exclusive_layer() {
            if focus.as_ref() != Some(&wanted) {
                keyboard.set_focus(self, Some(wanted), SERIAL_COUNTER.next_serial());
            }
            return;
        }
        // nobody has it: the person clicked empty ground
        let Some(focus) = focus else { return };
        let still_good = focus.is_alive()
            && (self.space.elements().any(|w| w.toplevel().is_some_and(|t| t.wl_surface() == &focus))
                || self.space.outputs().any(|o| {
                    layer_map_for_output(o)
                        .layer_for_surface(&focus, WindowSurfaceType::TOPLEVEL)
                        .is_some_and(|l| l.can_receive_keyboard_focus() && has_picture(l.wl_surface()))
                }));
        if !still_good {
            self.focus_top();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_share_the_screen_with_the_gap_around_and_between() {
        let area: Rectangle<i32, Logical> = Rectangle::new((10, 0).into(), (1001, 700).into());
        let (l, r) = (part_of(area, Side::Left, 0), part_of(area, Side::Right, 0));
        assert_eq!((l.loc.x, l.size.w, r.loc.x, r.size.w, r.size.h), (10, 500, 510, 501, 700));
        let (l, r) = (part_of(area, Side::Left, 12), part_of(area, Side::Right, 12));
        assert_eq!((l.loc.x, l.loc.y, l.size.w, l.size.h), (22, 12, 482, 676));
        assert_eq!(r.loc.x - (l.loc.x + l.size.w), 12);
        assert_eq!(area.loc.x + area.size.w - (r.loc.x + r.size.w), 12);
    }

    #[test]
    fn quarters_fill_the_halves_with_the_gap_between_them() {
        let area: Rectangle<i32, Logical> = Rectangle::new((0, 0).into(), (1000, 701).into());
        let half = part_of(area, Side::Left, 10);
        let (top, bottom) = (part_of(area, Side::TopLeft, 10), part_of(area, Side::BottomLeft, 10));
        assert_eq!((top.loc.x, top.size.w, bottom.loc.x, bottom.size.w), (half.loc.x, half.size.w, half.loc.x, half.size.w));
        assert_eq!((top.loc.y, bottom.loc.y - (top.loc.y + top.size.h)), (half.loc.y, 10));
        assert_eq!(bottom.loc.y + bottom.size.h, half.loc.y + half.size.h);
        assert_eq!(part_of(area, Side::TopRight, 10).loc.x, part_of(area, Side::Right, 10).loc.x);
    }

    #[test]
    fn steps_up_and_down_go_through_the_half() {
        assert_eq!(Side::Left.up(), Some(Side::TopLeft));
        assert_eq!(Side::TopLeft.up(), None);
        assert_eq!(Side::BottomRight.up(), Some(Side::Right));
        assert_eq!(Side::TopRight.down(), Some(Side::Right));
        assert_eq!(Side::Right.down(), Some(Side::BottomRight));
        assert_eq!(Side::BottomRight.down(), None);
        assert_eq!(Side::BottomLeft.moved(false), Side::BottomRight);
    }
}
