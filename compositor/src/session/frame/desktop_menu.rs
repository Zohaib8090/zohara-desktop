//! The menu of the empty desktop: a right click pressed and let go on bare wallpaper, or one finger held there without
//! moving 10 points or more for 600 ms. It is drawn with the rows of the window switcher (`draw_rows`) in the window
//! menu's size, and its entries are the usual shortcuts: files, terminal, run, overview, the wallpaper window,
//! displays, the list of the shortcuts, settings (only when installed) and lock. It takes no grab: while it is open no
//! program has the pointer (`surface_under`). A press outside it closes it and does nothing else. It never opens while
//! the screen is locked.

use std::{cell::RefCell, time::Duration};

use smithay::{
    backend::{
        input::{InputTime, TouchSlot},
        renderer::{ImportAll, ImportMem},
    },
    input::pointer::CursorImageStatus,
    reexports::calloop::timer::{TimeoutAction, Timer},
    utils::{Logical, Point, Rectangle},
};

use super::{
    menu::{MenuKey, placed, row_at, step},
    switcher::{Kept, draw_rows},
};
use crate::{
    config::Action,
    render::{Drawn, Screen},
    state::State,
};

/// A finger held this long on bare wallpaper opens the menu.
const HOLD: Duration = Duration::from_millis(600);
/// A finger that has moved this far (in points, either way) was not holding still.
const MOVED: f64 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    Files,
    Terminal,
    Run,
    Overview,
    Wallpaper,
    Displays,
    Shortcuts,
    Settings,
    Lock,
}

impl Entry {
    pub fn label(self) -> &'static str {
        match self {
            Self::Files => "Open files",
            Self::Terminal => "Terminal",
            Self::Run => "Run a command",
            Self::Overview => "Overview",
            Self::Wallpaper => "Change wallpaper",
            Self::Displays => "Displays",
            Self::Shortcuts => "Keyboard shortcuts",
            Self::Settings => "Settings",
            Self::Lock => "Lock",
        }
    }

    /// The shortcut the entry does; Settings is a program, not an action.
    fn action(self) -> Option<Action> {
        Some(match self {
            Self::Files => Action::Files,
            Self::Terminal => Action::Terminal,
            Self::Run => Action::Run,
            Self::Overview => Action::Overview,
            Self::Wallpaper => Action::Wallpaper,
            Self::Displays => Action::Displays,
            Self::Shortcuts => Action::Shortcuts,
            Self::Lock => Action::Lock,
            Self::Settings => return None,
        })
    }
}

/// The entries, top to bottom. Settings is there only when it is installed.
pub fn entries(settings_installed: bool) -> Vec<Entry> {
    let mut list = vec![Entry::Files, Entry::Terminal, Entry::Run, Entry::Overview, Entry::Wallpaper, Entry::Displays, Entry::Shortcuts];
    if settings_installed {
        list.push(Entry::Settings);
    }
    list.push(Entry::Lock);
    list
}

/// Whether a finger that was at `from` and is now at `to` has moved too far to be holding still.
pub(super) fn moved_away(from: Point<f64, Logical>, to: Point<f64, Logical>) -> bool {
    (to.x - from.x).abs().max((to.y - from.y).abs()) >= MOVED
}

/// The menu while it is open.
pub struct DesktopMenu {
    area: Rectangle<i32, Logical>,
    entries: Vec<Entry>,
    selected: Option<usize>,
    /// A press that began on the menu: the pointer's (`None`) or a finger's. Only its release chooses.
    pressed: Option<Option<TouchSlot>>,
    picture: Kept,
}

/// A finger on bare wallpaper that may still open the menu.
struct Hold {
    slot: TouchSlot,
    at: Point<f64, Logical>,
    /// Tells this hold's timer apart from the ones before it.
    id: u64,
}

/// Everything the desktop menu keeps in the compositor.
#[derive(Default)]
pub struct DesktopMenus {
    pub open: Option<DesktopMenu>,
    /// The right button went down on bare wallpaper with nothing open: its release opens the menu.
    press: bool,
    hold: Option<Hold>,
    holds: u64,
}

impl State {
    /// Whether any other panel or menu is open, so that the desktop menu must wait.
    fn other_panel_open(&self) -> bool {
        self.choosing()
            || self.window_menu.is_some()
            || self.switcher.is_some()
            || self.overview.is_some()
            || self.displays.is_some()
            || self.layouts.is_some()
            || self.key_move.is_some()
            || self.popup_grab.is_some()
    }

    /// Opens the menu at `at`, if the setting allows it, the screen is not locked and nothing else is open.
    pub fn open_desktop_menu(&mut self, at: Point<f64, Logical>) {
        if !self.config.windows.desktop_menu() || self.lock.locked || self.other_panel_open() {
            return;
        }
        let Some(screen) = self.space.outputs().filter_map(|o| self.space.output_geometry(o)).find(|g| g.to_f64().contains(at)) else {
            return;
        };
        let entries = entries(crate::lock::on_path("zohara-settings"));
        let area = placed((at.x.floor() as i32, at.y.floor() as i32), &self.frames.metrics.menu, entries.len() as i32, screen);
        self.desktop_menu.open = Some(DesktopMenu { area, entries, selected: None, pressed: None, picture: RefCell::default() });
        self.cursor_status = CursorImageStatus::default_named();
        self.pointer_to(self.pointer_location, InputTime::now());
    }

    /// True when there was a menu to close.
    pub fn close_desktop_menu(&mut self) -> bool {
        if self.desktop_menu.open.take().is_none() {
            return false;
        }
        if !self.lock.locked {
            self.pointer_to(self.pointer_location, InputTime::now());
        }
        true
    }

    /// Called every round: the menu goes when the screen locks, the setting is turned off, or its screen goes.
    pub fn check_desktop_menu(&mut self) {
        let Some(menu) = &self.desktop_menu.open else { return };
        let gone = self.lock.locked
            // Alt+Tab, the overview and the like can be opened from the keys or a command while it is up
            || self.other_panel_open()
            || !self.config.windows.desktop_menu()
            || !self.space.outputs().any(|o| self.space.output_geometry(o).is_some_and(|g| g.overlaps(menu.area)));
        if gone {
            self.close_desktop_menu();
        }
    }

    pub fn desktop_menu_motion(&mut self, to: Point<f64, Logical>) {
        let row = self.frames.metrics.menu.row;
        if let Some(menu) = self.desktop_menu.open.as_mut() {
            if let Some(i) = row_at(menu.area, row, menu.entries.len(), to) {
                menu.selected = Some(i);
            }
        }
    }

    /// A button or finger went down; true when it is on the menu.
    pub fn desktop_menu_press(&mut self, at: Point<f64, Logical>, finger: Option<TouchSlot>) -> bool {
        let Some(menu) = self.desktop_menu.open.as_mut() else { return false };
        if !menu.area.to_f64().contains(at) {
            return false;
        }
        menu.pressed = Some(finger);
        self.desktop_menu_motion(at);
        true
    }

    pub fn desktop_menu_release(&mut self, at: Point<f64, Logical>, finger: Option<TouchSlot>) {
        let row = self.frames.metrics.menu.row;
        let Some(menu) = self.desktop_menu.open.as_mut() else { return };
        if menu.pressed != Some(finger) {
            return;
        }
        menu.pressed = None;
        if let Some(i) = row_at(menu.area, row, menu.entries.len(), at) {
            self.desktop_menu_choose(i);
        }
    }

    pub fn desktop_menu_key(&mut self, key: MenuKey) {
        let Some(menu) = self.desktop_menu.open.as_mut() else { return };
        match key {
            MenuKey::Up => menu.selected = Some(step(menu.selected, false, menu.entries.len())),
            MenuKey::Down => menu.selected = Some(step(menu.selected, true, menu.entries.len())),
            MenuKey::Choose => {
                if let Some(i) = menu.selected {
                    self.desktop_menu_choose(i);
                }
            }
            MenuKey::Close => {
                self.close_desktop_menu();
            }
        }
    }

    fn desktop_menu_choose(&mut self, row: usize) {
        let Some(entry) = self.desktop_menu.open.as_ref().and_then(|m| m.entries.get(row).copied()) else { return };
        self.close_desktop_menu();
        match entry.action() {
            Some(action) => self.act(action),
            None => self.spawn("exec zohara-settings"),
        }
    }

    /// A finger went down on bare wallpaper with nothing else in the way: held for `HOLD`, the menu opens there.
    pub fn desktop_hold_start(&mut self, slot: TouchSlot, at: Point<f64, Logical>) {
        self.desktop_menu.holds = self.desktop_menu.holds.wrapping_add(1);
        let this = self.desktop_menu.holds;
        self.desktop_menu.hold = Some(Hold { slot, at, id: this });
        let added = self.handle.insert_source(Timer::from_duration(HOLD), move |_, _, state| {
            if state.desktop_menu.hold.as_ref().is_some_and(|h| h.id == this) {
                if let Some(hold) = state.desktop_menu.hold.take() {
                    state.open_desktop_menu(hold.at);
                }
            }
            TimeoutAction::Drop
        });
        if let Err(e) = added {
            eprintln!("zohara-session: holding the desktop will not open its menu: {e}");
        }
    }

    /// A finger moved: one that went too far no longer holds still.
    pub fn desktop_hold_motion(&mut self, slot: TouchSlot, to: Point<f64, Logical>) {
        if self.desktop_menu.hold.as_ref().is_some_and(|h| h.slot == slot && moved_away(h.at, to)) {
            self.desktop_menu.hold = None;
        }
    }

    /// A finger lifted: if it was the one held, the hold is over. Gives where it landed when it was still holding (a tap).
    pub fn desktop_hold_end(&mut self, slot: TouchSlot) -> Option<Point<f64, Logical>> {
        self.desktop_menu.hold.take_if(|h| h.slot == slot).map(|h| h.at)
    }

    /// A second finger came down: no hold can be a single finger's any more.
    pub fn desktop_hold_cancel(&mut self) {
        self.desktop_menu.hold = None;
    }

    /// A right button went down: on bare wallpaper with nothing open, its release will open the menu.
    pub fn desktop_menu_right_down(&mut self, at: Point<f64, Logical>, grabbed: bool) {
        self.desktop_menu.press = !grabbed && self.desktop_menu.open.is_none() && self.hit(at).is_none();
    }

    /// A right button came up: on bare wallpaper, having gone down there, the menu opens.
    pub fn desktop_menu_right_up(&mut self, at: Point<f64, Logical>) {
        if std::mem::take(&mut self.desktop_menu.press) && self.hit(at).is_none() {
            self.open_desktop_menu(at);
        }
    }
}

/// The desktop menu on this screen, if it is there.
pub fn draw<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let Some(menu) = &state.desktop_menu.open else { return };
    let labels = menu.entries.iter().map(|e| e.label().to_owned()).collect();
    draw_rows(renderer, state, screen, out, menu.area, labels, Vec::new(), menu.selected, &menu.picture);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_is_an_entry_only_when_installed() {
        let without = entries(false);
        use Entry::*;
        assert_eq!(without, [Files, Terminal, Run, Overview, Wallpaper, Displays, Shortcuts, Lock]);
        let with = entries(true);
        assert_eq!(with.len(), without.len() + 1);
        assert_eq!(with[with.len() - 2..], [Entry::Settings, Entry::Lock]);
        assert!(with.iter().all(|e| !e.label().is_empty()));
    }

    #[test]
    fn only_the_shortcuts_are_actions() {
        assert!(Entry::Settings.action().is_none());
        assert!(matches!(Entry::Lock.action(), Some(Action::Lock)));
        assert!(matches!(Entry::Displays.action(), Some(Action::Displays)));
        assert!(matches!(Entry::Overview.action(), Some(Action::Overview)));
        assert!(matches!(Entry::Wallpaper.action(), Some(Action::Wallpaper)));
        assert!(matches!(Entry::Shortcuts.action(), Some(Action::Shortcuts)));
    }

    #[test]
    fn a_finger_that_moves_ten_points_is_not_holding_still() {
        let at = Point::from((100.0, 100.0));
        assert!(!moved_away(at, Point::from((109.9, 100.0))));
        assert!(moved_away(at, Point::from((110.0, 100.0))));
        assert!(moved_away(at, Point::from((100.0, 89.0))), "up counts too");
        assert!(!moved_away(at, at));
    }

    #[test]
    fn the_menu_keys_go_round() {
        assert_eq!(step(None, true, 5), 0);
        assert_eq!(step(Some(4), true, 5), 0);
        assert_eq!(step(Some(0), false, 5), 4);
    }
}
