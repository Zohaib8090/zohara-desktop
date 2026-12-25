//! Small things the keys do besides their shortcuts: Super pressed alone opens the start menu. input.rs asks the rule here.

/// Text made safe for `sh`: wrapped in single quotes, with each quote inside written out.
pub fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Super pressed and let go with nothing else in between.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Alone {
    held: bool,
    spoiled: bool,
}

impl Alone {
    /// Super went down. A second Super while one is held spoils the first.
    pub fn press(&mut self) {
        if self.held {
            self.spoiled = true;
        } else {
            self.held = true;
            self.spoiled = false;
        }
    }

    /// Something else happened while Super is held: another key, a click, a turn of the wheel.
    pub fn spoil(&mut self) {
        if self.held {
            self.spoiled = true;
        }
    }

    /// Super came up. True when it was pressed and let go alone.
    pub fn release(&mut self) -> bool {
        let alone = self.held && !self.spoiled;
        self.held = false;
        self.spoiled = false;
        alone
    }
}

/// The lock keys and the layout, as the keyboard had them when a key last went down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub caps: bool,
    pub num: bool,
    /// The name of the layout in use, such as "English (US)".
    pub layout: String,
    /// How many layouts the keymap has.
    pub layouts: usize,
}

/// Something to tell the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Caps(bool),
    NumLock(bool),
    Layout(String),
}

impl Notice {
    /// The command that shows it through the shell, quoted for `sh`.
    pub fn command(&self) -> String {
        let on = |state: bool| if state { "on" } else { "off" };
        match self {
            Notice::Caps(state) => format!("exec zohara-shell --notice caps {}", on(*state)),
            Notice::NumLock(state) => format!("exec zohara-shell --notice num {}", on(*state)),
            Notice::Layout(name) => format!("exec zohara-shell --notice layout {}", quote(name)),
        }
    }
}

/// The language's usual two letters for an xkb layout code, where the code's country says which language it is.
const MARKS: [(&str, &str); 36] = [
    ("us", "EN"), ("gb", "EN"), ("au", "EN"), ("pk", "UR"), ("de", "DE"), ("at", "DE"), ("fr", "FR"), ("ara", "AR"),
    ("es", "ES"), ("latam", "ES"), ("it", "IT"), ("pt", "PT"), ("br", "PT"), ("nl", "NL"), ("se", "SV"), ("no", "NO"),
    ("dk", "DA"), ("fi", "FI"), ("pl", "PL"), ("cz", "CS"), ("gr", "EL"), ("il", "HE"), ("ir", "FA"), ("ru", "RU"),
    ("ua", "UK"), ("tr", "TR"), ("cn", "ZH"), ("jp", "JA"), ("kr", "KO"), ("bd", "BN"), ("th", "TH"), ("vn", "VI"),
    ("hu", "HU"), ("ro", "RO"), ("ee", "ET"), ("rs", "SR"),
];

/// The two letters the bar shows for the layout in use: `codes` is the settings' list ("us,pk") and `index` the place of
/// the one in use among `count`. A code not in the table, or a list that is not the keymap's, gives the first two letters
/// of the layout's `name` in capitals. A name with no letters at all is "--".
pub fn mark(codes: &str, index: usize, count: usize, name: &str) -> String {
    let codes: Vec<&str> = codes.split(',').map(|c| c.split('(').next().unwrap_or_default().trim()).collect();
    let code = codes.get(index).filter(|_| codes.len() == count);
    if let Some((_, mark)) = code.and_then(|code| MARKS.iter().find(|(c, _)| c == code)) {
        return mark.to_string();
    }
    let letters: String = name.chars().filter(|c| c.is_ascii_alphabetic()).take(2).collect();
    if letters.is_empty() { "--".to_owned() } else { letters.to_ascii_uppercase() }
}

/// What to say, given what was seen before. Nothing is said before the first key has been seen. The layout is named
/// only when the keymap has more than one.
pub fn changes(before: Option<&Seen>, now: &Seen) -> Vec<Notice> {
    let Some(before) = before else { return Vec::new() };
    let mut said = Vec::new();
    if before.caps != now.caps {
        said.push(Notice::Caps(now.caps));
    }
    if before.num != now.num {
        said.push(Notice::NumLock(now.num));
    }
    if now.layouts > 1 && before.layout != now.layout {
        said.push(Notice::Layout(now.layout.clone()));
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(caps: bool, num: bool, layout: &str, layouts: usize) -> Seen {
        Seen { caps, num, layout: layout.to_owned(), layouts }
    }

    #[test]
    fn caps_and_num_lock_are_named_when_they_change() {
        let before = seen(false, false, "us", 1);
        assert_eq!(changes(Some(&before), &seen(true, false, "us", 1)), vec![Notice::Caps(true)]);
        assert_eq!(changes(Some(&before), &seen(false, true, "us", 1)), vec![Notice::NumLock(true)]);
        assert_eq!(
            changes(Some(&seen(true, true, "us", 1)), &seen(false, false, "us", 1)),
            vec![Notice::Caps(false), Notice::NumLock(false)]
        );
        assert!(changes(Some(&before), &before).is_empty());
    }

    #[test]
    fn nothing_is_said_before_the_first_key() {
        assert!(changes(None, &seen(true, true, "us", 2)).is_empty());
    }

    #[test]
    fn the_layout_is_named_only_with_more_than_one() {
        let before = seen(false, false, "English (US)", 2);
        assert_eq!(
            changes(Some(&before), &seen(false, false, "Urdu (Pakistan)", 2)),
            vec![Notice::Layout("Urdu (Pakistan)".to_owned())]
        );
        let one = seen(false, false, "English (US)", 1);
        assert!(changes(Some(&one), &seen(false, false, "Urdu (Pakistan)", 1)).is_empty());
    }

    #[test]
    fn the_mark_is_two_letters_of_the_name() {
        assert_eq!(mark("de,pk", 0, 2, "German"), "DE");
        assert_eq!(mark("de,pk", 1, 2, "Urdu (Pakistan)"), "UR");
        assert_eq!(mark("gb, ara", 0, 2, "English (UK)"), "EN");
        assert_eq!(mark("us,fr(azerty)", 1, 2, "French"), "FR");
        // a code not in the table, or a list that is not the keymap's: the name
        assert_eq!(mark("xx", 0, 1, "german"), "GE");
        assert_eq!(mark("us,pk", 0, 1, "Urdu (Pakistan)"), "UR");
        assert_eq!(mark("", 0, 1, "English (US)"), "EN");
        assert_eq!(mark("", 0, 1, "1234"), "--", "no letters: a dash pair");
        assert_eq!(mark("", 0, 1, ""), "--");
    }

    #[test]
    fn a_notice_command_names_the_state_and_is_safe_for_sh() {
        assert_eq!(Notice::Caps(true).command(), "exec zohara-shell --notice caps on");
        assert_eq!(Notice::NumLock(false).command(), "exec zohara-shell --notice num off");
        assert_eq!(
            Notice::Layout("it's (x)".to_owned()).command(),
            "exec zohara-shell --notice layout 'it'\\''s (x)'"
        );
    }

    #[test]
    fn super_alone_is_only_alone_when_nothing_else_happened() {
        let mut s = Alone::default();
        s.press();
        assert!(s.release());
        assert!(!s.release(), "a release without a press is not alone");

        s.press();
        s.spoil();
        assert!(!s.release(), "a key, click or scroll while held spoils it");

        s.spoil();
        assert!(!s.release(), "a spoil while nothing is held does nothing afterwards");

        s.press();
        s.press();
        assert!(!s.release(), "a second Super spoils the first");
    }

    #[test]
    fn a_new_press_starts_clean() {
        let mut s = Alone::default();
        s.press();
        s.spoil();
        assert!(!s.release());
        s.press();
        assert!(s.release());
    }
}
