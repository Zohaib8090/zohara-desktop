//! The notes the shell writes for this screen: counts and, if the settings say so, program names. Never the text of a
//! notification. The file is in the runtime directory, readable by this user only (`zohara-lock-notes-<display>`).

use std::path::{Path, PathBuf};

use crate::{
    lock_notes::{Mode, Shown, read},
    session,
};

/// The file for this compositor's display.
pub fn path() -> Option<PathBuf> {
    session::file("zohara-lock-notes")
}

/// What the file says now, no more than the settings allow (the shell may not have written it again since they changed).
/// Nothing when it cannot be read.
pub fn now(path: &Path, mode: Mode) -> Shown {
    session::read(path).map_or(Shown::Nothing, |text| allowed(read(&text), mode))
}

fn allowed(shown: Shown, mode: Mode) -> Shown {
    match (mode, shown) {
        (Mode::Off, _) => Shown::Nothing,
        (Mode::Count, Shown::Programs { total, .. }) => Shown::Count(total),
        (_, shown) => shown,
    }
}

/// The line the lock screen shows about them, if there is anything to say.
pub fn line(shown: &Shown) -> Option<String> {
    match shown {
        Shown::Nothing | Shown::Count(0) => None,
        Shown::Count(1) => Some("1 notification while locked".to_owned()),
        Shown::Count(n) => Some(format!("{n} notifications while locked")),
        Shown::Programs { total: 0, .. } => None,
        Shown::Programs { total, programs } => {
            let names: Vec<String> = programs.iter().map(|(name, count)| format!("{name} {count}")).collect();
            Some(format!("{total} while locked: {}", names.join(", ")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_hold_back_names_that_are_still_in_the_file() {
        let names = Shown::Programs { total: 2, programs: vec![("Mail".into(), 2)] };
        assert_eq!(allowed(names.clone(), Mode::Programs), names);
        assert_eq!(allowed(names.clone(), Mode::Count), Shown::Count(2));
        assert_eq!(allowed(names, Mode::Off), Shown::Nothing);
    }

    #[test]
    fn the_line_says_counts_and_names_only_when_there_are_some() {
        assert_eq!(line(&Shown::Nothing), None);
        assert_eq!(line(&Shown::Count(0)), None);
        assert_eq!(line(&Shown::Count(1)).as_deref(), Some("1 notification while locked"));
        assert_eq!(line(&Shown::Count(4)).as_deref(), Some("4 notifications while locked"));
        let programs = Shown::Programs { total: 3, programs: vec![("Mail".into(), 2), ("Chat".into(), 1)] };
        assert_eq!(line(&programs).as_deref(), Some("3 while locked: Mail 2, Chat 1"));
        assert_eq!(line(&Shown::Programs { total: 0, programs: vec![] }), None);
    }

    #[test]
    fn a_missing_file_says_nothing() {
        assert_eq!(now(Path::new("/nonexistent/zohara-lock-notes-none"), Mode::Programs), Shown::Nothing);
    }
}
