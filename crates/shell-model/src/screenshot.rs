//! What the compositor tells the shell of a screenshot, and the rules of the card that shows it. The line comes over
//! the shell's socket, which any program of the person can write to: the shell takes it from the compositor's process
//! alone (`shell-parts/src/guard.rs`), and everything in it is still checked and cut short.

use std::path::{Path, PathBuf};

/// The layer-shell name of the card and of the count before a picture: the compositor leaves them out of pictures
/// (`compositor/src/session/shots.rs`: the same there).
pub const NAMESPACE: &str = "zohara-screenshot";

/// The first word of the line.
const WORD: &str = "screenshot";
const LONGEST_PATH: usize = 4096;
const LONGEST_TEXT: usize = 300;

/// How long the card stays, not counting the time the pointer rests on it.
pub const SHOWN_MS: u32 = 8000;

/// The largest file that is read for the card's picture, and the largest picture.
pub const MOST_FILE: u64 = 64 * 1024 * 1024;
const MOST_SIDE: i32 = 16384;
const MOST_PIXELS: i64 = 64_000_000;
/// The room the small picture has.
pub const SMALL: (i32, i32) = (288, 180);

/// The delays quick settings offers, in seconds; the compositor takes no other.
pub const DELAYS: [u8; 3] = [0, 3, 10];

/// Which file the picture was written to: its disk, number, size and time of change (`stat`'s `%d %i %s %Y`). A file
/// that has taken its name since is not it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Written {
    pub disk: u64,
    pub number: u64,
    pub size: u64,
    pub changed: i64,
}

impl Written {
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        let mut words = raw.split_whitespace();
        let written = Self {
            disk: words.next()?.parse().ok()?,
            number: words.next()?.parse().ok()?,
            size: words.next()?.parse().ok()?,
            changed: words.next()?.parse().ok()?,
        };
        words.next().is_none().then_some(written)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    /// A picture was saved. `card`: the settings want the card. `note`: something to say with it, or empty.
    Saved { card: bool, path: PathBuf, note: String, written: Written },
    /// No picture, and why.
    Failed(String),
}

fn text(raw: &str) -> String {
    raw.trim().chars().map(|c| if c.is_control() { ' ' } else { c }).take(LONGEST_TEXT).collect()
}

/// A screenshot's file as the script names it. Only such a file gets a card, with its Delete button.
fn picture_path(raw: &str) -> Option<PathBuf> {
    let path = Path::new(raw);
    let name = path.file_name()?.to_str()?;
    let ok = raw.len() <= LONGEST_PATH && path.is_absolute() && name.starts_with("Screenshot ") && name.ends_with(".png");
    ok.then(|| path.to_path_buf())
}

impl Report {
    /// From `saved CARD PATH NOTE WRITTEN` or `failed REASON`.
    pub fn from_words(words: &[&str]) -> Option<Self> {
        match words {
            ["saved", card, path, note, written] => {
                let card = match *card {
                    "1" => true,
                    "0" => false,
                    _ => return None,
                };
                Some(Self::Saved { card, path: picture_path(path)?, note: text(note), written: Written::parse(written)? })
            }
            ["failed", why] => Some(Self::Failed(text(why))),
            _ => None,
        }
    }

    /// From a line of the shell's socket: the words with a zero byte between them.
    pub fn from_line(line: &str) -> Option<Self> {
        let mut words = line.split('\0');
        if words.next()? != WORD {
            return None;
        }
        Self::from_words(&words.take(6).collect::<Vec<_>>())
    }
}

/// Whether a picture of this size, in a file of this many bytes, is read at all.
pub fn may_decode(bytes: u64, width: i32, height: i32) -> bool {
    let side = |n: i32| (1..=MOST_SIDE).contains(&n);
    bytes <= MOST_FILE && side(width) && side(height) && i64::from(width) * i64::from(height) <= MOST_PIXELS
}

/// Whether the card is put up: never over the lock; a saved picture only when the settings want the card and do not
/// disturb is off; a failure always, as the person asked for a picture and has none.
pub fn shows_card(report: &Report, locked: bool, quiet: bool) -> bool {
    !locked
        && match report {
            Report::Saved { card, .. } => *card && !quiet,
            Report::Failed(_) => true,
        }
}

/// The card's time after `passed` milliseconds: it does not run while the pointer rests on the card. `None`: it is over.
pub fn time_left(left: u32, passed: u32, resting: bool) -> Option<u32> {
    if resting {
        return Some(SHOWN_MS);
    }
    left.checked_sub(passed).filter(|l| *l > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WRITTEN: Written = Written { disk: 1, number: 2, size: 3, changed: 4 };

    #[test]
    fn a_report_is_read_from_the_socket() {
        let path = "/home/me/Pictures/Screenshots/Screenshot 2026-01-02 03-04-05.png";
        let sent = format!("screenshot\0saved\01\0{path}\0\01 2 3 4");
        let saved = Report::Saved { card: true, path: path.into(), note: String::new(), written: WRITTEN };
        assert_eq!(Report::from_line(&sent), Some(saved));
        assert_eq!(Report::from_line("screenshot\0failed\0no space\nleft"), Some(Report::Failed("no space left".into())));
        assert_eq!(Report::from_line("toggle start-menu"), None);
        assert_eq!(Report::from_line("screenshot"), None);
    }

    #[test]
    fn only_a_screenshot_file_gets_a_card() {
        for bad in ["Screenshot a.png", "/etc/passwd", "/home/me/photo.png", "/home/me/Screenshot a.jpg", "/"] {
            assert_eq!(Report::from_words(&["saved", "1", bad, "", "1 2 3 4"]), None, "{bad}");
        }
        assert_eq!(Report::from_words(&["saved", "2", "/a/Screenshot a.png", "", "1 2 3 4"]), None);
        let long = format!("/{}/Screenshot a.png", "x".repeat(LONGEST_PATH));
        assert_eq!(Report::from_words(&["saved", "1", &long, "", "1 2 3 4"]), None);
        for written in ["", "1 2 3", "1 2 3 4 5", "a 2 3 4"] {
            assert_eq!(Report::from_words(&["saved", "1", "/a/Screenshot a.png", "", written]), None, "{written:?}");
        }
    }

    #[test]
    fn long_texts_are_cut() {
        let Some(Report::Failed(why)) = Report::from_words(&["failed", &"y".repeat(5000)]) else { panic!() };
        assert_eq!(why.len(), LONGEST_TEXT);
    }

    #[test]
    fn a_huge_picture_is_not_read() {
        assert!(may_decode(1000, 7680, 4320));
        assert!(!may_decode(MOST_FILE + 1, 100, 100));
        assert!(!may_decode(1000, 16385, 1));
        assert!(!may_decode(1000, 16000, 16000));
        assert!(!may_decode(1000, 0, 10));
    }

    #[test]
    fn the_card_is_not_put_over_the_lock_and_minds_do_not_disturb() {
        let saved = |card| Report::Saved { card, path: "/a/Screenshot a.png".into(), note: String::new(), written: WRITTEN };
        let failed = Report::Failed("x".into());
        assert!(shows_card(&saved(true), false, false));
        assert!(!shows_card(&saved(false), false, false));
        assert!(!shows_card(&saved(true), false, true));
        assert!(shows_card(&failed, false, true));
        assert!(!shows_card(&saved(true), true, false) && !shows_card(&failed, true, false));
    }

    #[test]
    fn the_time_stands_while_the_pointer_rests() {
        assert_eq!(time_left(1000, 500, false), Some(500));
        assert_eq!(time_left(500, 500, false), None);
        assert_eq!(time_left(100, 500, false), None);
        assert_eq!(time_left(100, 500, true), Some(SHOWN_MS));
    }
}
