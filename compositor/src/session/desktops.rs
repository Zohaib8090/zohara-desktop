//! Virtual desktops: each window is on one of them, and only those of the one shown are on the screens. A minimised window
//! keeps its desktop; a taskbar lists the windows of all of them, and choosing one goes to its desktop.

use smithay::desktop::Window;

use crate::{state::State, windows};

pub const DESKTOPS: usize = 4;

/// The desktop next to one, going round at the ends.
pub fn beside(desktop: usize, left: bool) -> usize {
    (desktop + if left { DESKTOPS - 1 } else { 1 }) % DESKTOPS
}

impl State {
    pub fn switch_desktop(&mut self, to: usize) {
        if to >= DESKTOPS || to == self.desktop {
            return;
        }
        // a menu goes with its window; something being dragged stays in the hand, so nothing changes under it
        self.dismiss_popups();
        self.close_window_menu();
        let held = self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) || self.seat.get_touch().is_some_and(|t| t.is_grabbed());
        if held {
            return;
        }
        let out: Vec<Window> = self.space.elements().cloned().collect();
        for window in out {
            if let Some(at) = self.space.element_location(&window) {
                windows::remember_place(&window, at);
                window.set_activated(false);
                self.space.unmap_elem(&window);
                self.parked.push(window);
            }
        }
        self.desktop = to;
        let (back, others): (Vec<Window>, Vec<Window>) = std::mem::take(&mut self.parked).into_iter().partition(|w| windows::desktop_of(w) == to);
        self.parked = others;
        for window in back {
            self.map_back(&window);
        }
        self.focus_top();
        self.send_window_states();
        self.spawn(&format!("exec zohara-shell --media desktop-{}", to + 1));
    }

    /// Moves a window to another desktop, and with `follow` goes there with it.
    pub fn send_to_desktop(&mut self, window: &Window, to: usize, follow: bool) {
        if to >= DESKTOPS || to == self.desktop {
            return;
        }
        self.dismiss_popups();
        let Some(at) = self.space.element_location(window) else { return };
        windows::remember_place(window, at);
        windows::set_desktop(window, to);
        window.set_activated(false);
        self.space.unmap_elem(window);
        self.parked.push(window.clone());
        if follow {
            self.switch_desktop(to);
            self.focus_window(window);
        } else {
            self.focus_top();
            self.send_window_states();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktops_go_round() {
        assert_eq!(beside(0, false), 1);
        assert_eq!(beside(0, true), DESKTOPS - 1);
        assert_eq!(beside(DESKTOPS - 1, false), 0);
    }
}
