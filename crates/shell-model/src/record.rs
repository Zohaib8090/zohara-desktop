//! Screen recording as the shell sees it: what is recorded now (for the sign on the taskbar) and what the compositor
//! tells when a recording is finished (for the card). The compositor's side is `session/record.rs`: the words match.
//! The line of a finished recording comes over the shell's socket, which any program of the person can write to: the
//! shell takes it from the compositor's process alone (`shell-parts/src/guard.rs`), and everything in it is still checked.

use std::path::{Path, PathBuf};

use crate::screenshot::Written;

/// The first word of the line.
const WORD: &str = "record";
const LONGEST_PATH: usize = 4096;
const LONGEST_TEXT: usize = 300;
/// How the small picture's file is named (`session/record.rs`).
const THUMB: &str = "zohara-recording-thumb-";
/// The longest recording the sign or the card counts: a month.
const MOST_SECONDS: u64 = 31 * 86_400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    /// A file was written. `card`: the settings want the card. `replay`: the last seconds, saved from instant replay.
    Saved { path: PathBuf, thumb: PathBuf, seconds: u64, written: Written, note: String, card: bool, replay: bool },
    /// No recording, or one that stopped by itself with nothing kept, and why.
    Failed(String),
}

fn text(raw: &str) -> String {
    raw.trim().chars().map(|c| if c.is_control() { ' ' } else { c }).take(LONGEST_TEXT).collect()
}

fn whole(raw: &str) -> Option<(&Path, &str)> {
    let path = Path::new(raw);
    let name = path.file_name()?.to_str()?;
    (raw.len() <= LONGEST_PATH && path.is_absolute()).then_some((path, name))
}

/// A recording's file as the compositor names it. Only such a file gets a card, with its Delete button.
fn video_path(raw: &str) -> Option<PathBuf> {
    let (path, name) = whole(raw)?;
    let ours = name.starts_with("Screen recording ") || name.starts_with("Replay ");
    (ours && name.ends_with(".mp4")).then(|| path.to_path_buf())
}

fn thumb_path(raw: &str) -> Option<PathBuf> {
    let (path, name) = whole(raw)?;
    (name.starts_with(THUMB) && name.ends_with(".png")).then(|| path.to_path_buf())
}

impl Report {
    /// From a line of the shell's socket, words with a zero byte between them: `record saved PATH THUMB SECONDS WRITTEN
    /// NOTE CARD recording|replay`, or `record failed REASON`. `None` for anything else.
    pub fn from_line(line: &str) -> Option<Self> {
        let mut words = line.split('\0');
        if words.next()? != WORD {
            return None;
        }
        match words.collect::<Vec<_>>().as_slice() {
            ["saved", path, thumb, seconds, written, note, card, what] => Some(Self::Saved {
                path: video_path(path)?,
                thumb: thumb_path(thumb)?,
                seconds: seconds.parse::<u64>().ok()?.min(MOST_SECONDS),
                written: Written::parse(written)?,
                note: text(note),
                card: match *card {
                    "1" => true,
                    "0" => false,
                    _ => return None,
                },
                replay: match *what {
                    "replay" => true,
                    "recording" => false,
                    _ => return None,
                },
            }),
            ["failed", why] => Some(Self::Failed(text(why))),
            _ => None,
        }
    }
}

/// Whether the card is put up: never over the lock; a saved file only when the settings want the card and do not disturb
/// is off; a failure always, as the person asked for a recording and has none.
pub fn shows_card(report: &Report, locked: bool, quiet: bool) -> bool {
    !locked
        && match report {
            Report::Saved { card, .. } => *card && !quiet,
            Report::Failed(_) => true,
        }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recorded {
    /// The seconds still counted on the screen.
    Counting(u32),
    /// Since this time, in seconds since 1970.
    On { since: u64, sound: bool, mic: bool },
    /// Stopped: the file is being finished.
    Saving,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Replay {
    /// How many seconds are kept.
    pub seconds: u32,
    pub sound: bool,
    pub mic: bool,
}

/// What is recorded now, as the compositor writes it (`zohara-recording-DISPLAY`): a line each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Recording {
    pub record: Option<Recorded>,
    pub replay: Option<Replay>,
}

impl Recording {
    pub fn parse(text: &str) -> Self {
        let mut found = Self::default();
        for line in text.lines().take(8) {
            let words: Vec<&str> = line.split_whitespace().collect();
            let has = |what: &str| words.iter().skip(3).any(|w| *w == what);
            match words.as_slice() {
                ["record", "count", left] => found.record = left.parse().ok().map(Recorded::Counting),
                ["record", "on", since, ..] => {
                    found.record = since.parse().ok().map(|since| Recorded::On { since, sound: has("sound"), mic: has("mic") });
                }
                ["record", "saving"] => found.record = Some(Recorded::Saving),
                ["replay", "on", seconds, ..] => {
                    found.replay = seconds.parse().ok().map(|seconds| Replay { seconds, sound: has("sound"), mic: has("mic") });
                }
                _ => {}
            }
        }
        found
    }

    pub fn any(self) -> bool {
        self.record.is_some() || self.replay.is_some()
    }

    /// Whether the microphone is recorded now.
    pub fn mic(self) -> bool {
        matches!(self.record, Some(Recorded::On { mic: true, .. })) || self.replay.is_some_and(|r| r.mic)
    }
}

/// A length of time as a clock shows it: `0:07`, `12:30`, `1:02:03`.
pub fn clock(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// The words of a recording's sign at `now` (seconds since 1970).
pub fn words(record: Recorded, now: u64) -> String {
    match record {
        Recorded::Counting(left) => format!("Recording in {left}"),
        Recorded::On { since, .. } => format!("Recording {}", clock(now.saturating_sub(since).min(MOST_SECONDS))),
        Recorded::Saving => "Saving…".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const THUMB_FILE: &str = "/run/user/1000/zohara-recording-thumb-wayland-1-3.png";

    #[test]
    fn a_finished_recording_is_read_from_the_socket() {
        let path = "/home/me/Videos/Screen recordings/Screen recording 2026-12-26 14-05-09.mp4";
        let sent = format!("record\0saved\0{path}\0{THUMB_FILE}\x0012\x001 2 3 4\0\x001\0recording");
        let want = Report::Saved {
            path: path.into(),
            thumb: THUMB_FILE.into(),
            seconds: 12,
            written: Written { disk: 1, number: 2, size: 3, changed: 4 },
            note: String::new(),
            card: true,
            replay: false,
        };
        assert_eq!(Report::from_line(&sent), Some(want));
        let replay = format!("record\0saved\0/v/Replay a.mp4\0{THUMB_FILE}\x0030\x001 2 3 4\0short\x000\0replay");
        assert!(matches!(Report::from_line(&replay), Some(Report::Saved { replay: true, card: false, .. })));
        assert_eq!(Report::from_line("record\0failed\0no\nspace"), Some(Report::Failed("no space".into())));
    }

    #[test]
    fn what_is_not_a_recording_of_ours_is_refused() {
        for (path, thumb) in [
            ("/etc/passwd", THUMB_FILE),
            ("Screen recording a.mp4", THUMB_FILE),
            ("/v/holiday.mp4", THUMB_FILE),
            ("/v/Screen recording a.txt", THUMB_FILE),
            ("/v/Screen recording a.mp4", "/etc/shadow"),
            ("/v/Screen recording a.mp4", "zohara-recording-thumb-1.png"),
        ] {
            let line = format!("record\0saved\0{path}\0{thumb}\x001\x001 2 3 4\0\x001\0recording");
            assert_eq!(Report::from_line(&line), None, "{path} {thumb}");
        }
        for bad in ["record", "record\0saved", "record\0failed", "screenshot\0failed\0x", "toggle start-menu"] {
            assert_eq!(Report::from_line(bad), None, "{bad:?}");
        }
        let odd = |written: &str, card: &str, what: &str| {
            Report::from_line(&format!("record\0saved\0/v/Replay a.mp4\0{THUMB_FILE}\x001\0{written}\0\0{card}\0{what}"))
        };
        assert!(odd("1 2 3 4", "1", "replay").is_some());
        assert!(odd("1 2 3", "1", "replay").is_none() && odd("1 2 3 4", "2", "replay").is_none() && odd("1 2 3 4", "1", "film").is_none());
    }

    #[test]
    fn the_card_is_not_put_over_the_lock_and_minds_do_not_disturb() {
        let saved = Report::from_line(&format!("record\0saved\0/v/Replay a.mp4\0{THUMB_FILE}\x001\x001 2 3 4\0\x001\0replay")).unwrap();
        let failed = Report::Failed("x".into());
        assert!(shows_card(&saved, false, false) && !shows_card(&saved, false, true) && !shows_card(&saved, true, false));
        assert!(shows_card(&failed, false, true) && !shows_card(&failed, true, false));
    }

    #[test]
    fn the_state_is_read_a_line_each() {
        assert_eq!(Recording::parse(""), Recording::default());
        assert!(!Recording::parse("").any());
        assert_eq!(Recording::parse("record count 3\n").record, Some(Recorded::Counting(3)));
        assert_eq!(Recording::parse("record saving\n").record, Some(Recorded::Saving));
        let both = Recording::parse("record on 100 sound mic\nreplay on 30 sound\n");
        assert_eq!(both.record, Some(Recorded::On { since: 100, sound: true, mic: true }));
        assert_eq!(both.replay, Some(Replay { seconds: 30, sound: true, mic: false }));
        assert!(both.any() && both.mic());
        let quiet = Recording::parse("record on 100\n");
        assert_eq!(quiet.record, Some(Recorded::On { since: 100, sound: false, mic: false }));
        assert!(!quiet.mic());
        for bad in ["record", "record on x", "record count", "replay on", "recording on 1", "replay on -1"] {
            assert!(!Recording::parse(bad).any(), "{bad}");
        }
    }

    #[test]
    fn the_time_is_said_as_a_clock_does() {
        assert_eq!((clock(7), clock(750), clock(3723)), ("0:07".into(), "12:30".into(), "1:02:03".into()));
        assert_eq!(words(Recorded::On { since: 100, sound: false, mic: false }, 165), "Recording 1:05");
        // a clock set back does not go negative
        assert_eq!(words(Recorded::On { since: 100, sound: false, mic: false }, 50), "Recording 0:00");
        assert_eq!(words(Recorded::Counting(3), 0), "Recording in 3");
        assert_eq!(words(Recorded::Saving, 0), "Saving…");
    }
}
