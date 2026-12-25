//! The on-screen keyboard's shape (wide, floating or split), kept in the state folder. A missing or bad file gives wide.

use std::{io::Read, path::PathBuf};

use shell_model::osk_shape::{self, Shape};

/// Most bytes of the file that are read: one word.
const MAX_BYTES: u64 = 64;

/// `$XDG_STATE_HOME/zohara/keyboard-shape.txt`, or the same under `~/.local/state`. Only absolute folders count.
pub fn file() -> Option<PathBuf> {
    let absolute = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let dir = absolute("XDG_STATE_HOME").or_else(|| absolute("HOME").map(|h| h.join(".local/state")))?;
    Some(dir.join("zohara/keyboard-shape.txt"))
}

/// Where the floating keyboard was dragged to (from the right and the bottom edge); the corner when there is none.
pub fn load_place() -> (i32, i32) {
    let mut text = String::new();
    let read = file()
        .map(|p| p.with_file_name("keyboard-place.txt"))
        .and_then(|p| std::fs::File::open(p).ok())
        .is_some_and(|f| f.take(MAX_BYTES).read_to_string(&mut text).is_ok());
    read.then(|| osk_shape::parse_place(&text)).flatten().unwrap_or_default()
}

/// Writes the place, as `save` writes the shape.
pub fn save_place(place: (i32, i32)) -> bool {
    write("keyboard-place.txt", &format!("{} {}\n", place.0, place.1))
}

/// Writes a file of the state folder: to a file beside it first, then renamed over it.
fn write(name: &str, text: &str) -> bool {
    let Some(path) = file().map(|p| p.with_file_name(name)) else { return false };
    let Some(dir) = path.parent() else { return false };
    let temp = dir.join(format!("{name}.new"));
    let done = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&temp, text)).and_then(|()| std::fs::rename(&temp, &path));
    if let Err(e) = &done {
        eprintln!("shell-services: {name} is not kept: {e}");
    }
    done.is_ok()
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

/// Writes the shape.
pub fn save(shape: Shape) -> bool {
    write("keyboard-shape.txt", &format!("{}\n", shape.word()))
}
