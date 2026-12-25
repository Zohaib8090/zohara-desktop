//! `[windows] focus = "follows-mouse"`: the window under the pointer takes the keyboard once the pointer has rested on it for
//! `focus_delay` milliseconds, and is raised after `raise_delay` when that is set. Only a real movement of the pointer starts
//! the wait: a window that moves or opens under a resting pointer takes nothing. Ground that is not a window keeps the
//! keyboard where it was. Nothing is taken while a menu, a grab, a panel, the overview or the lock has the pointer or keys.

use std::time::Duration;

use smithay::{
    desktop::Window,
    reexports::calloop::timer::{TimeoutAction, Timer},
    utils::{IsAlive, Logical, Point},
};

use crate::{config::Focus, protocols, state::State, windows};

/// The window the pointer is on, as last seen by a movement, and a count that changes each time it moves onto another
/// thing. A timer acts only while its count is still the one in use.
#[derive(Debug, Default)]
pub struct Hover {
    window: Option<Window>,
    id: u64,
}

/// What a timer does once the rest was long enough.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    Focus,
    Raise,
}

/// Whether the keyboard moves to `new` from `current`: only onto a window that is not the one with it already.
pub fn moves_keyboard<W: PartialEq>(new: Option<&W>, current: Option<&W>) -> bool {
    new.is_some() && new != current
}

/// Whether a pointer that moved from `was` onto `now` starts a new wait: a different window, or ground, or a window
/// from ground. The same window keeps the wait it has.
pub fn starts_wait<W: PartialEq>(was: Option<&W>, now: Option<&W>) -> bool {
    was != now
}

impl State {
    /// Called on each real movement of the pointer (mouse, touchpad or tablet), never for a window that changed under it.
    pub fn hover_motion(&mut self) {
        if self.config.windows.focus != Focus::FollowsMouse {
            return;
        }
        // nothing is remembered while something else holds the pointer, so the next movement after it starts the wait
        if !self.hover_open() {
            self.forget_hover();
            return;
        }
        let under = self.window_under_pointer();
        if !starts_wait(self.hover.window.as_ref(), under.as_ref()) {
            return;
        }
        self.hover.window = under.clone();
        self.hover.id += 1;
        if under.is_none() {
            return;
        }
        let id = self.hover.id;
        let focus = self.config.windows.focus_delay();
        self.wait_for_hover(id, focus, Wait::Focus);
        if let Some(raise) = self.config.windows.raise_delay() {
            self.wait_for_hover(id, raise, Wait::Raise);
        }
    }

    fn forget_hover(&mut self) {
        self.hover.window = None;
        self.hover.id += 1;
    }

    /// The window whose surface is under the pointer, if it is a window (not a bar, a menu or the wallpaper).
    fn window_under_pointer(&self) -> Option<Window> {
        self.window_at(self.pointer_location)
    }

    /// The same at any point (a finger, say).
    pub(crate) fn window_at(&self, at: Point<f64, Logical>) -> Option<Window> {
        let hit = self.hit(at)?;
        self.window_of(&protocols::root_of(&hit.surface))
    }

    /// Nothing that holds the keyboard or pointer is open: no menu, popup grab, pointer grab, panel, overview or lock, and no
    /// shell surface with the keyboard. A pointer held by a program counts too.
    fn hover_open(&self) -> bool {
        let grabbed = self.seat.get_pointer().is_some_and(|p| p.is_grabbed());
        !(self.lock.locked
            || self.overview.is_some()
            || self.choosing()
            || self.close_pick
            || self.switcher.is_some()
            || self.key_move.is_some()
            || self.layouts.is_some()
            || self.displays.is_some()
            || self.window_menu.is_some()
            || self.desktop_menu.open.is_some()
            || self.popup_grab.is_some()
            || grabbed
            || self.pointer_held()
            || self.shell_menu_has_keyboard())
    }

    fn wait_for_hover(&mut self, id: u64, after: Duration, what: Wait) {
        let added = self.handle.insert_source(Timer::from_duration(after), move |_, _, state| {
            state.hover_due(id, what);
            TimeoutAction::Drop
        });
        if let Err(e) = added {
            eprintln!("zohara-session: follows the mouse will not wait for the pointer to rest: {e}");
        }
    }

    /// The rest was long enough: the window still under the pointer takes the keyboard, or is raised.
    fn hover_due(&mut self, id: u64, what: Wait) {
        if id != self.hover.id {
            return;
        }
        if !self.hover_open() {
            self.forget_hover();
            return;
        }
        let Some(window) = self.hover.window.clone() else { return };
        if !window.alive() || self.window_under_pointer().as_ref() != Some(&window) {
            return;
        }
        match what {
            Wait::Focus => {
                // a modal dialog takes the keyboard for its parent, as with a click
                let front = self.modal_front_of(&window);
                if moves_keyboard(Some(&front), self.focused_window().as_ref()) {
                    self.hover_focus_window(&front);
                }
            }
            Wait::Raise => self.raise_hovered(&window),
        }
    }

    /// Gives the keyboard to a window the pointer rests on, without raising it (raising is `raise_delay`'s).
    fn hover_focus_window(&mut self, window: &Window) {
        // a window of another desktop, or one in the taskbar, is not taken from under the pointer
        if windows::desktop_of(window) != self.desktop || self.minimized.contains(window) {
            return;
        }
        windows::mark_used(window);
        // it looks and is told it is the active one, without coming forward
        for other in self.space.elements() {
            other.set_activated(other == window);
        }
        self.protocols.attention.retain(|w| w != window && w.alive());
        windows::ping(window);
        if let Some(t) = window.toplevel() {
            self.give_keyboard(Some(t.wl_surface().clone()));
        }
        self.send_window_states();
    }

    /// Raises a window the pointer rests on; a dialog of it stays above it.
    fn raise_hovered(&mut self, window: &Window) {
        // raising says nothing about which window is active: that goes with the keyboard
        self.space.raise_element(window, false);
        self.raise_dialogs_of(window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_window_other_than_the_one_with_the_keyboard_takes_it() {
        assert!(moves_keyboard(Some(&1), None));
        assert!(moves_keyboard(Some(&1), Some(&2)));
        assert!(!moves_keyboard(Some(&1), Some(&1)));
        assert!(!moves_keyboard(None::<&i32>, Some(&2)), "ground keeps the keyboard where it is");
    }

    #[test]
    fn the_same_window_keeps_its_wait_and_a_new_one_starts_it() {
        assert!(starts_wait(Some(&1), Some(&2)));
        assert!(starts_wait(Some(&1), None));
        assert!(starts_wait(None::<&i32>, Some(&1)));
        assert!(!starts_wait(Some(&1), Some(&1)), "moving within a window does not start over");
        assert!(!starts_wait(None::<&i32>, None));
    }
}
