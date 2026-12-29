//! What the person set for each program: pop-ups, sound, the lock screen and priority. Kept in one small text file in
//! the state folder, written whole. The file is read with a size limit, and a line that is not right is ignored, so a
//! bad file costs the defaults and nothing else.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::clean;

/// The most a file may be; a bigger one is not read. Room for the most programs with the longest names.
pub const LARGEST_FILE: u64 = 192 * 1024;
/// How many programs have settings of their own.
pub const MOST_PROGRAMS: usize = 500;
/// The file's name in the state folder.
pub const FILE_NAME: &str = "notification-programs.txt";

/// What is set for one program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Program {
    /// Pop-ups on the screen.
    pub popups: bool,
    /// Its sound.
    pub sound: bool,
    /// Shown on the lock screen, with its text (only the program's name is shown when this is off).
    pub lock_screen: bool,
    /// Comes through do not disturb.
    pub priority: bool,
}

impl Program {
    /// Whether a notification comes through: always without do not disturb, else critical ones and priority programs.
    pub fn comes_through(self, quiet: bool, presenting: bool, critical: bool) -> bool {
        // while others watch the screen a program with priority waits too: its words would be shown to them
        !quiet || critical || (self.priority && !presenting)
    }
}

impl Default for Program {
    fn default() -> Self {
        Self {
            popups: true,
            sound: true,
            lock_screen: false,
            priority: false,
        }
    }
}

/// The settings of all programs that have some; the others have the defaults.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Settings {
    programs: BTreeMap<String, Program>,
}

/// The file in the state folder: `$XDG_STATE_HOME/zohara/` or `~/.local/state/zohara/`.
pub fn default_path() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))?;
    Some(state.join("zohara").join(FILE_NAME))
}

/// A program's name as it is kept: cleaned like any other text, so it has no tab or line break.
fn key(app: &str) -> Option<String> {
    // trimmed again: a name kept on a notification was cleaned once already, and both must give one key
    let name = clean::line(app, clean::APP).trim().to_owned();
    (!name.is_empty()).then_some(name)
}

fn flags(p: Program) -> String {
    [p.popups, p.sound, p.lock_screen, p.priority]
        .map(|on| if on { '1' } else { '0' })
        .iter()
        .collect()
}

fn parse_flags(text: &str) -> Option<Program> {
    let [popups, sound, lock_screen, priority] = text.as_bytes() else {
        return None;
    };
    let on = |b: &u8| match b {
        b'1' => Some(true),
        b'0' => Some(false),
        _ => None,
    };
    Some(Program {
        popups: on(popups)?,
        sound: on(sound)?,
        lock_screen: on(lock_screen)?,
        priority: on(priority)?,
    })
}

impl Settings {
    /// What is set for a program: its own, or the defaults.
    pub fn get(&self, app: &str) -> Program {
        key(app)
            .and_then(|k| self.programs.get(&k).copied())
            .unwrap_or_default()
    }

    /// Sets a program's settings. False when the name is empty or there are too many programs.
    pub fn set(&mut self, app: &str, program: Program) -> bool {
        let Some(k) = key(app) else {
            return false;
        };
        if !self.programs.contains_key(&k) && self.programs.len() >= MOST_PROGRAMS {
            return false;
        }
        self.programs.insert(k, program);
        true
    }

    /// The text of the file: one line per program, `name<TAB>flags`, flags as 1 or 0 for pop-ups, sound, lock screen
    /// and priority.
    pub fn to_text(&self) -> String {
        self.programs
            .iter()
            .map(|(name, p)| format!("{name}\t{}\n", flags(*p)))
            .collect()
    }

    /// Reads the text of a file. A line that is not right is left out; so is any program past the most.
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.lines().take(MOST_PROGRAMS * 2) {
            let Some((name, flags)) = line.rsplit_once('\t') else {
                continue;
            };
            if let (Some(program), Some(name)) = (parse_flags(flags), key(name)) {
                settings.set(&name, program);
            }
        }
        settings
    }

    /// Reads the file in the state folder. A missing, too big or unreadable file gives the defaults.
    pub fn load(path: &Path) -> Self {
        let small = fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= LARGEST_FILE);
        if !small {
            return Self::default();
        }
        fs::read_to_string(path).map_or_else(|_| Self::default(), |text| Self::parse(&text))
    }

    /// Writes the whole file at once: to a temporary file first, then in place of the old one.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let text = self.to_text();
        if text.len() as u64 > LARGEST_FILE {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "too many programs to keep"));
        }
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temporary = path.with_extension("tmp");
        let mut file = fs::File::create(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet() -> Program {
        Program {
            popups: false,
            sound: false,
            lock_screen: true,
            priority: true,
        }
    }

    #[test]
    fn defaults_until_something_is_set() {
        let mut s = Settings::default();
        assert_eq!(s.get("Mail"), Program::default());
        assert!(s.set("Mail", quiet()));
        assert_eq!(s.get("Mail"), quiet());
        assert_eq!(s.get("Chat"), Program::default());
        assert!(!s.set("", quiet()));
    }

    #[test]
    fn critical_and_priority_come_through() {
        let plain = Program::default();
        assert!(plain.comes_through(false, false, false) && plain.comes_through(true, false, true));
        assert!(!plain.comes_through(true, false, false));
        let important = Program { priority: true, ..plain };
        assert!(important.comes_through(true, false, false));
        assert!(!important.comes_through(true, true, false), "not while the screen is shared");
        assert!(important.comes_through(true, true, true), "critical always");
    }

    #[test]
    fn a_file_round_trips() {
        let mut s = Settings::default();
        s.set("Mail", quiet());
        s.set("Chat\tnext", Program::default());
        let text = s.to_text();
        assert_eq!(text.lines().count(), 2);
        assert_eq!(Settings::parse(&text), s);
    }

    #[test]
    fn bad_lines_are_ignored() {
        let text = "Mail\t0101\nno tab here\nBad\t01x1\nLong\t11\n\t1111\nOk\t0000\n";
        let s = Settings::parse(text);
        assert!(!s.get("Mail").lock_screen);
        assert!(!s.get("Mail").popups && s.get("Mail").sound);
        assert!(!s.get("Ok").popups);
        assert_eq!(s.get("Bad"), Program::default());
        assert_eq!(s.get("Long"), Program::default());
    }

    #[test]
    fn a_hostile_name_is_cleaned_and_cannot_add_lines() {
        let mut s = Settings::default();
        s.set("Evil\nName\t1111", quiet());
        let text = s.to_text();
        assert_eq!(text.lines().count(), 1);
        assert_eq!(Settings::parse(&text), s);
        let long = "x".repeat(1000);
        assert!(s.set(&long, quiet()));
        assert!(s.to_text().lines().all(|l| l.chars().count() < 200));
    }

    #[test]
    fn a_name_and_its_cleaned_form_are_one_program() {
        let mut s = Settings::default();
        let odd = "\u{1}Mail\u{1b}";
        s.set(&clean::line(odd, clean::APP), quiet());
        assert_eq!(s.get(odd), quiet());
    }

    #[test]
    fn the_longest_names_of_the_most_programs_fit_the_file() {
        let mut s = Settings::default();
        for i in 0..MOST_PROGRAMS {
            s.set(&format!("{i:04}{}", "\u{1d11e}".repeat(clean::APP)), quiet());
        }
        assert!(s.to_text().len() as u64 <= LARGEST_FILE);
    }

    #[test]
    fn the_number_of_programs_is_bounded() {
        let mut s = Settings::default();
        for i in 0..MOST_PROGRAMS {
            assert!(s.set(&format!("p{i}"), quiet()));
        }
        assert!(!s.set("one more", quiet()));
        assert!(s.set("p0", Program::default()), "a program already kept can change");
        assert_eq!(Settings::parse(&s.to_text()).programs.len(), MOST_PROGRAMS);
    }

    #[test]
    fn a_file_is_saved_whole_and_loaded_back() {
        let dir = std::env::temp_dir().join(format!("zohara-notify-test-{}", std::process::id()));
        let path = dir.join(FILE_NAME);
        let mut s = Settings::default();
        s.set("Mail", quiet());
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        fs::write(&path, vec![b'x'; (LARGEST_FILE + 1) as usize]).unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        assert_eq!(Settings::load(&dir.join("missing.txt")), Settings::default());
        let _ = fs::remove_dir_all(&dir);
    }
}
