//! The on-screen keyboard takes room from the windows. A maximised window shrinks above it (its exclusive zone is in
//! `usable`). The window in use is moved up while the keyboard would hide it, and put back when the keyboard goes or
//! another window is used. Only our shell's keyboard counts: a program may give its own surface that name, so the surface
//! must also come from the shell the compositor started (`of_our_shell`).

use smithay::{
    desktop::{LayerSurface, Window, WindowSurfaceType, layer_map_for_output},
    output::Output,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point, Rectangle},
};

use crate::{
    state::State,
    windows::{Mode, has_picture, mode},
};

/// The layer-shell name of the on-screen keyboard (`shell-surface/src/osk.rs`).
pub const NAMESPACE: &str = "zohara-keyboard";

/// The window the keyboard moved up.
struct Lifted {
    window: Window,
    /// Where it was before; None once the person has moved it, so that it is left where they put it.
    from: Option<Point<i32, Logical>>,
    /// Where it was moved to, or where the person has it now.
    to: Point<i32, Logical>,
}

#[derive(Default)]
pub struct Room {
    lifted: Option<Lifted>,
}

/// How far up a window must move to clear the keyboard: the part of it under the keyboard's top edge, but not above
/// `free_top` (the top of the screen the bars leave). None when nothing is under the keyboard or it cannot move.
pub fn lift(window: Rectangle<i32, Logical>, keyboard: Rectangle<i32, Logical>, free_top: i32) -> Option<i32> {
    let beside = window.loc.x >= keyboard.loc.x + keyboard.size.w || keyboard.loc.x >= window.loc.x + window.size.w;
    let bottom = window.loc.y + window.size.h;
    if beside || bottom <= keyboard.loc.y {
        return None;
    }
    let by = (bottom - keyboard.loc.y).min(window.loc.y - free_top).max(0);
    (by > 0).then_some(by)
}

/// Whether the keyboard may move a window in this mode. A maximised, snapped, column or full-screen window is sized by the
/// compositor to the room that is left: moving it too would push it out of its place.
fn may_lift(mode: Mode) -> bool {
    mode == Mode::Normal
}

impl State {
    /// Whether a shell surface is our on-screen keyboard.
    fn is_keyboard(&self, layer: &LayerSurface) -> bool {
        layer.namespace() == NAMESPACE && self.of_our_shell(layer)
    }

    /// Whether a surface is on our on-screen keyboard: a finger on it is typing, not a finger outside a menu.
    pub(crate) fn on_keyboard(&self, surface: &WlSurface) -> bool {
        self.space.outputs().any(|output| {
            layer_map_for_output(output).layer_for_surface(surface, WindowSurfaceType::ALL).is_some_and(|l| self.is_keyboard(l))
        })
    }

    /// The keyboard on this screen, in desktop coordinates. None when it is not shown there.
    fn keyboard_on(&self, output: &Output) -> Option<Rectangle<i32, Logical>> {
        let map = layer_map_for_output(output);
        let layer = map.layers().find(|l| self.is_keyboard(l) && has_picture(l.wl_surface()))?;
        let mut at = map.layer_geometry(layer)?;
        at.loc += self.space.output_geometry(output)?.loc;
        Some(at)
    }

    /// Called each round. Puts back the window that was moved, when the keyboard has gone or another window is in use,
    /// and moves the window in use up when the keyboard would hide it.
    pub fn sync_keyboard_room(&mut self) {
        // nothing moves under a finger, a held button or a window being moved by the keys
        if self.buttons_down > 0 || !self.fingers.is_empty() || self.key_move.is_some() {
            return;
        }
        let below = self.focused_window().and_then(|window| {
            let output = self.space.outputs_for_element(&window).into_iter().next()?;
            let keyboard = self.keyboard_on(&output)?;
            Some((window, output, keyboard))
        });
        if let Some(lifted) = self.room.lifted.take() {
            let still = below.as_ref().is_some_and(|(w, _, _)| *w == lifted.window);
            // a window made maximised, snapped or full screen while it was up is placed by that: its old place is forgotten
            if may_lift(mode(&lifted.window)) {
                let now = self.place_of(&lifted.window);
                let from = lifted.from.filter(|_| now == lifted.to);
                if still {
                    self.room.lifted = Some(Lifted { from, to: now, ..lifted });
                } else if let Some(from) = from {
                    // without raising it: another window may be in front of it by now
                    self.set_place(&lifted.window, from);
                }
            }
        }
        if self.room.lifted.is_some() {
            return;
        }
        let Some((window, output, keyboard)) = below else { return };
        // its old size is still on screen for a moment after the compositor has given it a new place
        if !may_lift(mode(&window)) {
            return;
        }
        let Some(geo) = self.space.element_geometry(&window) else { return };
        let free_top = self.insets(&window, Mode::Normal).inside(self.usable(&output)).loc.y;
        if let Some(by) = lift(geo, keyboard, free_top) {
            let to = Point::from((geo.loc.x, geo.loc.y - by));
            self.set_place(&window, to);
            self.room.lifted = Some(Lifted { window, from: Some(geo.loc), to });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{lift, may_lift};
    use crate::windows::{Mode, Side};
    use smithay::utils::{Logical, Rectangle};

    fn window(y: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((100, y).into(), (400, h).into())
    }

    fn keyboard(x: i32, w: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((x, 800).into(), (w, 300).into())
    }

    #[test]
    fn only_a_window_the_compositor_does_not_size_is_moved() {
        assert!(may_lift(Mode::Normal));
        for sized in [Mode::Maximized, Mode::Fullscreen, Mode::Snapped(Side::Left), Mode::Snapped(Side::BottomRight)] {
            assert!(!may_lift(sized), "{sized:?}");
        }
    }

    #[test]
    fn a_window_under_the_keyboard_moves_up_by_the_part_under_it() {
        let wide = keyboard(0, 1280);
        assert_eq!(lift(window(500, 400), wide, 0), Some(100));
        assert_eq!(lift(window(500, 300), wide, 0), None, "its bottom edge meets the keyboard's top: nothing under it");
        assert_eq!(lift(window(100, 200), wide, 0), None, "above the keyboard");
    }

    #[test]
    fn a_window_does_not_go_above_the_free_top_of_the_screen() {
        let wide = keyboard(0, 1280);
        assert_eq!(lift(window(20, 880), wide, 0), Some(20));
        assert_eq!(lift(window(0, 900), wide, 0), None);
        assert_eq!(lift(window(40, 860), wide, 30), Some(10));
    }

    #[test]
    fn a_window_beside_a_floating_keyboard_stays() {
        assert_eq!(lift(window(500, 400), keyboard(700, 500), 0), None);
        assert_eq!(lift(window(500, 400), keyboard(500, 500), 0), None, "its right edge meets the keyboard's left");
        assert_eq!(lift(window(500, 400), keyboard(499, 500), 0), Some(100));
    }
}
