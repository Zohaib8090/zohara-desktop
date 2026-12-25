//! Window moves by shortcut and by Super+drag: show the desktop, send a window to the next screen, and take hold of a
//! window anywhere with Super held.

use crate::{
    grabs::{MoveSurfaceGrab, ResizeSurfaceGrab, resize_grab::Resize},
    state::State,
    windows::{self, Mode, Target},
};
use smithay::{
    desktop::Window,
    input::pointer::{Focus, GrabStartData},
    reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge,
    utils::{Logical, Point, Rectangle, SERIAL_COUNTER},
};

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;

/// The same place on another screen: as far along it, and wholly on it where the window is small enough.
pub fn carried(window: Rectangle<i32, Logical>, from: Rectangle<i32, Logical>, to: Rectangle<i32, Logical>) -> Point<i32, Logical> {
    let along = |at: i32, size: i32, from_at: i32, from_size: i32, to_at: i32, to_size: i32| {
        let there = to_at + (i64::from(at - from_at) * i64::from(to_size) / i64::from(from_size.max(1))) as i32;
        there.clamp(to_at, to_at + (to_size - size).max(0))
    };
    (
        along(window.loc.x, window.size.w, from.loc.x, from.size.w, to.loc.x, to.size.w),
        along(window.loc.y, window.size.h, from.loc.y, from.size.h, to.loc.y, to.size.h),
    )
        .into()
}

/// The corner nearest a point of a window: the one a resize pulls.
fn nearest_corner(window: Rectangle<i32, Logical>, at: Point<f64, Logical>) -> ResizeEdge {
    let left = at.x < f64::from(window.loc.x) + f64::from(window.size.w) / 2.0;
    let top = at.y < f64::from(window.loc.y) + f64::from(window.size.h) / 2.0;
    match (left, top) {
        (true, true) => ResizeEdge::TopLeft,
        (false, true) => ResizeEdge::TopRight,
        (true, false) => ResizeEdge::BottomLeft,
        (false, false) => ResizeEdge::BottomRight,
    }
}

impl State {
    /// Minimises every window; with nothing left to see, brings back what that took away, in the same order.
    pub fn show_desktop(&mut self) {
        let visible: Vec<Window> = self.space.elements().cloned().collect();
        if visible.is_empty() {
            for window in std::mem::take(&mut self.shown_desktop) {
                if self.minimized.contains(&window) && windows::desktop_of(&window) == self.desktop {
                    self.focus_window(&window);
                }
            }
            return;
        }
        for window in visible.iter().rev() {
            self.minimize(window);
        }
        self.shown_desktop = visible;
    }

    /// Sends the focused window to the screen beside its own, going round at the ends.
    pub fn move_to_screen(&mut self, window: &Window, left: bool) {
        let mut outputs: Vec<_> = self.space.outputs().filter_map(|o| Some((self.space.output_geometry(o)?, o.clone()))).collect();
        outputs.sort_by_key(|(g, _)| (g.loc.x, g.loc.y));
        let Some(own) = self.output_for(window) else { return };
        let Some(i) = outputs.iter().position(|(_, o)| *o == own) else { return };
        if outputs.len() < 2 {
            return;
        }
        let j = (i + if left { outputs.len() - 1 } else { 1 }) % outputs.len();
        let (from, to) = (self.usable(&outputs[i].1), self.usable(&outputs[j].1));
        let Some(at) = self.space.element_location(window) else { return };
        self.dismiss_popups();
        // the size to go back to moves along with the window
        windows::move_restore(window, |r| Rectangle::new(carried(r, from, to), r.size));
        if windows::mode(window) == Mode::Normal {
            let at = carried(Rectangle::new(at, window.geometry().size), from, to);
            self.space.relocate_element(window, at);
            self.keep_reachable(window);
            // a stretched window takes the length of the new screen
            self.fit_to_screen(window);
        } else {
            self.space.relocate_element(window, to.loc);
            self.fit_to_screen(window);
        }
    }

    /// Ctrl or Alt held: a pointer resize keeps the middle of the window (`Resize::centred`).
    pub fn resize_from_middle(&self) -> bool {
        self.seat.get_keyboard().is_some_and(|k| {
            let m = k.modifier_state();
            m.ctrl || m.alt
        })
    }

    /// Super held: the left button moves the window under the pointer from anywhere on it, the right button resizes it
    /// from the nearest corner. `true`: the press was taken for that and reaches no program.
    pub fn super_drag(&mut self, button: u32) -> bool {
        let logo = self.seat.get_keyboard().is_some_and(|k| k.modifier_state().logo);
        if !logo || self.lock.locked || (button != BTN_LEFT && button != BTN_RIGHT) {
            return false;
        }
        let at = self.pointer_location;
        let window = match self.hit(at).map(|h| h.target) {
            Some(Target::Window(window) | Target::Frame(window, _)) => window,
            _ => return false,
        };
        let Some(pointer) = self.seat.get_pointer() else { return false };
        if windows::mode(&window) == Mode::Fullscreen {
            return false;
        }
        let start_data = GrabStartData { focus: None, button, location: at };
        let serial = SERIAL_COUNTER.next_serial();
        if button == BTN_LEFT {
            let Some(initial_window_location) = self.pull_out_of_maximized(&window, at) else { return false };
            pointer.set_grab(self, MoveSurfaceGrab { start_data, window, initial_window_location }, serial, Focus::Clear);
        } else {
            // a maximised or snapped window has its screen's size
            if windows::mode(&window) != Mode::Normal {
                return true;
            }
            let Some(location) = self.space.element_location(&window) else { return false };
            let rect = Rectangle::new(location, window.geometry().size);
            let resize = Resize::begin(window, nearest_corner(rect, at), rect).centred(self.resize_from_middle());
            pointer.set_grab(self, ResizeSurfaceGrab { start_data, resize }, serial, Focus::Clear);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn a_window_keeps_its_place_on_the_next_screen() {
        let (a, b) = (rect(0, 0, 1000, 800), rect(1000, 0, 2000, 1600));
        assert_eq!(carried(rect(100, 200, 300, 200), a, b), (1200, 400).into());
        assert_eq!(carried(rect(1200, 400, 300, 200), b, a), (100, 200).into());
    }

    #[test]
    fn it_is_kept_on_a_smaller_screen() {
        let (a, b) = (rect(0, 0, 2000, 1600), rect(2000, 0, 800, 600));
        assert_eq!(carried(rect(1700, 1500, 300, 100), a, b), (2500, 500).into());
        // wider than the screen: at its left edge
        assert_eq!(carried(rect(500, 500, 900, 700), a, b), (2000, 0).into());
    }

    #[test]
    fn the_nearest_corner_is_pulled() {
        let w = rect(100, 100, 200, 100);
        assert_eq!(nearest_corner(w, (110.0, 110.0).into()), ResizeEdge::TopLeft);
        assert_eq!(nearest_corner(w, (290.0, 190.0).into()), ResizeEdge::BottomRight);
        assert_eq!(nearest_corner(w, (290.0, 110.0).into()), ResizeEdge::TopRight);
    }
}
