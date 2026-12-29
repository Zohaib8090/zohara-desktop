//! The programs pinned in the start menu, in the order they were pinned, kept in the state folder. The file has one
//! program id on each line. A program that is no longer installed keeps its line, so that it is pinned again when it is
//! back.

use std::{
    cell::RefCell,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

use shell_model::AppId;

use crate::app_use;

/// Most programs kept.
const MOST: usize = 256;
/// No more of the file than this is read.
const MOST_BYTES: u64 = 64 * 1024;

/// The pins, written to their file at each change.
pub struct StartPins {
    /// `None`: kept only as long as the shell runs.
    path: Option<PathBuf>,
    list: RefCell<Vec<AppId>>,
}

impl StartPins {
    /// The person's own: `~/.local/state/zohara/start-pins.txt`.
    pub fn load() -> Self {
        app_use::state_path("start-pins.txt").map_or_else(Self::in_memory, Self::at)
    }

    /// Pins that are not kept, for tests.
    pub fn in_memory() -> Self {
        Self { path: None, list: RefCell::default() }
    }

    /// The pins of one file. A file that cannot be read is left alone.
    pub fn at(path: PathBuf) -> Self {
        match read(&path) {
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
            if let Err(e) = app_use::save(path, &text) {
                eprintln!("shell-services: the start menu pins are not kept: {e}");
            }
        }
        true
    }
}

/// The file's text; nothing when there is no file. An error means that there is one which cannot be read, and that it
/// must not be written over.
fn read(path: &Path) -> io::Result<String> {
    match fs::metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
        Err(e) => return Err(e),
        // something else put there must not stall the shell
        Ok(at) if !at.is_file() => return Err(io::Error::other("it is not a file")),
        Ok(_) => {}
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(MOST_BYTES).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// An id that stands on a line of its own.
fn usable(app: &str) -> bool {
    app_use::usable(app) && app.trim() == app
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
