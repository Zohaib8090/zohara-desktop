//! The eye of the password field: while it is held (a mouse button or a finger on it), or while Alt+F8 has it on, the
//! characters typed are shown instead of the dots. It goes out after 10 seconds, on submit, a wrong password, Escape,
//! and when the field empties. Only the state is kept here: the password itself is never copied (see `draw`).

use std::time::{Duration, SystemTime};

/// The most time the characters are shown in one go, held or not.
pub const MOST_SHOWN: Duration = Duration::from_secs(10);

/// What is holding the characters open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    Pointer,
    Finger(i32),
}

#[derive(Debug, Default)]
pub struct Reveal {
    pointer: bool,
    fingers: Vec<i32>,
    /// Alt+F8 turned it on: it stays on until Alt+F8 again, or one of the ends above.
    toggled: bool,
    /// When the characters were first shown in this go; None while nothing holds them.
    since: Option<SystemTime>,
}

impl Reveal {
    /// Whether something holds the characters open now.
    pub fn held(&self) -> bool {
        self.pointer || !self.fingers.is_empty() || self.toggled
    }

    /// The eye went down (or Alt+F8 turned the view on). True when the screen must be drawn again.
    pub fn begin(&mut self, hold: Hold, now: SystemTime) -> bool {
        let before = self.held();
        match hold {
            Hold::Pointer => self.pointer = true,
            Hold::Finger(id) => {
                if !self.fingers.contains(&id) {
                    self.fingers.push(id);
                }
            }
        }
        self.start_if_new(before, now);
        !before
    }

    /// The eye was let go. True when the screen must be drawn again.
    pub fn end(&mut self, hold: Hold) -> bool {
        let before = self.held();
        match hold {
            Hold::Pointer => self.pointer = false,
            Hold::Finger(id) => self.fingers.retain(|f| *f != id),
        }
        self.stop_if_idle(before)
    }

    /// Alt+F8: on, or off again.
    pub fn toggle(&mut self, now: SystemTime) -> bool {
        let before = self.held();
        self.toggled = !self.toggled;
        self.start_if_new(before, now);
        self.held() != before
    }

    /// Every end at once: submit, a wrong password, Escape, an empty field. True when something was shown.
    pub fn hide(&mut self) -> bool {
        let before = self.held();
        *self = Self::default();
        before
    }

    /// Called every second: after `MOST_SHOWN` the characters go out, held or not. True when they went. The time is
    /// the wall clock's, which goes on while the machine sleeps; a clock set back hides them too.
    pub fn expire(&mut self, now: SystemTime) -> bool {
        match self.since {
            Some(since) if self.held() && now.duration_since(since).map_or(true, |d| d >= MOST_SHOWN) => self.hide(),
            _ => false,
        }
    }

    fn start_if_new(&mut self, was_held: bool, now: SystemTime) {
        if !was_held && self.held() {
            self.since = Some(now);
        }
    }

    fn stop_if_idle(&mut self, was_held: bool) -> bool {
        if !self.held() {
            self.since = None;
        }
        was_held && !self.held()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_shows_and_let_go_hides() {
        let t = SystemTime::now();
        let mut r = Reveal::default();
        assert!(!r.held());
        assert!(r.begin(Hold::Pointer, t), "the screen must be drawn again");
        assert!(r.held());
        assert!(r.end(Hold::Pointer));
        assert!(!r.held());
        assert!(!r.end(Hold::Pointer), "a second release changes nothing");
    }

    #[test]
    fn fingers_hold_each_on_its_own() {
        let t = SystemTime::now();
        let mut r = Reveal::default();
        r.begin(Hold::Finger(4), t);
        r.begin(Hold::Finger(9), t);
        assert!(!r.end(Hold::Finger(4)), "the other finger still holds it");
        assert!(r.held());
        assert!(r.end(Hold::Finger(9)));
        assert!(!r.end(Hold::Finger(77)), "a finger that was never there is harmless");
    }

    #[test]
    fn alt_f8_toggles_and_the_eye_and_the_key_combine() {
        let t = SystemTime::now();
        let mut r = Reveal::default();
        assert!(r.toggle(t));
        assert!(!r.begin(Hold::Pointer, t), "already shown by the key");
        assert!(!r.end(Hold::Pointer), "let go of the eye, the key still holds it");
        assert!(r.held());
        assert!(r.toggle(t), "Alt+F8 again hides");
        assert!(!r.held());
    }

    #[test]
    fn ten_seconds_then_the_characters_go_even_when_held() {
        let t = SystemTime::now();
        let mut r = Reveal::default();
        r.begin(Hold::Pointer, t);
        assert!(!r.expire(t + Duration::from_secs(9)));
        assert!(r.held());
        assert!(r.expire(t + MOST_SHOWN));
        assert!(!r.held(), "a press that goes on does not bring them back by itself");
        assert!(!r.end(Hold::Pointer), "and its release is then nothing");
    }

    #[test]
    fn a_clock_set_back_hides_them() {
        let t = SystemTime::now();
        let mut r = Reveal::default();
        r.begin(Hold::Pointer, t);
        assert!(r.expire(t - Duration::from_secs(60)));
        assert!(!r.held());
    }

    #[test]
    fn a_new_go_has_its_own_ten_seconds() {
        let t = SystemTime::now();
        let mut r = Reveal::default();
        r.begin(Hold::Finger(1), t);
        r.end(Hold::Finger(1));
        r.begin(Hold::Finger(1), t + Duration::from_secs(8));
        assert!(!r.expire(t + Duration::from_secs(12)), "started again at 8 s: still 4 s to go");
        assert!(r.expire(t + Duration::from_secs(18)));
    }

    #[test]
    fn submit_wrong_password_escape_and_empty_field_all_hide() {
        let t = SystemTime::now();
        let mut r = Reveal::default();
        r.begin(Hold::Pointer, t);
        r.toggle(t);
        assert!(r.hide(), "something was shown");
        assert!(!r.held());
        assert!(!r.hide(), "nothing left to hide");
    }
}
