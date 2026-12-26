//! Shortcuts written "Release:..." or "Hold:...": what such a key does when it is let go or held. Only the bookkeeping;
//! input.rs runs the timer and the action, and asks then whether it may still be done.

use std::time::Duration;

use smithay::backend::input::Keycode;

use crate::config::Action;

/// How long a key is down before it counts as held: as a finger on a title bar.
pub const HELD: Duration = Duration::from_millis(600);

struct Pending {
    code: Keycode,
    hold: Option<Action>,
    /// What letting the key go does: the release bind, else the plain one of the same keys.
    release: Option<Action>,
    /// The hold bind has been done: letting go does nothing more.
    fired: bool,
}

/// At most one key at a time: the last one pressed.
#[derive(Default)]
pub struct TimedKeys {
    pending: Option<Pending>,
    press: u64,
}

impl TimedKeys {
    /// A key with a hold or release bind went down. The number given back names this press to `held`.
    pub fn pressed(&mut self, code: Keycode, hold: Option<Action>, release: Option<Action>, plain: Option<Action>) -> u64 {
        self.press = self.press.wrapping_add(1);
        self.pending = Some(Pending { code, hold, release: release.or(plain), fired: false });
        self.press
    }

    /// Another key that is not a modifier went down, or the keys were taken away: nothing more comes of the one held.
    pub fn cancel(&mut self) {
        self.pending = None;
    }

    /// The time of `press` is up: the hold bind, once.
    pub fn held(&mut self, press: u64) -> Option<Action> {
        let current = self.press == press;
        let pending = self.pending.as_mut().filter(|p| current && !p.fired)?;
        let action = pending.hold?;
        pending.fired = true;
        Some(action)
    }

    /// A key was let go: what that does.
    pub fn released(&mut self, code: Keycode) -> Option<Action> {
        if self.pending.as_ref()?.code != code {
            return None;
        }
        self.pending.take().filter(|p| !p.fired)?.release
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: u32) -> Keycode {
        Keycode::new(n)
    }

    #[test]
    fn let_go_alone_does_the_release_bind() {
        let mut keys = TimedKeys::default();
        let press = keys.pressed(key(10), None, Some(Action::Files), None);
        assert_eq!(keys.held(press), None);
        assert_eq!(keys.released(key(11)), None, "another key");
        assert_eq!(keys.released(key(10)), Some(Action::Files));
        assert_eq!(keys.released(key(10)), None, "once");
    }

    #[test]
    fn another_key_cancels() {
        let mut keys = TimedKeys::default();
        let press = keys.pressed(key(10), Some(Action::Run), Some(Action::Files), None);
        keys.cancel();
        assert_eq!(keys.held(press), None);
        assert_eq!(keys.released(key(10)), None);
    }

    #[test]
    fn a_hold_fires_once_and_not_again_when_let_go() {
        let mut keys = TimedKeys::default();
        let press = keys.pressed(key(10), Some(Action::Run), Some(Action::Files), None);
        assert_eq!(keys.held(press), Some(Action::Run));
        assert_eq!(keys.held(press), None);
        assert_eq!(keys.released(key(10)), None);
    }

    #[test]
    fn let_go_early_does_the_plain_bind_and_an_old_timer_does_nothing() {
        let mut keys = TimedKeys::default();
        let first = keys.pressed(key(10), Some(Action::Run), None, Some(Action::PowerMenu));
        assert_eq!(keys.released(key(10)), Some(Action::PowerMenu));
        let second = keys.pressed(key(10), Some(Action::Run), None, None);
        assert_eq!(keys.held(first), None, "the first press's timer");
        assert_eq!(keys.held(second), Some(Action::Run));
        keys.pressed(key(10), Some(Action::Run), None, None);
        assert_eq!(keys.released(key(10)), None, "a hold bind alone, let go early");
    }
}
