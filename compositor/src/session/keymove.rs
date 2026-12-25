//! Moving or resizing a window with the arrow keys, started from its menu (or a shortcut of the user's own). The arrows
//! move by a step, a small one with Ctrl; Enter, a click or a touch keeps the result and Escape puts the window back.

use smithay::{
    desktop::Window,
    input::keyboard::Keysym,
    reexports::wayland_protocols::xdg::shell::server::xdg_toplevel,
    utils::{IsAlive, Logical, Point, Size},
    wayland::{compositor::with_states, shell::xdg::SurfaceCachedState},
};

use crate::{
    state::State,
    windows::{self, Mode},
};

const STEP: i32 = 16;
const SMALL_STEP: i32 = 1;
/// No window is made smaller than this from the keyboard.
const SMALLEST: (i32, i32) = (120, 80);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Move,
    Resize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    By(i32, i32),
    Keep,
    PutBack,
}

impl Key {
    pub fn of(sym: Keysym, ctrl: bool) -> Option<Self> {
        let step = if ctrl { SMALL_STEP } else { STEP };
        Some(match sym {
            Keysym::Left => Self::By(-step, 0),
            Keysym::Right => Self::By(step, 0),
            Keysym::Up => Self::By(0, -step),
            Keysym::Down => Self::By(0, step),
            Keysym::Return | Keysym::KP_Enter => Self::Keep,
            Keysym::Escape => Self::PutBack,
            _ => return None,
        })
    }
}

/// `size` changed by a step, within what the program allows; a limit of 0 means none.
fn resized(size: (i32, i32), by: (i32, i32), least: (i32, i32), most: (i32, i32)) -> (i32, i32) {
    let one = |value: i32, by: i32, least: i32, most: i32, floor: i32| {
        let wanted = (value + by).max(least.max(floor.min(value)));
        if most > 0 { wanted.min(most) } else { wanted }
    };
    (one(size.0, by.0, least.0, most.0, SMALLEST.0), one(size.1, by.1, least.1, most.1, SMALLEST.1))
}

pub struct KeyMove {
    window: Window,
    kind: Kind,
    /// Where it was and how big, to put it back.
    from: (Point<i32, Logical>, Size<i32, Logical>),
    /// The size asked for so far; the program may still be drawing an older one.
    size: Size<i32, Logical>,
}

impl State {
    /// A maximised, snapped or full-screen window is made normal first.
    pub fn start_key_move(&mut self, window: &Window, kind: Kind) {
        if self.lock.locked || !window.alive() || self.space.element_location(window).is_none() {
            return;
        }
        self.end_key_move(true);
        self.focus_window(window);
        if windows::mode(window) == Mode::Fullscreen {
            self.unfullscreen(window);
        }
        // moved or resized by hand: a stretch ends
        windows::forget_stretch(window);
        let restore = windows::restore_of(window);
        match windows::mode(window) {
            Mode::Maximized => self.unmaximize(window),
            Mode::Snapped(_) | Mode::Columns(_) => self.unsnap(window),
            Mode::Normal | Mode::Fullscreen => {}
        }
        let Some(at) = self.space.element_location(window) else { return };
        // a window just made normal has not drawn its old size yet
        let size = restore.map(|r| r.size).filter(|s| s.w > 0 && s.h > 0).unwrap_or_else(|| window.geometry().size);
        self.key_move = Some(KeyMove { window: window.clone(), kind, from: (at, size), size });
    }

    pub fn key_move_key(&mut self, key: Key) {
        let Some(moving) = self.key_move.as_mut() else { return };
        let window = moving.window.clone();
        match (key, moving.kind) {
            (Key::By(x, y), Kind::Move) => {
                let Some(at) = self.space.element_location(&window) else { return };
                self.space.relocate_element(&window, (at.x + x, at.y + y));
                self.keep_reachable(&window);
                crate::frame::size_label::show_moving(self, &window);
            }
            (Key::By(x, y), Kind::Resize) => {
                let Some(toplevel) = window.toplevel() else { return };
                let (least, most) = with_states(toplevel.wl_surface(), |states| {
                    let mut cached = states.cached_state.get::<SurfaceCachedState>();
                    let now = cached.current();
                    ((now.min_size.w, now.min_size.h), (now.max_size.w, now.max_size.h))
                });
                let now = (moving.size.w, moving.size.h);
                let (mut w, mut h) = resized(now, (x, y), least, most);
                // a rule's `keep_aspect`, or Shift held with the arrow
                if self.shift_held || windows::keeps_aspect(&window) {
                    (w, h) = crate::grabs::resize_grab::keep_ratio(now, (w, h), least, most);
                }
                moving.size = (w, h).into();
                let size = moving.size;
                toplevel.with_pending_state(|s| {
                    s.size = Some(size);
                    s.states.set(xdg_toplevel::State::Resizing);
                });
                toplevel.send_pending_configure();
                crate::frame::size_label::show(self, &window, size);
            }
            (Key::Keep, _) => self.end_key_move(true),
            (Key::PutBack, _) => self.end_key_move(false),
        }
    }

    pub fn end_key_move(&mut self, keep: bool) {
        self.size_label = None;
        let Some(moving) = self.key_move.take() else { return };
        let window = moving.window;
        if !window.alive() || windows::mode(&window) != Mode::Normal {
            return;
        }
        if !keep && self.space.element_location(&window).is_some() {
            self.space.relocate_element(&window, moving.from.0);
        }
        if moving.kind == Kind::Resize {
            let Some(toplevel) = window.toplevel() else { return };
            let size = if keep { moving.size } else { moving.from.1 };
            toplevel.with_pending_state(|s| {
                s.size = Some(size);
                s.states.unset(xdg_toplevel::State::Resizing);
            });
            toplevel.send_pending_configure();
        }
    }

    /// Called every round: it ends, keeping what was done, once its window is no longer the one in use.
    pub fn check_key_move(&mut self) {
        let Some(moving) = &self.key_move else { return };
        if self.lock.locked || !moving.window.alive() || self.focused_window().as_ref() != Some(&moving.window) {
            self.end_key_move(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrows_step_and_ctrl_steps_small() {
        assert_eq!(Key::of(Keysym::Left, false), Some(Key::By(-STEP, 0)));
        assert_eq!(Key::of(Keysym::Down, true), Some(Key::By(0, SMALL_STEP)));
        assert_eq!(Key::of(Keysym::Escape, false), Some(Key::PutBack));
        assert_eq!(Key::of(Keysym::a, false), None);
    }

    #[test]
    fn a_size_stays_within_what_is_allowed() {
        assert_eq!(resized((400, 300), (16, -16), (0, 0), (0, 0)), (416, 284));
        assert_eq!(resized((128, 84), (-16, -16), (0, 0), (0, 0)), SMALLEST);
        assert_eq!(resized((400, 300), (-16, 16), (392, 0), (0, 310)), (392, 310));
        // one already smaller than that stays as it is, not grown by a step the other way
        assert_eq!(resized((100, 60), (-16, -16), (0, 0), (0, 0)), (100, 60));
    }
}
