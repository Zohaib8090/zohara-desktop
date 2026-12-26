//! The window switcher: Alt+Tab or Super+Tab, with the key held, lists the windows of this desktop, most recently used
//! first, in a panel in the middle of the screen. Tab and the arrows choose, Escape gives up, and letting go of the held
//! key switches. A press and release within `QUICK` switches without the panel. Like the window menu it takes no grab:
//! while it is open no program gets the pointer, and the keys are the switcher's own.
//!
//! Snap assist uses the same panel in the free half of a screen after a window was snapped to the other half. It has no
//! held key: Return or a click on a row snaps the chosen window there, and any other key or shortcut closes it and goes
//! on to the program.

use std::{
    cell::RefCell,
    ops::Range,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            ImportAll, ImportMem,
            element::{Id, Kind, memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement}, solid::SolidColorRenderElement},
            utils::CommitCounter,
            Color32F,
        },
    },
    desktop::Window,
    input::keyboard::keysyms as xkb,
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        wayland_server::protocol::{wl_buffer::WlBuffer, wl_surface::WlSurface},
    },
    utils::{IsAlive, Logical, Point, Rectangle, Transform},
    wayland::{compositor::with_states, shell::xdg::XdgToplevelSurfaceData},
};

use super::menu::{EDGE, MenuMetrics, mark_at, mark_side, paint_marked};
use super::overview::icon_element;
use super::switcher_grid::{self, Grid, GridKept};
use crate::{
    config::{Action, SwitcherLook},
    render::{Drawn, Elements, Screen},
    state::State,
    toplevel_icon::icon_of,
    windows::{self, Mode},
};

/// How long the held key must stay down before the panel comes up.
pub const QUICK: Duration = Duration::from_millis(150);
/// How long the choice must rest on a window before it is shown (thumbnails only).
pub const PEEK_REST: Duration = Duration::from_millis(500);
/// Rows shown at once; a longer list scrolls with the choice.
const ROWS: usize = 10;

/// Counts the switchers opened, so that a timer only shows the one it was made for.
static OPENED: AtomicU64 = AtomicU64::new(1);

/// Snap assist's offer: the zone of a snap layout the chosen window goes into, and the layout the zone is one of (the
/// other zones of it are offered again after each choice).
#[derive(Debug, Clone, Copy)]
pub struct Snap {
    pub zone: Mode,
    pub layout: &'static [Mode],
}

/// The key that is held while the switcher is open: letting it go switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    Alt,
    Logo,
}

impl Held {
    /// The key a shortcut was pressed with: Alt first, then Super.
    pub fn of(alt: bool, logo: bool) -> Option<Self> {
        if alt {
            Some(Held::Alt)
        } else if logo {
            Some(Held::Logo)
        } else {
            None
        }
    }

    /// Either key of the pair.
    fn is(self, raw: u32) -> bool {
        match self {
            Held::Alt => raw == xkb::KEY_Alt_L || raw == xkb::KEY_Alt_R,
            Held::Logo => raw == xkb::KEY_Super_L || raw == xkb::KEY_Super_R,
        }
    }
}

/// The keys the open switcher takes for itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitcherKey {
    Next,
    Previous,
    Cancel,
    /// Return: switches to the chosen window (snap assist puts it in the free half).
    Confirm,
    /// Delete: closes the chosen window; the panel goes on with the others.
    Close,
    /// Up and Down: a row of the thumbnails. The rows of the list and the other panels take them as Previous and Next.
    Up,
    Down,
}

impl SwitcherKey {
    /// Tab (with Shift, the one before), the arrows, Return and Escape.
    pub fn of(raw: u32, shift: bool) -> Option<Self> {
        Some(match raw {
            xkb::KEY_Tab if shift => Self::Previous,
            xkb::KEY_Tab | xkb::KEY_Right => Self::Next,
            xkb::KEY_ISO_Left_Tab | xkb::KEY_Left => Self::Previous,
            xkb::KEY_Up => Self::Up,
            xkb::KEY_Down => Self::Down,
            xkb::KEY_Escape => Self::Cancel,
            xkb::KEY_Return | xkb::KEY_KP_Enter => Self::Confirm,
            xkb::KEY_Delete | xkb::KEY_KP_Delete => Self::Close,
            _ => return None,
        })
    }

    /// The step a switching shortcut takes when pressed again with the panel open.
    pub fn again(action: Action, shift: bool) -> Option<Self> {
        match action {
            Action::NextWindow | Action::NextProgramWindow => Some(if shift { Self::Previous } else { Self::Next }),
            _ => None,
        }
    }
}

/// What a painted panel was made from: when any of it changes the picture is painted again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PictureKey {
    pub(super) labels: Vec<String>,
    pub(super) selected: Option<usize>,
    pub(super) metrics: MenuMetrics,
    pub(super) light: bool,
    pub(super) scale: i32,
    /// A badge's title on each row (none where the row has a program's icon, or no marks at all).
    pub(super) badges: Vec<Option<String>>,
    /// How far the labels move right for the marks, in points.
    pub(super) indent: i32,
}

/// The last picture of a panel, kept until its key changes.
pub(super) type Kept = RefCell<Option<(PictureKey, MemoryRenderBuffer)>>;

/// How long a choice has rested: each move of the choice starts a new rest, and only the one that is still current when
/// its timer runs peeks at the window.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Rest(u64);

impl Rest {
    /// A new rest, which takes the place of the one before.
    pub fn start(&mut self) -> Rest {
        self.0 = self.0.wrapping_add(1);
        *self
    }

    /// Whether `armed` is the rest the choice is in now.
    pub fn is_current(self, armed: Rest) -> bool {
        self == armed
    }
}

pub struct Switcher {
    id: u64,
    /// The key that holds it open; none for snap assist, which stays until it is closed.
    held: Option<Held>,
    /// Snap assist: the zone the chosen window goes into. `None` for the switcher.
    snap: Option<Snap>,
    /// Snap assist: who had the keyboard when it opened. It goes when the keyboard goes elsewhere.
    focus: Option<WlSurface>,
    /// Most recently used first; the windows that closed have left it.
    pub(super) windows: Vec<Window>,
    pub(super) chosen: usize,
    /// Not until `QUICK` has passed: a quick press and release never shows the panel.
    shown: bool,
    /// The screen the panel is in the middle of, chosen when it opened.
    screen: Rectangle<i32, Logical>,
    picture: Kept,
    /// The panel is the grid of thumbnails (`switcher_grid`), not the rows: the look is chosen by the settings, and snap
    /// assist always has the rows.
    thumbnails: bool,
    /// Where the choice has rested since it last moved.
    rest: Rest,
    /// The window the choice rests on is shown: `self.peek` is set to it, and it is let go when the choice moves.
    peeking: bool,
    pub(super) grid_picture: GridKept,
    /// One for each row's attention sign, kept so that a still panel is not drawn again.
    dots: [Id; ROWS],
}

/// Whether a key is one the switcher that stays open takes for itself. With Super it is a shortcut (Super+Left snaps),
/// which closes the panel and acts.
pub fn own_of_staying(raw: u32, shift: bool, logo: bool) -> bool {
    !logo && SwitcherKey::of(raw, shift).is_some()
}

/// Which window the panel shows as chosen after the chosen one (at `chosen`, of `len`) has been closed: the one before
/// it when it was the last, and none when no window is left.
pub fn chosen_after_close(len: usize, chosen: usize) -> usize {
    match len.saturating_sub(1) {
        0 => 0,
        left => chosen.min(left - 1),
    }
}

/// The windows, in order, whose program is `program`.
pub fn of_program<W: Clone, P: PartialEq>(list: &[(W, P)], program: &P) -> Vec<W> {
    list.iter().filter(|(_, p)| p == program).map(|(w, _)| w.clone()).collect()
}

/// Whether the panel opens: with a key that holds it and something to switch between, or one that stays with any window.
fn opens(windows: usize, held: bool, sticky: bool) -> bool {
    if sticky { windows >= 1 } else { held && windows >= 2 }
}

/// The window one step on from `chosen`, going round at the ends.
fn step(len: usize, chosen: usize, key: SwitcherKey) -> usize {
    if len == 0 {
        return 0;
    }
    match key {
        SwitcherKey::Previous => (chosen + len - 1) % len,
        _ => (chosen + 1) % len,
    }
}

/// The rows shown: at most `rows`, and always the chosen one among them.
fn visible(len: usize, chosen: usize, rows: usize) -> Range<usize> {
    let start = chosen.saturating_sub(rows.saturating_sub(1)).min(len.saturating_sub(rows));
    start..(start + rows).min(len)
}

/// The panel for `rows` rows, in the middle of `screen`.
pub(super) fn panel(screen: Rectangle<i32, Logical>, metrics: MenuMetrics, rows: usize) -> Rectangle<i32, Logical> {
    let w = (metrics.width * 2).min(screen.size.w);
    let h = metrics.row * rows as i32 + 2 * EDGE;
    let x = screen.loc.x + (screen.size.w - w) / 2;
    let y = screen.loc.y + (screen.size.h - h) / 2;
    Rectangle::new((x, y).into(), (w, h).into())
}

/// The row of the panel at a point, as an index into the list; `rows` are the ones shown.
fn entry_at(area: Rectangle<i32, Logical>, row: i32, rows: Range<usize>, pos: Point<f64, Logical>) -> Option<usize> {
    if row <= 0 || !area.to_f64().contains(pos) {
        return None;
    }
    let down = pos.y - f64::from(area.loc.y + EDGE);
    if down < 0.0 {
        return None;
    }
    let i = rows.start + (down / f64::from(row)) as usize;
    (i < rows.end).then_some(i)
}

/// Where a press on the open panel fell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Press {
    Row(usize),
    /// The panel's own edge, above or below the rows.
    Edge,
    Outside,
}

pub(super) fn press_at(area: Rectangle<i32, Logical>, row: i32, rows: Range<usize>, pos: Point<f64, Logical>) -> Press {
    match entry_at(area, row, rows, pos) {
        Some(i) => Press::Row(i),
        None if area.to_f64().contains(pos) => Press::Edge,
        None => Press::Outside,
    }
}

/// The name of a window in the panel: its title, or a word when it has none.
pub(super) fn title_of(window: &Window) -> String {
    let title = window.toplevel().and_then(|t| {
        with_states(t.wl_surface(), |s| s.data_map.get::<XdgToplevelSurfaceData>().and_then(|d| d.lock().ok()?.title.clone()))
    });
    title.filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "Untitled".to_string())
}

impl Switcher {
    /// The windows the panel shows now.
    fn range(&self) -> Range<usize> {
        visible(self.windows.len(), self.chosen, ROWS)
    }

    /// The grid of thumbnails, when the panel is one.
    fn grid(&self) -> Option<Grid> {
        self.thumbnails.then(|| switcher_grid::layout(self.screen, self.windows.len(), self.chosen))
    }

    /// The window the choice goes to on a key: a row up or down in the thumbnails, the rows' step otherwise.
    fn moved(&self, key: SwitcherKey) -> usize {
        let len = self.windows.len();
        match self.grid() {
            Some(grid) => switcher_grid::move_choice(len, grid.cols, self.chosen, key),
            None => match key {
                SwitcherKey::Up => step(len, self.chosen, SwitcherKey::Previous),
                SwitcherKey::Down => step(len, self.chosen, SwitcherKey::Next),
                _ => step(len, self.chosen, key),
            },
        }
    }

    /// The window the choice rests on, while the thumbnail shows it: it is drawn in front of the others.
    pub fn peeked(&self) -> Option<&Window> {
        if self.peeking { self.windows.get(self.chosen) } else { None }
    }

    fn area(&self, metrics: MenuMetrics) -> Rectangle<i32, Logical> {
        panel(self.screen, metrics, self.windows.len().min(ROWS))
    }

    /// Whether the key is one that holds the switcher open.
    pub fn holds(&self, raw: u32) -> bool {
        self.held.is_some_and(|h| h.is(raw))
    }

    /// Whether no key holds it open and it is not snap assist: it stays until a window is chosen or it is given up.
    pub fn stays(&self) -> bool {
        self.held.is_none() && self.snap.is_none()
    }

    /// The zone snap assist offers, when this is snap assist.
    pub fn snap_offer(&self) -> Option<Snap> {
        self.snap
    }
}

impl State {
    /// Alt+Tab or Super+Tab. With two or more windows and a held key the panel comes up after `QUICK` (letting go sooner
    /// switches without it). Otherwise this is the plain switch to the next window.
    pub fn open_switcher(&mut self, held: Option<Held>, backward: bool) {
        self.open_switcher_of(held, backward, false, false);
    }

    /// Alt+`: the same panel, with only the windows of the program in use. With one window of it there is nothing to
    /// switch to, and the key does nothing.
    pub fn open_program_switcher(&mut self, held: Option<Held>, backward: bool) {
        self.open_switcher_of(held, backward, true, false);
    }

    /// Ctrl+Alt+Tab: the panel at once, open until a window is chosen or it is given up, also with one window.
    pub fn open_sticky_switcher(&mut self) {
        // not over a screen layout being asked about, nor while a part of the screen is being chosen: they have the keys
        if self.displays.is_some() || self.choosing() {
            return;
        }
        self.close_layouts();
        self.open_switcher_of(None, false, false, true);
    }

    fn open_switcher_of(&mut self, held: Option<Held>, backward: bool, one_program: bool, sticky: bool) {
        if self.switcher.is_some() {
            return;
        }
        let mut list = self.windows_of_desktop();
        if one_program {
            let Some(program) = self.focused_window().and_then(|w| self.program_of(&w)) else { return };
            let keyed: Vec<(Window, Option<String>)> = list.iter().map(|w| (w.clone(), self.program_of(w))).collect();
            list = of_program(&keyed, &Some(program));
            if list.len() < 2 {
                return;
            }
        }
        let screen = self
            .space
            .outputs()
            .filter_map(|o| self.space.output_geometry(o))
            .find(|g| g.to_f64().contains(self.pointer_location))
            .or_else(|| self.space.outputs().find_map(|o| self.space.output_geometry(o)));
        let (true, Some(screen)) = (opens(list.len(), held.is_some(), sticky) && !self.lock.locked, screen) else {
            if sticky {
                return;
            }
            match list.last() {
                // no key held: straight to the program's window left alone longest
                Some(last) if one_program => {
                    let last = last.clone();
                    self.focus_window(&last);
                }
                _ => self.next_window(),
            }
            return;
        };
        self.end_key_move(true);
        self.close_window_menu();
        self.dismiss_popups();
        let len = list.len();
        let chosen = step(len, 0, if backward { SwitcherKey::Previous } else { SwitcherKey::Next });
        let id = OPENED.fetch_add(1, Ordering::Relaxed);
        let thumbnails = self.config.windows.switcher == SwitcherLook::Thumbnails;
        self.switcher = Some(Switcher {
            id,
            held,
            snap: None,
            focus: None,
            windows: list,
            chosen,
            shown: sticky,
            screen,
            picture: RefCell::default(),
            thumbnails,
            rest: Rest::default(),
            peeking: false,
            grid_picture: GridKept::default(),
            dots: std::array::from_fn(|_| Id::new()),
        });
        if sticky {
            eprintln!("switcher: open until chosen, {len} windows");
        } else {
            let added = self.handle.insert_source(Timer::from_duration(QUICK), move |_, _, state| {
                if let Some(s) = state.switcher.as_mut().filter(|s| s.id == id) {
                    s.shown = true;
                }
                TimeoutAction::Drop
            });
            if let Err(e) = added {
                eprintln!("zohara-session: the window switcher will not show its panel: {e}");
            }
        }
        self.arm_peek();
        self.pointer_back();
    }

    /// Tab, the arrows or Escape while the switcher is open.
    pub fn switcher_key(&mut self, key: SwitcherKey) {
        match key {
            SwitcherKey::Cancel => {
                self.close_switcher();
            }
            SwitcherKey::Next | SwitcherKey::Previous | SwitcherKey::Up | SwitcherKey::Down => {
                if let Some(s) = self.switcher.as_mut() {
                    s.chosen = s.moved(key);
                }
                self.arm_peek();
            }
            SwitcherKey::Confirm => self.finish_switcher(),
            SwitcherKey::Close => self.close_chosen(),
        }
    }

    /// The choice moved, or the panel opened: the window that was peeked at is let go, and the one chosen is peeked at
    /// when it has rested for `PEEK_REST`. Only the thumbnails peek, and only while the setting is on. A move starts a
    /// new rest, so a timer from before does nothing.
    fn arm_peek(&mut self) {
        let on = self.config.windows.switcher_peek();
        let Some(s) = self.switcher.as_mut() else { return };
        if std::mem::take(&mut s.peeking) {
            self.peek = None;
        }
        if !s.thumbnails || !on {
            return;
        }
        let armed = s.rest.start();
        let id = s.id;
        let added = self.handle.insert_source(Timer::from_duration(PEEK_REST), move |_, _, state| {
            if let Some(s) = state.switcher.as_mut().filter(|s| s.id == id && s.rest.is_current(armed)) {
                let window = s.windows.get(s.chosen).filter(|w| w.alive() && !state.minimized.contains(*w)).cloned();
                if let Some(surface) = window.and_then(|w| w.toplevel().map(|t| t.wl_surface().clone())) {
                    state.peek = Some(surface);
                    s.peeking = true;
                }
            }
            TimeoutAction::Drop
        });
        if let Err(e) = added {
            eprintln!("zohara-session: the window switcher will not peek: {e}");
        }
    }

    /// Delete: asks the chosen window to close and takes it out of the panel. A window that will not close stays open
    /// and is simply not in the panel any more.
    fn close_chosen(&mut self) {
        let Some(s) = self.switcher.as_mut() else { return };
        // snap assist does not close windows, and nothing is closed before the panel shows which
        if !s.shown || s.snap.is_some() || s.chosen >= s.windows.len() {
            return;
        }
        let window = s.windows.remove(s.chosen);
        s.chosen = chosen_after_close(s.windows.len() + 1, s.chosen);
        let empty = s.windows.is_empty();
        windows::close(&window);
        if empty {
            self.close_switcher();
        } else {
            self.arm_peek();
        }
    }

    /// Ends the switcher and switches to the window it has chosen. Letting go of the held key and a click on an entry
    /// both do this.
    pub fn finish_switcher(&mut self) {
        let Some(s) = self.switcher.take() else { return };
        if s.peeking {
            self.peek = None;
        }
        if let Some(window) = s.windows.get(s.chosen).filter(|w| w.alive()).cloned() {
            match s.snap {
                // in front and typed into, or it could land under another window and not be seen; then it takes
                // its zone, and the zones still free are offered
                Some(snap) => {
                    self.focus_window(&window);
                    self.snap_zone(&window, snap.zone, snap.layout);
                }
                None => self.focus_window(&window),
            }
        }
        self.pointer_back();
    }

    /// After a window went into a zone: the first free zone of its layout is offered to the other windows of this
    /// screen. Not when there is no other window, while a window is dragged, or when the lock is on.
    pub fn offer_snap_assist(&mut self, window: &Window, placed: Mode, layout: &'static [Mode]) {
        if !self.config.appearance.snap_assist() || self.lock.locked || self.switcher.is_some() || self.snap_hint.rect.is_some() {
            return;
        }
        // closed, minimised or moved on since it was placed
        if !window.alive() || self.space.element_location(window).is_none() || windows::mode(window) != placed {
            return;
        }
        // a program's open menu holds the pointer, and would be left over the panel
        self.dismiss_popups();
        // something else is being dragged
        if self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) || self.seat.get_touch().is_some_and(|t| t.is_grabbed()) {
            return;
        }
        let Some(output) = self.output_for(window) else { return };
        let on_screen = |w: &Window| w != window && w.alive() && self.space.element_location(w).is_some() && self.output_for(w).as_ref() == Some(&output);
        let modes: Vec<Mode> = self.space.elements().filter(|w| on_screen(w)).map(windows::mode).collect();
        let usable = self.usable(&output);
        let gap = self.frames.metrics.gap;
        let Some(free) = layout.iter().copied().find(|z| *z != placed && windows::zone_free(usable, gap, *z, modes.iter().copied())) else { return };
        // not one that is too big for the zone, nor one that has its own zone of this layout already
        let suits = |w: &Window| {
            let own = windows::mode(w);
            let has_zone = own != placed && layout.contains(&own);
            !has_zone && super::layouts::fits(free, usable, gap, self.insets(w, free), super::layouts::min_size(w))
        };
        let list: Vec<Window> = self.windows_of_desktop().into_iter().filter(|w| on_screen(w) && suits(w)).collect();
        if list.is_empty() {
            return;
        }
        let screen = windows::zone_rect(usable, free, gap);
        let id = OPENED.fetch_add(1, Ordering::Relaxed);
        let snap = Some(Snap { zone: free, layout });
        let focus = self.seat.get_keyboard().and_then(|k| k.current_focus());
        self.switcher = Some(Switcher {
            id,
            held: None,
            snap,
            focus,
            windows: list,
            chosen: 0,
            shown: true,
            screen,
            picture: RefCell::default(),
            thumbnails: false,
            rest: Rest::default(),
            peeking: false,
            grid_picture: GridKept::default(),
            dots: std::array::from_fn(|_| Id::new()),
        });
        self.pointer_back();
    }

    /// Takes snap assist away, when it is open; the switcher is left as it is.
    pub fn close_snap_assist(&mut self) {
        if self.switcher.as_ref().is_some_and(|s| s.snap.is_some()) {
            self.close_switcher();
        }
    }

    /// Closes the switcher and changes nothing. True when it was open.
    pub fn close_switcher(&mut self) -> bool {
        let Some(s) = self.switcher.take() else { return false };
        if s.peeking {
            self.peek = None;
        }
        self.pointer_back();
        true
    }

    /// The pointer goes back to what is under it, once the switcher no longer takes it.
    pub(super) fn pointer_back(&mut self) {
        if !self.lock.locked {
            self.pointer_to(self.pointer_location, smithay::backend::input::InputTime::now());
        }
    }

    /// Called every round: a window that closed leaves the list, and the panel goes with the lock. Snap assist also
    /// drops a window that was minimised meanwhile, and goes when the keyboard went elsewhere (a launcher, a program
    /// that came forward): its keys would otherwise be taken from whoever has it now.
    pub fn check_switcher(&mut self) {
        let focus = self.seat.get_keyboard().and_then(|k| k.current_focus());
        let Some(s) = self.switcher.as_ref() else { return };
        // one that stays does not outlast its screen, nor take the keys from the password dialog
        if s.stays() && (self.admin_dialog().is_some() || !self.space.outputs().any(|o| self.space.output_geometry(o) == Some(s.screen))) {
            self.close_switcher();
            return;
        }
        let Some(s) = self.switcher.as_mut() else { return };
        if s.snap.is_some() && s.focus != focus {
            self.close_switcher();
            return;
        }
        let (snap, space) = (s.snap.is_some(), &self.space);
        let before = s.windows.len();
        s.windows.retain(|w| w.alive() && (!snap || space.element_location(w).is_some()));
        let gone = s.windows.len() != before;
        if self.lock.locked || s.windows.is_empty() {
            self.close_switcher();
            return;
        }
        s.chosen = s.chosen.min(s.windows.len() - 1);
        // the window peeked at may have gone: the choice is peeked at again
        if gone {
            self.arm_peek();
        }
    }

    /// A pointer button while the switcher is open: a click on a row chooses it, one anywhere else gives up. True when
    /// the button is the switcher's, so that no program gets it. A press before the panel came up counts as usual.
    pub fn switcher_button(&mut self, code: u32, pressed: bool) -> bool {
        if !pressed {
            if self.swallowed_button == Some(code) {
                self.swallowed_button = None;
                return true;
            }
            return false;
        }
        let Some(s) = self.switcher.as_ref() else { return false };
        if !s.shown {
            self.close_switcher();
            return false;
        }
        let code_is_ours = self.switcher_press(self.pointer_location);
        if code_is_ours {
            self.swallowed_button = Some(code);
        }
        code_is_ours
    }

    /// A finger put down while the switcher or snap assist is open: a tap on a row or a cell chooses it, as a click
    /// does. True when the finger is the panel's. A finger before the panel came up counts as usual.
    pub fn switcher_touch(&mut self, at: Point<f64, Logical>) -> bool {
        if self.switcher.as_ref().is_some_and(|s| !s.shown) {
            self.close_switcher();
            return false;
        }
        self.switcher_press(at)
    }

    /// A press on or beside the panel. True when no program is to get it.
    fn switcher_press(&mut self, at: Point<f64, Logical>) -> bool {
        let Some(s) = self.switcher.as_ref() else { return false };
        let snap = s.snap.is_some();
        let press = match s.grid() {
            Some(grid) => grid.press(at),
            None => press_at(s.area(self.frames.metrics.menu), self.frames.metrics.menu.row, s.range(), at),
        };
        match press {
            Press::Row(i) => {
                if let Some(s) = self.switcher.as_mut() {
                    s.chosen = i;
                }
                self.finish_switcher();
            }
            // snap assist gives up on a press elsewhere, and that press goes to the program under it
            Press::Outside if snap => {
                self.close_switcher();
                return false;
            }
            Press::Edge if snap => {}
            Press::Edge | Press::Outside => {
                self.close_switcher();
            }
        }
        true
    }
}

/// The panel on this screen, if it is up and in the middle of it.
pub fn draw<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let Some(s) = &state.switcher else { return };
    if !s.shown {
        return;
    }
    if let Some(grid) = s.grid() {
        switcher_grid::draw(renderer, state, screen, out, s, &grid);
        return;
    }
    let area = s.area(state.frames.metrics.menu);
    let range = s.range();
    // a capture does not get the title of a window kept out of it
    let hidden = |w: &Window| screen.capture && windows::hidden_from_capture(w);
    let labels = s.windows[range.clone()].iter().map(|w| if hidden(w) { String::new() } else { title_of(w) }).collect();
    // a program's icon, the same as in the overview; none for a window kept out of captures
    let icons = s.windows[range.clone()].iter().map(|w| if hidden(w) { None } else { icon_of(w).map(|icon| (w.clone(), icon)) }).collect();
    // pushed first: in front of the panel
    for (row, window) in s.windows[range.clone()].iter().enumerate() {
        if screen.area.overlaps(area) && state.protocols.attention.contains(window) {
            let mut at = row_dot(area, state.frames.metrics.menu.row, row);
            at.loc -= screen.area.loc;
            let geometry = at.to_f64().to_physical(screen.scale).to_i32_round();
            let [r, g, b] = switcher_grid::DOT_COLOUR.map(|c| f32::from(c) / 255.0);
            let id = s.dots[row].clone();
            out.push(Elements::Solid(SolidColorRenderElement::new(id, geometry, CommitCounter::default(), Color32F::new(r, g, b, 1.0), Kind::Unspecified)));
        }
    }
    draw_rows(renderer, state, screen, out, area, labels, icons, Some(s.chosen - range.start), &s.picture);
}

/// Where the sign that a row's window asked for attention is: at the right end of the row.
fn row_dot(area: Rectangle<i32, Logical>, row: i32, index: usize) -> Rectangle<i32, Logical> {
    let side = switcher_grid::DOT;
    let x = area.loc.x + area.size.w - EDGE - side - 4;
    let y = area.loc.y + EDGE + row * index as i32 + (row - side) / 2;
    Rectangle::new((x, y).into(), (side, side).into())
}

/// Paints a panel of rows in `area`, the chosen one lit, and adds it to `out`. The picture is kept in `kept` until its
/// labels, selection, look or scale change. Shared by the window switcher and the displays panel.
///
/// `icons` is one entry per row (a program's icon, or none): with it, each row has a mark at its left, the icon or else
/// the letter of its title, and the labels move right to make room. The displays panel gives none.
pub(super) fn draw_rows<R>(
    renderer: &mut R,
    state: &State,
    screen: &Screen,
    out: &mut Drawn<R>,
    area: Rectangle<i32, Logical>,
    labels: Vec<String>,
    icons: Vec<Option<(Window, WlBuffer)>>,
    selected: Option<usize>,
    kept: &Kept,
) where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    if !screen.area.overlaps(area) {
        return;
    }
    let metrics = state.frames.metrics.menu;
    let marked = !icons.is_empty();
    let badges = labels.iter().enumerate().map(|(i, title)| (marked && icons.get(i).is_none_or(Option::is_none) && !title.is_empty()).then(|| title.clone())).collect();
    let indent = if marked { mark_side(metrics.row) + 6 } else { 0 };
    let key = PictureKey { labels, selected, metrics, light: state.frames.metrics.light, scale: screen.scale.ceil() as i32, badges, indent };
    let mut kept = kept.borrow_mut();
    if kept.as_ref().is_none_or(|(old, _)| *old != key) {
        let (w, h) = (area.size.w * key.scale, area.size.h * key.scale);
        let labels: Vec<&str> = key.labels.iter().map(String::as_str).collect();
        let marks: Vec<Option<&str>> = key.badges.iter().map(Option::as_deref).collect();
        let pixels = paint_marked(state.frames.pictures.font.as_ref(), &labels, key.selected, key.metrics, key.light, key.scale, (w, h), &marks, key.indent);
        let buffer = MemoryRenderBuffer::from_slice(&pixels, Fourcc::Argb8888, (w, h), key.scale, Transform::Normal, None);
        *kept = Some((key, buffer));
    }
    let Some((_, buffer)) = kept.as_ref() else { return };
    // the programs' icons, in front of the panel
    let side = mark_side(metrics.row);
    for (i, (window, buffer)) in icons.iter().enumerate().filter_map(|(i, b)| Some((i, b.as_ref()?))) {
        let at = (area.loc + mark_at(i, metrics) - screen.area.loc).to_f64().to_physical(screen.scale);
        if let Some(e) = icon_element(renderer, window, buffer, at, side) {
            out.push(Elements::Icon(e));
        }
    }
    let at = (area.loc - screen.area.loc).to_f64().to_physical(screen.scale);
    if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(renderer, at, buffer, None, None, None, Kind::Unspecified) {
        out.push(Elements::Picture(e));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_window_stays_in_range_when_one_closes() {
        assert_eq!(chosen_after_close(1, 0), 0, "the last window leaves nothing");
        assert_eq!(chosen_after_close(3, 0), 0, "the one after moves into its place");
        assert_eq!(chosen_after_close(3, 2), 1, "the last one closed: the one before");
    }

    #[test]
    fn only_the_windows_of_the_program_are_listed_in_order() {
        let list = [("a1", 1), ("b", 2), ("a2", 1), ("a3", 1)];
        assert_eq!(of_program(&list, &1), vec!["a1", "a2", "a3"]);
        assert!(of_program(&list, &9).is_empty());
    }

    #[test]
    fn the_switching_shortcut_pressed_again_steps() {
        assert_eq!(SwitcherKey::again(Action::NextProgramWindow, false), Some(SwitcherKey::Next));
        assert_eq!(SwitcherKey::again(Action::NextProgramWindow, true), Some(SwitcherKey::Previous));
        assert_eq!(SwitcherKey::again(Action::Close, false), None);
    }

    #[test]
    fn delete_closes_and_is_not_a_typed_key() {
        assert_eq!(SwitcherKey::of(xkb::KEY_Delete, false), Some(SwitcherKey::Close));
        assert_eq!(SwitcherKey::of(xkb::KEY_KP_Delete, false), Some(SwitcherKey::Close));
    }

    #[test]
    fn a_panel_that_stays_opens_with_one_window_and_a_held_one_needs_two() {
        assert!(opens(1, false, true) && opens(3, false, true));
        assert!(!opens(0, false, true));
        assert!(!opens(1, true, false) && !opens(3, false, false));
        assert!(opens(2, true, false));
        assert_eq!(step(1, 0, SwitcherKey::Next), 0, "one window: the choice stays on it");
    }

    #[test]
    fn a_shortcut_with_super_is_not_a_key_of_the_panel_that_stays() {
        assert!(own_of_staying(xkb::KEY_Left, false, false) && own_of_staying(xkb::KEY_Tab, true, false));
        assert!(!own_of_staying(xkb::KEY_Left, false, true), "Super+Left snaps");
        assert!(!own_of_staying(xkb::KEY_Return, false, true));
        assert!(!own_of_staying(xkb::KEY_l, false, false));
    }

    #[test]
    fn a_rows_attention_sign_is_inside_its_row() {
        let metrics = MenuMetrics::from(&ui_sizes::WindowMenuSizes::default());
        let area = panel(Rectangle::new((0, 0).into(), (1280, 800).into()), metrics, 3);
        for i in 0..3 {
            let dot = row_dot(area, metrics.row, i);
            let top = area.loc.y + EDGE + metrics.row * i as i32;
            assert!(dot.loc.y >= top && dot.loc.y + dot.size.h <= top + metrics.row);
            assert!(dot.loc.x > area.loc.x + area.size.w / 2 && dot.loc.x + dot.size.w <= area.loc.x + area.size.w - EDGE);
        }
    }

    #[test]
    fn the_choice_goes_round_both_ways() {
        assert_eq!(step(3, 0, SwitcherKey::Next), 1);
        assert_eq!(step(3, 2, SwitcherKey::Next), 0);
        assert_eq!(step(3, 0, SwitcherKey::Previous), 2);
        assert_eq!(step(0, 0, SwitcherKey::Next), 0);
    }

    #[test]
    fn a_long_list_shows_the_chosen_row() {
        assert_eq!(visible(3, 2, 10), 0..3);
        assert_eq!(visible(20, 5, 10), 0..10);
        assert_eq!(visible(20, 12, 10), 3..13);
        assert_eq!(visible(20, 19, 10), 10..20);
        for chosen in 0..20 {
            assert!(visible(20, chosen, 10).contains(&chosen));
        }
    }

    #[test]
    fn the_panel_sits_in_the_middle_of_its_screen() {
        let screen = Rectangle::new((1280, 0).into(), (1000, 800).into());
        let metrics = MenuMetrics::from(&ui_sizes::WindowMenuSizes::default());
        let a = panel(screen, metrics, 3);
        assert_eq!((a.size.w, a.size.h), (400, 3 * 32 + 12));
        assert_eq!(a.loc.x, 1280 + (1000 - 400) / 2);
        assert_eq!(a.loc.y, (800 - a.size.h) / 2);
    }

    #[test]
    fn a_row_is_found_by_point() {
        let area = Rectangle::new((100, 100).into(), (400, 108).into());
        assert_eq!(entry_at(area, 32, 0..3, (150.0, 105.0).into()), None, "the edge above");
        assert_eq!(entry_at(area, 32, 0..3, (150.0, 106.0).into()), Some(0));
        assert_eq!(entry_at(area, 32, 0..3, (150.0, 140.0).into()), Some(1));
        assert_eq!(entry_at(area, 32, 0..2, (150.0, 170.0).into()), None, "past the rows shown");
        assert_eq!(entry_at(area, 32, 4..6, (150.0, 140.0).into()), Some(5), "a scrolled list counts from its first row");
        assert_eq!(entry_at(area, 32, 0..3, (99.0, 120.0).into()), None);
    }

    #[test]
    fn a_press_is_on_a_row_on_the_edge_or_outside() {
        let area = Rectangle::new((100, 100).into(), (400, 108).into());
        assert_eq!(press_at(area, 32, 0..3, (150.0, 140.0).into()), Press::Row(1));
        assert_eq!(press_at(area, 32, 0..3, (150.0, 102.0).into()), Press::Edge);
        assert_eq!(press_at(area, 32, 0..3, (150.0, 205.0).into()), Press::Edge);
        assert_eq!(press_at(area, 32, 0..3, (600.0, 140.0).into()), Press::Outside);
    }

    #[test]
    fn only_the_last_rest_is_wanted() {
        let mut rest = Rest::default();
        let first = rest.start();
        assert!(rest.is_current(first));
        let second = rest.start();
        assert!(!rest.is_current(first), "a move starts a new rest, and the old timer does nothing");
        assert!(rest.is_current(second));
    }

    #[test]
    fn keys_and_held_keys_are_recognised() {
        assert_eq!(SwitcherKey::of(xkb::KEY_Tab, false), Some(SwitcherKey::Next));
        assert_eq!(SwitcherKey::of(xkb::KEY_Tab, true), Some(SwitcherKey::Previous));
        assert_eq!(SwitcherKey::of(xkb::KEY_ISO_Left_Tab, true), Some(SwitcherKey::Previous));
        assert_eq!(SwitcherKey::of(xkb::KEY_Left, false), Some(SwitcherKey::Previous));
        assert_eq!(SwitcherKey::of(xkb::KEY_Up, false), Some(SwitcherKey::Up));
        assert_eq!(SwitcherKey::of(xkb::KEY_Right, false), Some(SwitcherKey::Next));
        assert_eq!(SwitcherKey::of(xkb::KEY_Down, false), Some(SwitcherKey::Down));
        assert_eq!(SwitcherKey::of(xkb::KEY_Escape, false), Some(SwitcherKey::Cancel));
        assert_eq!(SwitcherKey::of(xkb::KEY_Return, false), Some(SwitcherKey::Confirm));
        assert_eq!(SwitcherKey::of(xkb::KEY_KP_Enter, false), Some(SwitcherKey::Confirm));
        assert_eq!(SwitcherKey::of(xkb::KEY_a, false), None);
        assert_eq!(Held::of(true, true), Some(Held::Alt));
        assert_eq!(Held::of(false, true), Some(Held::Logo));
        assert_eq!(Held::of(false, false), None);
        assert!(Held::Alt.is(xkb::KEY_Alt_R) && !Held::Alt.is(xkb::KEY_Super_L));
        assert!(Held::Logo.is(xkb::KEY_Super_L) && !Held::Logo.is(xkb::KEY_Alt_L));
    }

    #[test]
    fn a_quick_switch_is_under_a_fifth_of_a_second() {
        assert_eq!(QUICK, Duration::from_millis(150));
    }
}
