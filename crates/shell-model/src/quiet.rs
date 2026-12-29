//! Do not disturb by itself: the schedule, full-screen windows and the person's own choice over them. Pure: the clock,
//! the windows and the hand's file are passed in.

/// Minutes in a day: the times of the schedule are minutes from midnight.
const DAY: u16 = 24 * 60;

/// `HH:MM` as minutes from midnight. Anything else is not a time.
pub fn parse_time(text: &str) -> Option<u16> {
    let (hours, minutes) = text.trim().split_once(':')?;
    if hours.len() != 2 || minutes.len() != 2 {
        return None;
    }
    if !hours.bytes().chain(minutes.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (hours, minutes): (u16, u16) = (hours.parse().ok()?, minutes.parse().ok()?);
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

/// The schedule of `[notifications]`: `quiet_from` and `quiet_to`. Both must be set and different for it to be on; it
/// may run past midnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Schedule {
    pub from: Option<u16>,
    pub to: Option<u16>,
}

impl Schedule {
    /// Whether the given minute of the day is in the schedule's window.
    pub fn covers(&self, minute: u16) -> bool {
        match (self.from, self.to) {
            (Some(from), Some(to)) if from != to && from < DAY && to < DAY => {
                if from < to {
                    (from..to).contains(&minute)
                } else {
                    // over midnight: from the start until the end, and from the start to midnight
                    minute >= from || minute < to
                }
            }
            _ => false,
        }
    }
}

/// Do not disturb as it is. The hand's "on" is a file (it outlasts a restart) and is passed in: it stays until the
/// person switches it off, whatever the schedule and the windows do. This keeps the automatic state and a hand's "off"
/// over it, which ends with that automatic quiet time.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Dnd {
    automatic: bool,
    held_off: bool,
}

impl Dnd {
    pub const fn new() -> Self {
        Self { automatic: false, held_off: false }
    }

    /// The automatic state as it is now.
    pub fn update(&mut self, automatic: bool) {
        self.automatic = automatic;
        self.held_off &= automatic;
    }

    /// Something new that wants quiet began (the screen is shared): a hand's "off" from before does not hold it back.
    pub fn begin_again(&mut self) {
        self.held_off = false;
    }

    /// The person turned it on or off.
    pub fn choose(&mut self, on: bool) {
        self.held_off = !on && self.automatic;
    }

    /// Whether pop-ups and sounds are held back; `hand` is the person's "on".
    pub fn on(&self, hand: bool) -> bool {
        hand || (self.automatic && !self.held_off)
    }

    /// On without the person having asked: the taskbar says so.
    pub fn by_itself(&self, hand: bool) -> bool {
        !hand && self.automatic && !self.held_off
    }
}

/// Whether the automatic state is on: the schedule covers the minute, or a full-screen window is up and the setting
/// `quiet_fullscreen` is on.
pub fn automatic(schedule: Schedule, minute: u16, fullscreen: bool, quiet_fullscreen: bool) -> bool {
    schedule.covers(minute) || (fullscreen && quiet_fullscreen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_hours_and_minutes() {
        assert_eq!(parse_time("00:00"), Some(0));
        assert_eq!(parse_time(" 23:59 "), Some(1439));
        assert_eq!(parse_time("7:30"), None);
        assert_eq!(parse_time("24:00"), None);
        assert_eq!(parse_time("12:60"), None);
        assert_eq!(parse_time("12-30"), None);
        assert_eq!(parse_time("+1:30"), None);
        assert_eq!(parse_time(""), None);
    }

    #[test]
    fn a_schedule_covers_its_window_and_over_midnight() {
        let day = Schedule { from: Some(9 * 60), to: Some(17 * 60) };
        assert!(day.covers(9 * 60) && day.covers(16 * 60 + 59));
        assert!(!day.covers(17 * 60) && !day.covers(8 * 60));
        let night = Schedule { from: Some(22 * 60), to: Some(7 * 60) };
        assert!(night.covers(23 * 60) && night.covers(0) && night.covers(6 * 60 + 59));
        assert!(!night.covers(7 * 60) && !night.covers(12 * 60));
        let off = Schedule { from: Some(5), to: Some(5) };
        assert!(!off.covers(5));
        assert!(!Schedule { from: Some(1), to: None }.covers(1));
        assert!(!Schedule { from: Some(2000), to: Some(3) }.covers(2000));
    }

    #[test]
    fn a_hand_on_stays_whatever_comes_and_goes() {
        let mut d = Dnd::new();
        d.choose(true);
        for automatic in [true, true, false, true, false] {
            d.update(automatic);
            assert!(d.on(true), "the Quiet tile and the moon stay on");
            assert!(!d.by_itself(true), "and the moon does not say auto");
        }
    }

    #[test]
    fn a_hand_off_ends_with_the_quiet_time_it_was_made_in() {
        let mut d = Dnd::new();
        d.update(true);
        assert!(d.on(false) && d.by_itself(false));
        d.choose(false);
        assert!(!d.on(false) && !d.by_itself(false));
        d.update(true);
        assert!(!d.on(false), "no change: the choice stays");
        d.update(false);
        assert!(!d.on(false));
        d.update(true);
        assert!(d.on(false) && d.by_itself(false), "the next quiet time is quiet again");
        // on by hand during it, then the time ends: still on
        d.choose(true);
        d.update(false);
        assert!(d.on(true));
        // an off chosen outside a quiet time does not hold back the next one
        d.choose(false);
        d.update(true);
        assert!(d.on(false));
    }

    #[test]
    fn a_share_that_begins_is_quiet_again_after_a_hand_off() {
        let mut d = Dnd::new();
        d.update(true);
        d.choose(false);
        assert!(!d.on(false));
        d.begin_again();
        assert!(d.on(false));
        // and switched off during the share it stays off
        d.choose(false);
        d.update(true);
        assert!(!d.on(false));
    }

    #[test]
    fn the_automatic_state_follows_the_schedule_and_full_screen() {
        let s = Schedule { from: Some(60), to: Some(120) };
        assert!(automatic(s, 90, false, false));
        assert!(!automatic(s, 200, false, false));
        assert!(automatic(s, 200, true, true));
        assert!(!automatic(s, 200, true, false));
    }
}
