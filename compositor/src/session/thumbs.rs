//! Window pictures for the taskbar's thumbnails. Only the shell may ask for them (`ext-foreign-toplevel-image-capture`,
//! offered by `capture.rs` to the shell's own connection, see `shell_proc.rs`), and a window's picture is its own surfaces
//! drawn alone (`drm.rs`), only when one is asked for. This file holds the rules: the peek. Nothing here draws.

use smithay::reexports::wayland_server::{Resource, protocol::wl_surface::WlSurface};

use crate::state::State;

/// How much the other windows are seen through while a window is peeked at.
pub const PEEK_ALPHA: f32 = 0.25;

/// Longest identifier the shell may name in `peek` (the compositor's own are much shorter).
const MOST_IDENTIFIER: usize = 64;

/// How much of its colour a window keeps: the peeked window all of it, the others `PEEK_ALPHA` while one is peeked.
pub fn peek_factor(peeking: bool, is_peeked: bool) -> f32 {
    if peeking && !is_peeked { PEEK_ALPHA } else { 1.0 }
}

/// `peek off`, or `peek <identifier>` (letters, digits, `-` and `_`, at most 64): the request's identifier, when it is one.
pub fn parse_peek(rest: &str) -> Option<Option<String>> {
    let mut words = rest.split_whitespace();
    let word = words.next()?;
    if words.next().is_some() {
        return None;
    }
    if word == "off" {
        return Some(None);
    }
    let valid = !word.is_empty() && word.len() <= MOST_IDENTIFIER && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    valid.then(|| Some(word.to_owned()))
}

impl State {
    /// The factor a window's colour is multiplied by while a window is peeked at (see `peek_factor`).
    pub fn peek_factor_of(&self, surface: Option<&WlSurface>) -> f32 {
        // one closed, minimised or left on another desktop is not peeked at any more
        let Some(peeked) = self.peek.as_ref().filter(|p| p.is_alive() && self.window_with(p).is_some()) else { return 1.0 };
        peek_factor(true, surface.is_some_and(|s| s == peeked))
    }

    /// Peeks at the window with this identifier, or stops. Nothing is peeked at behind the lock, and a window that is
    /// not there (or is minimised) is not peeked at: the others then stay as they are.
    pub fn set_peek(&mut self, ident: Option<String>) {
        self.peek = match ident {
            Some(ident) if !self.lock.locked => self.foreign.surface_of(&ident).filter(|s| self.window_with(s).is_some_and(|w| !self.minimized.contains(&w))),
            _ => None,
        };
    }

    /// The window whose surface is this one, if it is on a desktop of its own.
    fn window_with(&self, surface: &WlSurface) -> Option<smithay::desktop::Window> {
        self.space.elements().find(|w| w.toplevel().is_some_and(|t| t.wl_surface() == surface)).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peek_dims_the_others_only_while_one_is_peeked() {
        assert_eq!(peek_factor(true, true), 1.0);
        assert_eq!(peek_factor(true, false), PEEK_ALPHA);
        assert_eq!(peek_factor(false, false), 1.0);
    }

    #[test]
    fn the_peek_requests_are_read() {
        assert_eq!(parse_peek("off"), Some(None));
        assert_eq!(parse_peek("abc-12_x"), Some(Some("abc-12_x".to_owned())));
        assert_eq!(parse_peek("off now"), None);
        assert_eq!(parse_peek(""), None);
        assert_eq!(parse_peek("a/b"), None, "no path or shell text");
        assert_eq!(parse_peek(&"x".repeat(65)), None);
    }
}
