//! What the lock screen may say about notifications that came in while the screen was locked. Pure logic: no GTK, no bus.
//!
//! Only a count, or the names of the programs with counts, never the text of a notification. A program names itself, so
//! a name is cleaned of control characters and cut short before it is kept, and at most `MOST_PROGRAMS` are kept: the
//! rest are counted in the total only. The file the shell writes for the lock program is the text of `render`; the
//! lock program reads it back with `read`, so both sides share one format:
//!
//! ```text
//! count            (or programs, or off)
//! 3                (the total; not in off)
//! Mail<TAB>2       (programs only: one line per program)
//! ```

/// Program names kept on the lock screen.
pub const MOST_PROGRAMS: usize = 8;
/// Characters of a program's name that are kept.
pub const NAME_CHARS: usize = 40;

/// What the person chose in the settings (`[lock] notifications`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Count,
    Programs,
    Off,
}

impl Mode {
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim() {
            "count" => Some(Self::Count),
            "programs" => Some(Self::Programs),
            "off" => Some(Self::Off),
            _ => None,
        }
    }
}

/// The notifications that came in while locked, as the shell counts them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notes {
    total: u32,
    programs: Vec<(String, u32)>,
}

/// A program's name as it is shown: no control characters, at most `NAME_CHARS` characters, never empty.
pub fn shown_name(app: &str) -> String {
    let cleaned: String = app.chars().filter(|c| !c.is_control()).take(NAME_CHARS).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() { "Program".to_owned() } else { trimmed.to_owned() }
}

impl Notes {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn total(&self) -> u32 {
        self.total
    }

    /// One notification came in from `app`.
    pub fn note(&mut self, app: &str) {
        self.total = self.total.saturating_add(1);
        let name = shown_name(app);
        if let Some((_, count)) = self.programs.iter_mut().find(|(n, _)| *n == name) {
            *count = count.saturating_add(1);
        } else if self.programs.len() < MOST_PROGRAMS {
            self.programs.push((name, 1));
        }
    }

    /// The file's text for `mode`.
    pub fn render(&self, mode: Mode) -> String {
        match mode {
            Mode::Off => "off\n".to_owned(),
            Mode::Count => format!("count\n{}\n", self.total),
            Mode::Programs => {
                let mut text = format!("programs\n{}\n", self.total);
                for (name, count) in &self.programs {
                    text.push_str(&format!("{name}\t{count}\n"));
                }
                text
            }
        }
    }
}

/// What the lock program is to show, as read from the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    Nothing,
    Count(u32),
    Programs { total: u32, programs: Vec<(String, u32)> },
}

/// The file's text read back. Anything not understood shows nothing.
pub fn read(text: &str) -> Shown {
    let mut lines = text.lines().take(MOST_PROGRAMS + 2);
    let total = |line: Option<&str>| line.and_then(|l| l.trim().parse::<u32>().ok());
    match lines.next().map(str::trim) {
        Some("count") => total(lines.next()).map_or(Shown::Nothing, Shown::Count),
        Some("programs") => {
            let Some(total) = total(lines.next()) else { return Shown::Nothing };
            let programs = lines
                .filter_map(|line| {
                    let (name, count) = line.rsplit_once('\t')?;
                    Some((shown_name(name), count.parse::<u32>().ok()?))
                })
                .take(MOST_PROGRAMS)
                .collect();
            Shown::Programs { total, programs }
        }
        _ => Shown::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_only_by_default_and_no_name_leaves_the_shell() {
        let mut notes = Notes::default();
        notes.note("Mail");
        notes.note("Chat");
        assert_eq!(notes.render(Mode::Count), "count\n2\n");
        assert!(!notes.render(Mode::Count).contains("Mail"));
        assert_eq!(notes.render(Mode::Off), "off\n");
    }

    #[test]
    fn programs_are_counted_and_the_list_is_kept_short() {
        let mut notes = Notes::default();
        for _ in 0..3 {
            notes.note("Mail");
        }
        for i in 0..(MOST_PROGRAMS + 3) {
            notes.note(&format!("app {i}"));
        }
        assert_eq!(notes.total(), 3 + MOST_PROGRAMS as u32 + 3);
        let text = notes.render(Mode::Programs);
        assert_eq!(text.lines().filter(|l| l.contains('\t')).count(), MOST_PROGRAMS);
        assert!(text.starts_with("programs\n14\nMail\t3\n"));
    }

    #[test]
    fn a_hostile_name_is_cut_and_cleaned() {
        let long = format!("bad\tname\n\u{7}{}", "x".repeat(500));
        assert_eq!(shown_name(&long).chars().count(), NAME_CHARS);
        assert!(!shown_name(&long).chars().any(char::is_control));
        assert_eq!(shown_name("   \n "), "Program");
        let mut notes = Notes::default();
        notes.note(&long);
        assert_eq!(notes.render(Mode::Programs).lines().count(), 3);
    }

    #[test]
    fn the_file_is_read_back_and_junk_shows_nothing() {
        let mut notes = Notes::default();
        notes.note("Mail");
        notes.note("Mail");
        notes.note("Chat");
        assert_eq!(read(&notes.render(Mode::Count)), Shown::Count(3));
        assert_eq!(
            read(&notes.render(Mode::Programs)),
            Shown::Programs { total: 3, programs: vec![("Mail".into(), 2), ("Chat".into(), 1)] }
        );
        assert_eq!(read(&notes.render(Mode::Off)), Shown::Nothing);
        assert_eq!(read(""), Shown::Nothing);
        assert_eq!(read("count\nmany\n"), Shown::Nothing);
        assert_eq!(read("programs\n2\nno count here\n"), Shown::Programs { total: 2, programs: vec![] });
    }

    #[test]
    fn the_mode_words() {
        assert_eq!(Mode::parse("count\n"), Some(Mode::Count));
        assert_eq!(Mode::parse(" programs "), Some(Mode::Programs));
        assert_eq!(Mode::parse("off"), Some(Mode::Off));
        assert_eq!(Mode::parse("text"), None);
    }
}
