//! A program's own icon for its window (`xdg-toplevel-icon-v1`). The icon is read when the program commits, and checked:
//! a pixel icon must be square and no bigger than `LARGEST` pixels on a side, and only shared-memory buffers are read.
//! An icon that does not pass is dropped, and the program is told nothing (the protocol has no reply for it). The overview
//! shows the icon beside each window's title (`icon_of`); the icon's name is not read (it would need a lookup in the
//! icon themes, and a name from a program is not trusted with a file path).

use smithay::{
    desktop::Window,
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel::XdgToplevel,
        wayland_server::{DisplayHandle, protocol::{wl_buffer::WlBuffer, wl_surface::WlSurface}},
    },
    wayland::{
        compositor::with_states,
        shm::with_buffer_contents,
        xdg_toplevel_icon::{ToplevelIconCachedState, XdgToplevelIconHandler, XdgToplevelIconManager},
    },
};

use crate::state::State;

/// The sizes offered to programs, in pixels on a side.
pub const SIZES: [i32; 6] = [16, 24, 32, 48, 64, 128];
/// The biggest icon taken, in pixels on a side: more than any of `SIZES`, to allow for a scale.
pub const LARGEST: i32 = 512;

/// Whether an icon of this many pixels is taken: square, and not bigger than `LARGEST`.
pub fn usable(width: i32, height: i32) -> bool {
    width == height && (1..=LARGEST).contains(&width)
}

/// Whether the icon's buffers are all shared memory of a usable size. An icon with no pixels (a name only) is usable.
pub fn usable_pixels(sizes: &[(i32, i32)]) -> bool {
    sizes.iter().all(|&(w, h)| usable(w, h))
}

/// The program's icon for a window: its largest buffer, when it has one that was taken. A window with none (or a
/// window that is not a toplevel) has no icon.
pub fn icon_of(window: &Window) -> Option<WlBuffer> {
    let surface = window.toplevel()?.wl_surface().clone();
    let buffers = with_states(&surface, |states| states.cached_state.get::<ToplevelIconCachedState>().current().buffers().to_vec());
    let widths: Vec<i32> = buffers.iter().map(|(buffer, _)| with_buffer_contents(buffer, |_, _, d| d.width).unwrap_or(0)).collect();
    largest(&widths).map(|i| buffers[i].0.clone())
}

/// The index of the widest of `widths` (the first one of equal width), or none when there is none.
pub fn largest(widths: &[i32]) -> Option<usize> {
    widths.iter().enumerate().filter(|(_, w)| **w > 0).max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(&a.0))).map(|(i, _)| i)
}

/// The manager's global: created once, kept for the life of the compositor.
pub fn manager(dh: &DisplayHandle) -> XdgToplevelIconManager {
    let mut manager = XdgToplevelIconManager::new::<State>(dh);
    manager.replace_icon_sizes(SIZES);
    manager
}

impl XdgToplevelIconHandler for State {
    fn set_icon(&mut self, _toplevel: XdgToplevel, wl_surface: WlSurface) {
        let buffers = with_states(&wl_surface, |states| states.cached_state.get::<ToplevelIconCachedState>().pending().buffers().to_vec());
        // a buffer that is not shared memory is not read; such an icon has no pixels to check, so it is dropped
        let sizes: Vec<(i32, i32)> = buffers.iter().filter_map(|(buffer, _)| with_buffer_contents(buffer, |_, _, d| (d.width, d.height)).ok()).collect();
        if sizes.len() != buffers.len() || !usable_pixels(&sizes) {
            eprintln!("zohara-session: a program's icon has a size that is not taken, and is dropped");
            with_states(&wl_surface, |states| {
                *states.cached_state.get::<ToplevelIconCachedState>().pending() = Default::default();
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_square_icons_of_a_sane_size_are_taken() {
        assert!(usable(16, 16) && usable(128, 128) && usable(512, 512));
        assert!(!usable(16, 24), "not square");
        assert!(!usable(0, 0) && !usable(-16, -16), "no pixels");
        assert!(!usable(1024, 1024), "too big");
    }

    #[test]
    fn every_buffer_of_an_icon_must_pass() {
        assert!(usable_pixels(&[(32, 32), (64, 64)]));
        assert!(usable_pixels(&[]), "a name only");
        assert!(!usable_pixels(&[(32, 32), (32, 16)]));
    }

    #[test]
    fn the_widest_icon_is_the_one_taken() {
        assert_eq!(largest(&[16, 64, 32]), Some(1));
        assert_eq!(largest(&[32, 32]), Some(0), "the first of equal ones");
        assert_eq!(largest(&[]), None);
        assert_eq!(largest(&[0, -1]), None, "no buffer with a size");
    }

    #[test]
    fn the_offered_sizes_are_the_ones_listed() {
        assert_eq!(SIZES.len(), 6);
        assert!(SIZES.windows(2).all(|w| w[0] < w[1]));
        assert!(SIZES.iter().all(|&s| usable(s, s)));
    }
}
