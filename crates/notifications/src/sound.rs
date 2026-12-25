//! The sound that comes with a notification: which sound it is, and how often one may play. Pure: the program that
//! plays the sound is in the shell.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::store::Request;

/// The largest file the `sound-file` hint may name.
pub const LARGEST_FILE: u64 = 5 * 1024 * 1024;
/// The freedesktop sound of a notification that names none.
pub const DEFAULT_NAME: &str = "message-new-instant";
/// The freedesktop sound of a critical notification that names none.
pub const CRITICAL_NAME: &str = "dialog-warning";
/// Not sooner than this after the last sound.
pub const GAP: Duration = Duration::from_secs(1);

/// What to play.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cue {
    /// A sound of the sound theme, by its name.
    Named(String),
    /// The file the program named, and the sound to play when `usable_file` turns it down.
    File { path: PathBuf, name: String },
}

/// The sound a request asks for, or `None` when it is to be silent: `suppress-sound`, or a new value for a progress bar
/// already shown. A `sound-file` comes first, then `sound-name`, then the freedesktop default for its urgency. The file
/// is not looked at here: that can be slow, so the player does it away from the shell's own thread.
pub fn cue_for(request: &Request<'_>) -> Option<Cue> {
    if request.suppress_sound || (request.value.is_some() && request.replaces != 0) {
        return None;
    }
    let name = request.sound_name.trim();
    let name = if valid_name(name) {
        name
    } else if request.urgency >= 2 {
        CRITICAL_NAME
    } else {
        DEFAULT_NAME
    }
    .to_owned();
    let path = PathBuf::from(request.sound_file);
    Some(if path.is_absolute() {
        Cue::File { path, name }
    } else {
        Cue::Named(name)
    })
}

/// A sound name as the theme knows it: letters, digits, `-`, `_` and `.`, and not too long.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The file to play for a `sound-file` path, links followed: a regular file of at most `LARGEST_FILE` bytes that is not
/// on a mount of another machine (gvfs, FUSE under `/run/user`). This reads the disk and may wait on it.
pub fn usable_file(path: &Path) -> Option<PathBuf> {
    let real = std::fs::canonicalize(path).ok()?;
    if real.starts_with("/run/user") || real.components().any(|c| c.as_os_str() == "gvfs") {
        return None;
    }
    let meta = std::fs::metadata(&real).ok()?;
    (meta.is_file() && meta.len() <= LARGEST_FILE).then_some(real)
}

/// Lets a sound through at most once per `GAP`.
#[derive(Debug, Default)]
pub struct Pacer {
    last: Option<Instant>,
}

impl Pacer {
    /// True, and noted, when a sound may play at `now`.
    pub fn allow(&mut self, now: Instant) -> bool {
        if self
            .last
            .is_some_and(|at| now.saturating_duration_since(at) < GAP)
        {
            return false;
        }
        self.last = Some(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request<'a>() -> Request<'a> {
        Request {
            urgency: 1,
            ..Default::default()
        }
    }

    #[test]
    fn a_normal_notification_has_the_default_sound() {
        assert_eq!(
            cue_for(&request()),
            Some(Cue::Named(DEFAULT_NAME.to_owned()))
        );
    }

    #[test]
    fn a_critical_one_has_the_critical_sound() {
        let critical = Request {
            urgency: 2,
            ..request()
        };
        assert_eq!(
            cue_for(&critical),
            Some(Cue::Named(CRITICAL_NAME.to_owned()))
        );
    }

    #[test]
    fn suppress_sound_is_silent() {
        let quiet = Request {
            suppress_sound: true,
            sound_name: "bell",
            ..request()
        };
        assert_eq!(cue_for(&quiet), None);
    }

    #[test]
    fn a_sound_name_is_used_only_when_it_is_a_plain_name() {
        let named = Request {
            sound_name: "bell-window-system",
            ..request()
        };
        assert_eq!(
            cue_for(&named),
            Some(Cue::Named("bell-window-system".to_owned()))
        );
        let odd = Request {
            sound_name: "../../bell",
            ..request()
        };
        assert_eq!(cue_for(&odd), Some(Cue::Named(DEFAULT_NAME.to_owned())));
    }

    #[test]
    fn a_sound_file_comes_with_the_sound_to_play_without_it() {
        let file = Request {
            sound_file: "/nowhere/x.oga",
            sound_name: "bell",
            ..request()
        };
        assert_eq!(
            cue_for(&file),
            Some(Cue::File {
                path: "/nowhere/x.oga".into(),
                name: "bell".to_owned()
            })
        );
        let relative = Request {
            sound_file: "small.oga",
            ..request()
        };
        assert_eq!(
            cue_for(&relative),
            Some(Cue::Named(DEFAULT_NAME.to_owned()))
        );
    }

    #[test]
    fn a_new_value_of_a_progress_bar_is_silent() {
        let first = Request {
            value: Some(10),
            ..request()
        };
        assert!(cue_for(&first).is_some());
        let update = Request {
            replaces: 7,
            ..first
        };
        assert_eq!(cue_for(&update), None);
        let message = Request {
            replaces: 7,
            ..request()
        };
        assert!(cue_for(&message).is_some());
    }

    #[test]
    fn a_sound_file_must_be_a_regular_file_under_the_limit() {
        let dir = std::env::temp_dir().join(format!("zohara-sound-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("gvfs")).unwrap();
        let dir = std::fs::canonicalize(&dir).unwrap();
        let small = dir.join("small.oga");
        std::fs::write(&small, b"sound").unwrap();
        let big = dir.join("big.oga");
        std::fs::write(&big, vec![0u8; (LARGEST_FILE + 1) as usize]).unwrap();
        let far = dir.join("gvfs/x.oga");
        std::fs::write(&far, b"sound").unwrap();
        let link = dir.join("link.oga");
        std::os::unix::fs::symlink(&far, &link).unwrap();

        assert_eq!(usable_file(&small), Some(small.clone()));
        assert_eq!(usable_file(&big), None);
        assert_eq!(usable_file(&dir), None);
        assert_eq!(usable_file(&far), None);
        assert_eq!(
            usable_file(&link),
            None,
            "a link must not lead there either"
        );
        assert_eq!(usable_file(&dir.join("missing.oga")), None);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn at_most_one_sound_in_each_gap() {
        let mut pacer = Pacer::default();
        let start = Instant::now();
        assert!(pacer.allow(start));
        assert!(!pacer.allow(start + Duration::from_millis(400)));
        assert!(!pacer.allow(start + Duration::from_millis(999)));
        assert!(pacer.allow(start + GAP));
        assert!(!pacer.allow(start + GAP + Duration::from_millis(10)));
    }
}
