//! The menu of the empty desktop: the right button, or a held finger, where there is no window, no bar and no program
//! that draws the desktop itself. It is the window menu's panel (`menu.rs`) with these entries and no window.

use std::path::Path;

use smithay::{
    backend::input::{InputTime, TouchSlot},
    input::pointer::CursorImageStatus,
    reexports::calloop::timer::{TimeoutAction, Timer},
    utils::{Logical, Point},
};

use super::{DRAG_FINGER, LONG_PRESS, WindowMenu};
use crate::{config::Action, state::State};

/// The entries, top to bottom: a name, what the menu says, and what it does (the last has no action of its own).
const ENTRIES: [(&str, &str, Option<Action>); 8] = [
    ("terminal", "Open terminal", Some(Action::Terminal)),
    ("files", "Files", Some(Action::Files)),
    ("drives", "USB drives", Some(Action::Drives)),
    ("overview", "Overview", Some(Action::Overview)),
    ("wallpaper", "Change wallpaper", Some(Action::Wallpaper)),
    ("displays", "Displays", Some(Action::Displays)),
    ("shortcuts", "Keyboard shortcuts", Some(Action::Shortcuts)),
    (SETTINGS, "Settings", None),
];

const SETTINGS: &str = "settings";
const SETTINGS_PROGRAM: &str = "zohara-settings";

/// The entries' names; Settings only where that program is installed.
fn entries(settings: bool) -> Vec<&'static str> {
    ENTRIES.iter().map(|(name, ..)| *name).filter(|name| settings || *name != SETTINGS).collect()
}

/// What the menu says for an entry.
pub(super) fn label(name: &str) -> &'static str {
    ENTRIES.iter().find(|(n, ..)| *n == name).map_or("", |(_, label, _)| label)
}

/// Whether a program is in one of the folders of `path` (the PATH variable).
fn installed(program: &str, path: Option<&std::ffi::OsStr>, is_file: impl Fn(&Path) -> bool) -> bool {
    path.is_some_and(|p| std::env::split_paths(p).any(|dir| dir.is_absolute() && is_file(&dir.join(program))))
}

/// Whether a finger is still where it was put down.
fn stayed(from: Point<f64, Logical>, at: Point<f64, Logical>) -> bool {
    (at.x - from.x).abs().max((at.y - from.y).abs()) < DRAG_FINGER
}

impl State {
    /// Whether there is nothing at a point but the wallpaper. A program's own background surface counts as something: it
    /// may have a menu of its own.
    pub fn ground_at(&self, pos: Point<f64, Logical>) -> bool {
        let Some(output) = self.space.outputs().find(|o| self.space.output_geometry(o).is_some_and(|g| g.to_f64().contains(pos))) else { return false };
        !self.lock.locked && self.fullscreen_on(output).is_none() && self.hit(pos).is_none()
    }

    pub fn open_ground_menu(&mut self, at: Point<f64, Logical>) {
        if self.lock.locked {
            return;
        }
        let Some(screen) = self.space.outputs().filter_map(|o| self.space.output_geometry(o)).find(|g| g.to_f64().contains(at)) else { return };
        self.dismiss_popups();
        let entries = entries(installed(SETTINGS_PROGRAM, std::env::var_os("PATH").as_deref(), Path::is_file));
        let at = (at.x.floor() as i32, at.y.floor() as i32);
        self.window_menu = Some(WindowMenu::on_ground(entries, at, &self.frames.metrics.menu, screen));
        self.cursor_status = CursorImageStatus::default_named();
        eprintln!("ground menu: opened");
        // the program under the pointer loses it
        self.pointer_to(self.pointer_location, InputTime::now());
    }

    /// A finger was put down on empty ground: held there it opens the menu.
    pub fn wait_for_ground_menu(&mut self, slot: TouchSlot, from: Point<f64, Logical>) {
        self.frames.presses = self.frames.presses.wrapping_add(1);
        let this = self.frames.presses;
        let added = self.handle.insert_source(Timer::from_duration(LONG_PRESS), move |_, _, state| {
            let alone = matches!(state.fingers.as_slice(), [(s, at)] if *s == slot && stayed(from, *at));
            if state.frames.presses == this && alone && state.window_menu.is_none() && state.ground_at(from) {
                state.open_ground_menu(from);
            }
            TimeoutAction::Drop
        });
        if let Err(e) = added {
            eprintln!("zohara-session: holding the desktop will not open its menu: {e}");
        }
    }

    pub(super) fn choose_on_ground(&mut self, name: &str) {
        eprintln!("ground menu: {name}");
        match ENTRIES.iter().find(|(n, ..)| *n == name).and_then(|(.., action)| *action) {
            Some(action) => self.act(action),
            None if name == SETTINGS => self.spawn(&format!("exec {SETTINGS_PROGRAM}")),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::*;

    #[test]
    fn every_entry_has_words_and_settings_only_where_it_is_installed() {
        let all = entries(true);
        assert_eq!(all.len(), ENTRIES.len());
        assert!(all.iter().all(|n| !label(n).is_empty()));
        assert_eq!(all.last(), Some(&SETTINGS));
        assert!(!entries(false).contains(&SETTINGS));
        assert_eq!(label("no such entry"), "");
    }

    #[test]
    fn a_program_is_looked_for_in_the_path_s_whole_folders() {
        let there = |p: &Path| p == Path::new("/usr/bin/zohara-settings") || p == Path::new("here/zohara-settings");
        assert!(installed("zohara-settings", Some(OsStr::new("/bin:/usr/bin")), there));
        assert!(!installed("zohara-settings", Some(OsStr::new("/bin:here")), there), "a relative folder is not used");
        assert!(!installed("zohara-settings", None, there));
    }

    #[test]
    fn a_finger_that_moved_is_not_held() {
        let from = Point::from((100.0, 100.0));
        assert!(stayed(from, (104.0, 95.0).into()));
        assert!(!stayed(from, (100.0, 100.0 + DRAG_FINGER).into()));
    }
}
