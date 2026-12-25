//! The on-screen keyboard's shape (wide, floating or split), kept in the state folder. A missing or bad file gives wide.

use std::{io::Read, path::PathBuf};

use shell_model::osk_shape::Shape;

/// Most bytes of the file that are read: one word.
const MAX_BYTES: u64 = 64;

/// `$XDG_STATE_HOME/zohara/keyboard-shape.txt`, or the same under `~/.local/state`. Only absolute folders count.
pub fn file() -> Option<PathBuf> {
    let absolute = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let dir = absolute("XDG_STATE_HOME").or_else(|| absolute("HOME").map(|h| h.join(".local/state")))?;
    Some(dir.join("zohara/keyboard-shape.txt"))
}

/// The shape the person chose; wide when there is none.
pub fn load() -> Shape {
    let Some(path) = file() else { return Shape::default() };
    let mut text = String::new();
    let read = std::fs::File::open(path).and_then(|f| f.take(MAX_BYTES).read_to_string(&mut text));
    match read {
        Ok(_) => Shape::parse(&text).unwrap_or_default(),
        Err(_) => Shape::default(),
    }
}

/// Writes the shape: to a file beside it first, then renamed over it.
pub fn save(shape: Shape) -> bool {
    let Some(path) = file() else { return false };
    let Some(dir) = path.parent() else { return false };
    let temp = dir.join("keyboard-shape.txt.new");
    let done = std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(&temp, format!("{}\n", shape.word())))
        .and_then(|()| std::fs::rename(&temp, &path));
    if let Err(e) = &done {
        eprintln!("shell-services: the on-screen keyboard's shape is not kept: {e}");
    }
    done.is_ok()
}
