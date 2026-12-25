//! The quick settings tiles the person chose, kept in the state folder. A missing or bad file gives the default.

use std::{
    io::Read,
    path::{Path, PathBuf},
};

use shell_model::quick_tiles::{self, Entry};

/// Most bytes of the file that are read: a list of tiles is a few hundred at most.
const MAX_BYTES: u64 = 4096;

/// `$XDG_STATE_HOME/zohara/quick-tiles.txt`, or the same under `~/.local/state`. Only absolute folders count.
pub fn file() -> Option<PathBuf> {
    let absolute = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let dir = absolute("XDG_STATE_HOME").or_else(|| absolute("HOME").map(|h| h.join(".local/state")))?;
    Some(dir.join("zohara/quick-tiles.txt"))
}

/// Reads the list from a file; anything unreadable or not a list of tiles gives the default.
pub fn read(path: &Path) -> Vec<Entry> {
    let mut text = String::new();
    let read = std::fs::File::open(path).and_then(|f| f.take(MAX_BYTES).read_to_string(&mut text));
    match read {
        Ok(_) => quick_tiles::parse(&text),
        Err(_) => quick_tiles::default_layout(),
    }
}

/// The list as the person has it now.
pub fn load() -> Vec<Entry> {
    file().map_or_else(quick_tiles::default_layout, |path| read(&path))
}

/// Writes the list: to a file beside it first, then renamed over it, so that a stop in the middle keeps the old one.
pub fn save(list: &[Entry]) -> bool {
    let Some(path) = file() else {
        return false;
    };
    let Some(dir) = path.parent() else {
        return false;
    };
    let temp = dir.join("quick-tiles.txt.new");
    let done = std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(&temp, quick_tiles::to_text(list)))
        .and_then(|()| std::fs::rename(&temp, &path));
    if let Err(e) = &done {
        eprintln!("shell-services: the quick settings tiles are not kept: {e}");
    }
    done.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_gives_the_default_layout() {
        let missing = Path::new("/nonexistent-zohara-test/quick-tiles.txt");
        assert_eq!(read(missing), quick_tiles::default_layout());
    }
}
