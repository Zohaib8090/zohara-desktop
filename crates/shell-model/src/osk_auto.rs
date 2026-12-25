//! When the on-screen keyboard comes by itself (step 2). Pure logic: no GTK, no files. The compositor writes the facts
//! (`zohara-text-input-<display>` in the runtime directory, read by `shell-services`); this decides.
//!
//! The keyboard comes when a text field takes the focus and the last input was a finger, and goes when the field loses
//! the focus or a real key is pressed. `[keyboard] on_screen` picks it: `auto` (the default) only when a touch screen is
//! there, `always`, or `never` (only Super+Ctrl+O and quick settings show it). Once a person has closed it, it does not
//! come again for the same field; another field, or none, starts again.

/// `[keyboard] on_screen`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Auto,
    Always,
    Never,
}

impl Mode {
    /// The settings' word. None for anything else.
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "auto" => Some(Self::Auto),
            "always" => Some(Self::Always),
            "never" => Some(Self::Never),
            _ => None,
        }
    }
}

/// What the last input was: a finger on a touch screen, a key on a keyboard, or a pointer (mouse, touchpad).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Last {
    Finger,
    Key,
    Pointer,
}

/// The text field in focus: its id (the compositor's, a letter then digits) and whether it takes a secret (a password
/// or a PIN). Nothing about the keys is shown or logged for a secret field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub id: String,
    pub secret: bool,
}

/// The facts the compositor reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    pub mode: Mode,
    /// A touch screen is present.
    pub touch: bool,
    pub last: Last,
    pub field: Option<Field>,
}

impl Default for Facts {
    fn default() -> Self {
        Self { mode: Mode::Auto, touch: false, last: Last::Pointer, field: None }
    }
}

/// The longest field id read; a longer one is no id.
pub const MOST_ID: usize = 32;

/// The compositor's file, one fact a line: `on-screen auto`, `touch yes`, `last finger`, `field s12 normal`,
/// `field s12 secret` (a password or a PIN), or `field none`. Missing or unknown lines keep the default.
pub fn parse_facts(text: &str) -> Facts {
    let mut facts = Facts::default();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        match (words.next(), words.next(), words.next()) {
            (Some("on-screen"), Some(word), None) => facts.mode = Mode::parse(word).unwrap_or(facts.mode),
            (Some("touch"), Some("yes"), None) => facts.touch = true,
            (Some("touch"), Some("no"), None) => facts.touch = false,
            (Some("last"), Some("finger"), None) => facts.last = Last::Finger,
            (Some("last"), Some("key"), None) => facts.last = Last::Key,
            (Some("last"), Some("pointer"), None) => facts.last = Last::Pointer,
            (Some("field"), Some("none"), None) => facts.field = None,
            (Some("field"), Some(id), Some(purpose)) => {
                let plain = !id.is_empty() && id.len() <= MOST_ID && id.chars().all(|c| c.is_ascii_alphanumeric());
                facts.field = match (plain, purpose) {
                    (true, "normal") => Some(Field { id: id.to_owned(), secret: false }),
                    (true, "secret") => Some(Field { id: id.to_owned(), secret: true }),
                    _ => None,
                };
            }
            _ => {}
        }
    }
    facts
}

/// What to do with the keyboard now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Show,
    Hide,
    Keep,
}

/// The keyboard as it is now: whether it is up, and whether it came up by itself (`by_itself`), so that a finger's
/// keyboard does not hide when the person types on a real one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    pub shown: bool,
    pub by_itself: bool,
}

/// What to do. `closed_for` is the id of the field the person closed the keyboard for, if any.
pub fn decide(now: Now, facts: &Facts, closed_for: Option<&str>, locked: bool) -> Step {
    if locked {
        return Step::Keep;
    }
    let Some(field) = &facts.field else {
        return if now.by_itself { Step::Hide } else { Step::Keep };
    };
    if facts.mode == Mode::Never {
        return if now.by_itself { Step::Hide } else { Step::Keep };
    }
    if now.shown {
        return if now.by_itself && facts.last == Last::Key { Step::Hide } else { Step::Keep };
    }
    if closed_for == Some(field.id.as_str()) {
        return Step::Keep;
    }
    let wanted = facts.last == Last::Finger && (facts.mode == Mode::Always || facts.touch);
    if wanted { Step::Show } else { Step::Keep }
}

/// Forgets the closed field when the focus is on another field or on none: the keyboard may come again then.
pub fn track_closed(closed: &mut Option<String>, field: Option<&Field>) {
    if closed.as_deref() != field.map(|f| f.id.as_str()) {
        *closed = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(id: &str) -> Option<Field> {
        Some(Field { id: id.to_owned(), secret: false })
    }

    fn facts(mode: Mode, touch: bool, last: Last, field: Option<Field>) -> Facts {
        Facts { mode, touch, last, field }
    }

    const OFF: Now = Now { shown: false, by_itself: false };
    const ON: Now = Now { shown: true, by_itself: true };
    const MANUAL: Now = Now { shown: true, by_itself: false };

    #[test]
    fn the_settings_words_are_read() {
        assert_eq!(Mode::parse("auto"), Some(Mode::Auto));
        assert_eq!(Mode::parse("always"), Some(Mode::Always));
        assert_eq!(Mode::parse("never"), Some(Mode::Never));
        assert_eq!(Mode::parse("sometimes"), None);
        assert_eq!(Mode::parse("Auto"), None);
    }

    #[test]
    fn the_compositor_file_is_read_line_by_line() {
        let text = "on-screen always\ntouch yes\nlast finger\nfield s12 secret\n";
        let f = parse_facts(text);
        assert_eq!(f.mode, Mode::Always);
        assert!(f.touch);
        assert_eq!(f.last, Last::Finger);
        assert_eq!(f.field, Some(Field { id: "s12".to_owned(), secret: true }));
        let g = parse_facts("field s3 normal\nlast key\n");
        assert_eq!(g.field, Some(Field { id: "s3".to_owned(), secret: false }));
        assert_eq!(g.last, Last::Key);
        assert_eq!(parse_facts("field none\n").field, None);
    }

    #[test]
    fn a_missing_or_bad_file_keeps_the_defaults() {
        assert_eq!(parse_facts(""), Facts::default());
        assert_eq!(parse_facts("on-screen sometimes\ntouch maybe\nlast poke\n"), Facts::default());
        assert_eq!(parse_facts("field ../etc normal\n").field, None);
        assert_eq!(parse_facts("field s1 maybe\n").field, None);
        let long = "a".repeat(MOST_ID + 1);
        assert_eq!(parse_facts(&format!("field {long} normal\n")).field, None);
    }

    #[test]
    fn a_finger_in_a_field_brings_it_on_a_touch_screen_under_auto() {
        let f = facts(Mode::Auto, true, Last::Finger, field("s1"));
        assert_eq!(decide(OFF, &f, None, false), Step::Show);
    }

    #[test]
    fn under_auto_without_a_touch_screen_it_stays_away() {
        let f = facts(Mode::Auto, false, Last::Finger, field("s1"));
        assert_eq!(decide(OFF, &f, None, false), Step::Keep);
    }

    #[test]
    fn always_shows_for_a_finger_even_without_a_touch_screen() {
        let f = facts(Mode::Always, false, Last::Finger, field("s1"));
        assert_eq!(decide(OFF, &f, None, false), Step::Show);
    }

    #[test]
    fn never_does_not_bring_it_and_takes_away_its_own() {
        let f = facts(Mode::Never, true, Last::Finger, field("s1"));
        assert_eq!(decide(OFF, &f, None, false), Step::Keep);
        assert_eq!(decide(ON, &f, None, false), Step::Hide);
        assert_eq!(decide(MANUAL, &f, None, false), Step::Keep, "one the person showed stays");
    }

    #[test]
    fn a_pointer_or_a_key_does_not_bring_it() {
        let by_mouse = facts(Mode::Always, true, Last::Pointer, field("s1"));
        let by_key = facts(Mode::Always, true, Last::Key, field("s1"));
        assert_eq!(decide(OFF, &by_mouse, None, false), Step::Keep);
        assert_eq!(decide(OFF, &by_key, None, false), Step::Keep);
    }

    #[test]
    fn no_field_or_a_locked_screen_keeps_it_as_it_is_except_an_own_one_goes() {
        let none = facts(Mode::Auto, true, Last::Finger, None);
        assert_eq!(decide(OFF, &none, None, false), Step::Keep);
        assert_eq!(decide(ON, &none, None, false), Step::Hide);
        assert_eq!(decide(MANUAL, &none, None, false), Step::Keep);
        let f = facts(Mode::Always, true, Last::Finger, field("s1"));
        assert_eq!(decide(OFF, &f, None, true), Step::Keep);
        assert_eq!(decide(ON, &f, None, true), Step::Keep, "the lock hides it itself");
    }

    #[test]
    fn a_real_key_takes_away_the_one_that_came_by_itself() {
        let f = facts(Mode::Auto, true, Last::Key, field("s1"));
        assert_eq!(decide(ON, &f, None, false), Step::Hide);
        assert_eq!(decide(MANUAL, &f, None, false), Step::Keep, "a key does not close one the person showed");
    }

    #[test]
    fn once_closed_it_does_not_come_again_for_the_same_field() {
        let f = facts(Mode::Always, true, Last::Finger, field("s1"));
        assert_eq!(decide(OFF, &f, Some("s1"), false), Step::Keep);
        let other = facts(Mode::Always, true, Last::Finger, field("s2"));
        assert_eq!(decide(OFF, &other, Some("s1"), false), Step::Show, "another field starts again");
    }

    #[test]
    fn the_closed_field_is_forgotten_when_the_focus_moves() {
        let mut closed = Some("s1".to_owned());
        track_closed(&mut closed, field("s1").as_ref());
        assert_eq!(closed.as_deref(), Some("s1"));
        track_closed(&mut closed, field("s2").as_ref());
        assert_eq!(closed, None);
        closed = Some("s1".to_owned());
        track_closed(&mut closed, None);
        assert_eq!(closed, None);
    }
}
