//! What the compositor tells the lock program: `zohara-lock-settings-<display>` in the runtime directory, written whole
//! whenever it changes and read by `zohara-lock` as it starts, whoever started it (the compositor, the shell's Lock entry
//! or a person). One line per setting: the word, a space, the value to the end of the line. What is not understood keeps
//! the usual value. No compositor code here: the lock program includes this file too.

/// Characters of the person's own line that are shown.
pub const MOST_MESSAGE: usize = 120;
/// Longest wallpaper path passed on.
const MOST_PATH: usize = 4096;

/// What the lock screen offers for a media player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Media {
    /// Previous, play or pause, next: nothing about what plays.
    #[default]
    Controls,
    /// The buttons, with title and artist.
    Full,
    Off,
}

impl Media {
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "controls" => Some(Self::Controls),
            "full" => Some(Self::Full),
            "off" => Some(Self::Off),
            _ => None,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Controls => "controls",
            Self::Full => "full",
            Self::Off => "off",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockSettings {
    /// The power button.
    pub power: bool,
    pub media: Media,
    /// The field may shake at a wrong password.
    pub animations: bool,
    /// `count`, `programs` or `off`.
    pub notifications: String,
    /// The person's own line. Empty: none.
    pub message: String,
    /// The desktop's wallpaper as the settings name it (a path or a `file:` address). Empty: none.
    pub wallpaper: String,
    /// The eye button beside the typed password: held, it shows the characters.
    pub reveal: bool,
}

impl Default for LockSettings {
    fn default() -> Self {
        Self { power: true, media: Media::Controls, animations: true, notifications: "count".into(), message: String::new(), wallpaper: String::new(), reveal: false }
    }
}

/// Marks that turn the direction of text round: a line could be made to read as something else.
fn turns_text(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// A text that came from somewhere else, as one line of at most `most` characters.
pub fn one_line(text: &str, most: usize) -> String {
    let cleaned: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).filter(|c| !turns_text(*c)).take(most.saturating_mul(2)).collect();
    cleaned.trim().chars().take(most).collect::<String>().trim_end().to_owned()
}

/// A path is passed on as it is or not at all.
fn usable_path(path: &str) -> &str {
    if path.len() > MOST_PATH || path.chars().any(char::is_control) { "" } else { path }
}

impl LockSettings {
    pub fn render(&self) -> String {
        let on = |b: bool| if b { "on" } else { "off" };
        format!(
            "power {}\nmedia {}\nanimations {}\nnotifications {}\nmessage {}\nwallpaper {}\nreveal {}\n",
            on(self.power),
            self.media.word(),
            on(self.animations),
            one_line(&self.notifications, 16),
            one_line(&self.message, MOST_MESSAGE),
            usable_path(&self.wallpaper),
            on(self.reveal),
        )
    }

    pub fn parse(text: &str) -> Self {
        let mut out = Self::default();
        for line in text.lines().take(16) {
            let Some((word, value)) = line.split_once(' ') else { continue };
            match word {
                "power" => out.power = value != "off",
                "media" => out.media = Media::parse(value).unwrap_or_default(),
                "animations" => out.animations = value != "off",
                "notifications" => out.notifications = one_line(value, 16),
                "message" => out.message = one_line(value, MOST_MESSAGE),
                "wallpaper" => out.wallpaper = usable_path(value).to_owned(),
                "reveal" => out.reveal = value == "on",
                _ => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read_back() {
        let set = LockSettings {
            power: false,
            media: Media::Full,
            animations: false,
            notifications: "programs".into(),
            message: "If found, ring 123".into(),
            wallpaper: "file:///home/a/My%20Picture.png".into(),
            reveal: true,
        };
        assert_eq!(LockSettings::parse(&set.render()), set);
        assert_eq!(LockSettings::parse(&LockSettings::default().render()), LockSettings::default());
        assert_eq!(LockSettings::parse(""), LockSettings::default());
        assert_eq!(LockSettings::parse("junk\nmedia loud\npower maybe\n"), LockSettings::default());
        // the eye: 'reveal off' round trips, and only 'on' turns it on
        let off = LockSettings { reveal: false, ..LockSettings::default() };
        assert!(off.render().contains("\nreveal off\n"));
        assert_eq!(LockSettings::parse(&off.render()), off);
        assert!(LockSettings::parse("reveal yes\n").reveal == false);
        assert!(LockSettings::parse("reveal on\n").reveal);
    }

    #[test]
    fn a_long_or_strange_message_is_one_short_line() {
        let set = LockSettings { message: format!("a\nwallpaper /etc/passwd\u{202e}{}", "x".repeat(500)), ..LockSettings::default() };
        let read = LockSettings::parse(&set.render());
        assert_eq!(read.message.chars().count(), MOST_MESSAGE);
        assert!(!read.message.chars().any(|c| c.is_control() || c == '\u{202e}'));
        assert_eq!(read.wallpaper, "", "a new line in the message starts no setting");
        assert_eq!(one_line("  \u{7} ", 10), "");
    }

    #[test]
    fn a_path_that_could_be_two_lines_is_not_passed_on() {
        let set = LockSettings { wallpaper: "/a\npower off".into(), ..LockSettings::default() };
        let read = LockSettings::parse(&set.render());
        assert!(read.power);
        assert_eq!(read.wallpaper, "");
        let long = LockSettings { wallpaper: "x".repeat(MOST_PATH + 1), ..LockSettings::default() };
        assert_eq!(LockSettings::parse(&long.render()).wallpaper, "");
    }
}
