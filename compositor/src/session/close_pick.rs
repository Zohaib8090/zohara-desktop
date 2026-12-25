//! Force close (`Super+Shift+Escape`, or `[shortcuts] force-close`): the pointer becomes a cross, and the next window clicked
//! is ended the way Force quit ends one: asked to stop first, and killed if it does not go (`unresponsive`). A window that
//! cannot be ended that way is asked to close instead. Escape or a right click gives the pick up. A click on the bar, a menu
//! or the wallpaper does nothing. No click reaches a program while the pick is on. Never while the screen is locked.

use smithay::{
    input::pointer::{CursorIcon, CursorImageStatus},
    utils::{Logical, Point},
};

use crate::{
    state::State,
    windows::{self, Target},
};

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
/// Buttons whose release is kept from the programs, while the presses of them were kept (a few at most).
const MOST_HELD: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Give the pick up.
    Cancel,
    /// End the window under the cross.
    Close,
    /// Nothing.
    Ignore,
}

/// What a press of `button` does in the pick: the right button gives it up, the left one ends the window under the cross
/// when there is one, and any other press (or a left press on something that is not a window) does nothing.
pub fn outcome(button: u32, on_window: bool) -> Outcome {
    match (button, on_window) {
        (BTN_RIGHT, _) => Outcome::Cancel,
        (BTN_LEFT, true) => Outcome::Close,
        _ => Outcome::Ignore,
    }
}

impl State {
    /// Starts the pick: the pointer becomes a cross. Not while the screen is locked or a program holds the pointer.
    pub fn start_close_pick(&mut self) {
        if self.lock.locked || self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) {
            return;
        }
        self.close_pick = true;
        self.cursor_status = CursorImageStatus::Named(CursorIcon::Crosshair);
        eprintln!("force close: a window to end is picked");
    }

    /// Gives the pick up, and the normal pointer comes back.
    pub fn end_close_pick(&mut self) {
        if std::mem::replace(&mut self.close_pick, false) {
            self.cursor_status = CursorImageStatus::default_named();
        }
    }

    /// A button while the pick is on: taken, so that no program hears it. `true` when the button is taken. The release of a
    /// button taken on its press is taken too, whatever happened between.
    pub fn close_pick_button(&mut self, code: u32, pressed: bool) -> bool {
        if !pressed {
            return match self.close_held.iter().position(|c| *c == code) {
                Some(i) => {
                    self.close_held.remove(i);
                    true
                }
                None => false,
            };
        }
        if !self.close_pick {
            return false;
        }
        if self.lock.locked {
            self.end_close_pick();
            return false;
        }
        if self.close_held.len() < MOST_HELD {
            self.close_held.push(code);
        }
        let window = self.window_to_end(self.pointer_location);
        match outcome(code, window.is_some()) {
            Outcome::Cancel => self.end_close_pick(),
            Outcome::Close => {
                self.end_close_pick();
                if let Some(window) = window {
                    self.end_by_pick(&window);
                }
            }
            Outcome::Ignore => {}
        }
        true
    }

    fn window_to_end(&self, at: Point<f64, Logical>) -> Option<smithay::desktop::Window> {
        match self.hit(at).map(|h| h.target) {
            Some(Target::Window(window) | Target::Frame(window, _)) => Some(window),
            _ => None,
        }
    }

    /// A finger put down while the pick is on does what a left click does there, and no program hears of it.
    pub fn close_pick_touch(&mut self, at: Point<f64, Logical>) -> bool {
        if !self.close_pick || self.lock.locked {
            return false;
        }
        if let Some(window) = self.window_to_end(at) {
            self.end_close_pick();
            self.end_by_pick(&window);
        }
        true
    }

    /// The window picked is ended as Force quit ends one; a window of a program that cannot be ended that way is asked to
    /// close, as its close button does.
    fn end_by_pick(&mut self, window: &smithay::desktop::Window) {
        if self.force_quit_target(window).is_some() {
            eprintln!("force close: the program of the picked window is asked to stop");
            self.force_quit(window);
        } else {
            windows::close(window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_right_button_gives_up_and_the_left_one_ends_only_a_window() {
        assert_eq!(outcome(BTN_RIGHT, true), Outcome::Cancel);
        assert_eq!(outcome(BTN_RIGHT, false), Outcome::Cancel);
        assert_eq!(outcome(BTN_LEFT, true), Outcome::Close);
        assert_eq!(outcome(BTN_LEFT, false), Outcome::Ignore, "a bar, a menu or the wallpaper is not a window");
        assert_eq!(outcome(0x112, true), Outcome::Ignore, "a middle click does nothing");
    }
}
