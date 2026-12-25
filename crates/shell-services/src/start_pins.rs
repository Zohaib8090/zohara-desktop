//! The programs pinned in the start menu, in the order they were pinned, kept in the state folder. The file has one
//! program id on each line. A program that is no longer installed keeps its line, so that it is pinned again when it is
//! back.

use std::{cell::RefCell, path::PathBuf};

use shell_model::AppId;

use crate::state_file;

/// Most programs kept, and the longest id in bytes.
const MOST: usize = 256;
const MOST_ID: usize = 256;

/// The pins, written to their file at each change.
pub struct StartPins {
    /// `None`: kept only as long as the shell runs.
    path: Option<PathBuf>,
    list: RefCell<Vec<AppId>>,
}

impl StartPins {
    /// The person's own: `~/.local/state/zohara/start-pins.txt`.
    pub fn load() -> Self {
        state_file::path("start-pins.txt").map_or_else(Self::in_memory, Self::at)
    }

    /// Pins that are not kept, for tests.
    pub fn in_memory() -> Self {
        Self { path: None, list: RefCell::default() }
    }

    /// The pins of one file. A file that cannot be read is left alone.
    pub fn at(path: PathBuf) -> Self {
        match state_file::read(&path) {
            Ok(text) => Self { path: Some(path), list: RefCell::new(parse(&text)) },
            Err(e) => {
                eprintln!("shell-services: {} cannot be read, start menu pins are not kept: {e}", path.display());
                Self::in_memory()
            }
        }
    }

    /// The pinned programs, the one pinned first in front.
    pub fn list(&self) -> Vec<AppId> {
        self.list.borrow().clone()
    }

    pub fn has(&self, app: &AppId) -> bool {
        self.list.borrow().contains(app)
    }

    /// Pins or unpins a program; says whether that changed anything.
    pub fn set(&self, app: &AppId, pinned: bool) -> bool {
        if self.has(app) == pinned || (pinned && (!usable(&app.0) || self.list.borrow().len() >= MOST)) {
            return false;
        }
        if pinned {
            self.list.borrow_mut().push(app.clone());
        } else {
            self.list.borrow_mut().retain(|a| a != app);
        }
        if let Some(path) = &self.path {
            let text: String = self.list.borrow().iter().map(|a| format!("{}\n", a.0)).collect();
            if let Err(e) = state_file::write(path, &text) {
                eprintln!("shell-services: the start menu pins are not kept: {e}");
            }
        }
        true
    }
}

fn usable(app: &str) -> bool {
    !app.trim().is_empty() && app.trim() == app && app.len() <= MOST_ID && !app.chars().any(char::is_control)
}

fn parse(text: &str) -> Vec<AppId> {
    let mut found: Vec<AppId> = Vec::new();
    for app in text.lines().map(str::trim).filter(|a| usable(a)) {
        let app = AppId::from(app);
        if !found.contains(&app) && found.len() < MOST {
            found.push(app);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(pins: &StartPins) -> Vec<String> {
        pins.list().into_iter().map(|a| a.0).collect()
    }

    fn file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zohara-start-pins-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("zohara/start-pins.txt")
    }

    #[test]
    fn pins_are_there_in_their_order_when_the_shell_starts_again() {
        let path = file("order");
        let pins = StartPins::at(path.clone());
        assert!(ids(&pins).is_empty());
        for app in ["zed", "browser", "mail"] {
            assert!(pins.set(&AppId::from(app), true));
        }
        assert!(!pins.set(&AppId::from("mail"), true), "pinned already");
        assert_eq!(ids(&StartPins::at(path.clone())), ["zed", "browser", "mail"]);
        assert!(pins.set(&AppId::from("browser"), false));
        assert!(!pins.set(&AppId::from("browser"), false), "not pinned");
        assert_eq!(ids(&StartPins::at(path)), ["zed", "mail"]);
    }

    #[test]
    fn a_damaged_file_gives_the_lines_that_make_sense() {
        let got: Vec<String> = parse("  a \n\nb\na\n\u{7}bell\nc d\n").into_iter().map(|a| a.0).collect();
        assert_eq!(got, ["a", "b", "c d"]);
        assert_eq!(parse(&"x\n".repeat(5)).len(), 1);
        let many: String = (0..MOST + 5).map(|i| format!("p{i}\n")).collect();
        assert_eq!(parse(&many).len(), MOST);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_written_over() {
        let path = file("unreadable");
        // a folder in its place
        std::fs::create_dir_all(&path).unwrap();
        let pins = StartPins::at(path.clone());
        assert!(pins.set(&AppId::from("mail"), true));
        assert!(path.is_dir());
    }

    #[test]
    fn a_name_that_would_break_the_file_is_not_pinned() {
        let pins = StartPins::in_memory();
        assert!(!pins.set(&AppId::from("a\nb"), true));
        assert!(!pins.set(&AppId::from(""), true));
        assert!(ids(&pins).is_empty());
    }
}
