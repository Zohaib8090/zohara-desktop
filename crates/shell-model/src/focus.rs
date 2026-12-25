//! The focus timer's rules: the lengths, what the person may type, what the saved file holds, and what the clock shows.
//! Pure. The run itself (monotonic time, do not disturb, the file) is in shell-services.

/// The lengths the card offers, in minutes. The last one is "Own" (a typed length).
pub const CHOICES: [u32; 3] = [15, 25, 45];

/// The longest run a person may type, in minutes.
pub const MOST_MINUTES: u32 = 240;

/// The title and the text of the notice at the end of a run.
pub const DONE_TITLE: &str = "Focus time is over";
pub const DONE_BODY: &str = "Do not disturb is back as it was.";

/// A length typed by the person: whole minutes from 1 to `MOST_MINUTES`. Anything else is not a length.
pub fn parse_minutes(text: &str) -> Option<u32> {
    let text = text.trim();
    if text.is_empty() || text.len() > 3 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let minutes: u32 = text.parse().ok()?;
    (1..=MOST_MINUTES).contains(&minutes).then_some(minutes)
}

/// Seconds still to go: the length less what has passed, never below 0.
pub fn seconds_left(length: u64, elapsed: u64) -> u64 {
    length.saturating_sub(elapsed)
}

/// Seconds from the wall clock's `started` to `now` (both in Unix seconds). Zero when the clock went back: a clock
/// that moved back must not make a run longer than it is. Only used after a restart; a run in progress uses the
/// monotonic clock.
pub fn elapsed_since(started: i64, now: i64) -> u64 {
    u64::try_from(now.saturating_sub(started)).unwrap_or(0)
}

/// What the file of a run in progress holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Saved {
    /// The length of the run in seconds.
    pub length: u64,
    /// When it started, in Unix seconds (the wall clock, which does not depend on the time zone).
    pub started: i64,
    /// Whether do not disturb was on by the person's own hand before the run; if so, the run leaves it on.
    pub hand_before: bool,
}

/// The file's text: `length=`, `started=` and `hand=`, one per line.
pub fn encode(s: &Saved) -> String {
    format!("length={}\nstarted={}\nhand={}\n", s.length, s.started, u8::from(s.hand_before))
}

/// The saved run, or `None` for a file that is too long, incomplete or out of range (then there is no run).
pub fn decode(text: &str) -> Option<Saved> {
    if text.len() > 256 {
        return None;
    }
    let (mut length, mut started, mut hand) = (None, None, None);
    for line in text.lines() {
        let (key, value) = line.split_once('=')?;
        match key {
            "length" => length = value.parse::<u64>().ok(),
            "started" => started = value.parse::<i64>().ok(),
            "hand" => hand = match value {
                "0" => Some(false),
                "1" => Some(true),
                _ => None,
            },
            _ => return None,
        }
    }
    let length = length.filter(|l| (60..=u64::from(MOST_MINUTES) * 60).contains(l))?;
    let started = started.filter(|s| *s > 0)?;
    Some(Saved { length, started, hand_before: hand? })
}

/// What the clock shows beside its time: the minutes left, rounded up, so a minute still running shows as one.
pub fn minutes_text(seconds: u64) -> String {
    format!("{} min", seconds.div_ceil(60))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_length_is_whole_minutes_in_range() {
        assert_eq!(parse_minutes(" 20 "), Some(20));
        assert_eq!(parse_minutes("1"), Some(1));
        assert_eq!(parse_minutes("240"), Some(240));
        assert_eq!(parse_minutes("241"), None);
        assert_eq!(parse_minutes("0"), None);
        assert_eq!(parse_minutes("-5"), None);
        assert_eq!(parse_minutes("+5"), None);
        assert_eq!(parse_minutes("2.5"), None);
        assert_eq!(parse_minutes("1000"), None, "a long text is not a length");
        assert_eq!(parse_minutes(""), None);
        assert_eq!(parse_minutes("twenty"), None);
    }

    #[test]
    fn time_left_never_goes_below_zero() {
        assert_eq!(seconds_left(1500, 0), 1500);
        assert_eq!(seconds_left(1500, 1499), 1);
        assert_eq!(seconds_left(1500, 1500), 0);
        assert_eq!(seconds_left(1500, 99_999), 0);
    }

    #[test]
    fn a_clock_that_went_back_adds_no_time() {
        assert_eq!(elapsed_since(1000, 1600), 600);
        assert_eq!(elapsed_since(1600, 1000), 0);
        // the difference of the two ends saturates instead of wrapping
        assert_eq!(elapsed_since(i64::MIN, i64::MAX), i64::MAX as u64);
    }

    #[test]
    fn the_saved_run_round_trips_and_bad_files_are_no_run() {
        let s = Saved { length: 1500, started: 1_767_000_000, hand_before: true };
        assert_eq!(decode(&encode(&s)), Some(s));
        assert_eq!(decode(""), None);
        assert_eq!(decode("length=1500\nstarted=1767000000\n"), None, "no hand line");
        assert_eq!(decode("length=30\nstarted=5\nhand=0\n"), None, "shorter than a minute");
        assert_eq!(decode("length=99999999\nstarted=5\nhand=0\n"), None, "longer than the most");
        assert_eq!(decode("length=1500\nstarted=0\nhand=0\n"), None);
        assert_eq!(decode("length=1500\nstarted=5\nhand=2\n"), None);
        assert_eq!(decode("length=1500\nstarted=5\nhand=0\nextra=1\n"), None);
        assert_eq!(decode(&format!("length=1500\nstarted=5\nhand=0\n{}", "x".repeat(300))), None);
    }

    #[test]
    fn the_clock_rounds_the_minutes_up() {
        assert_eq!(minutes_text(0), "0 min");
        assert_eq!(minutes_text(1), "1 min");
        assert_eq!(minutes_text(60), "1 min");
        assert_eq!(minutes_text(61), "2 min");
        assert_eq!(minutes_text(1500), "25 min");
    }
}
