//! The files of this session that the lock program reads, and the one request it makes. All are in the runtime directory
//! and named after the compositor's display. The compositor starts us with a connection of our own and no
//! `WAYLAND_DISPLAY`, so it names the display in `ZOHARA_LOCK_DISPLAY`.

use std::{
    io::Read,
    os::unix::net::UnixDatagram,
    path::{Path, PathBuf},
};

use crate::lock_settings::LockSettings;

/// A file of ours is small; more than this is not read.
const MOST_BYTES: u64 = 16 * 1024;

/// The display's name: the last part only, so that it cannot lead out of the runtime directory.
fn display_from(given: Option<String>, wayland: Option<String>) -> Option<String> {
    let display = given.filter(|d| !d.is_empty()).or(wayland)?;
    Some(Path::new(&display).file_name()?.to_str()?.to_owned())
}

/// `NAME-DISPLAY` in the runtime directory.
pub fn file(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")?;
    let display = display_from(std::env::var("ZOHARA_LOCK_DISPLAY").ok(), std::env::var("WAYLAND_DISPLAY").ok())?;
    Some(Path::new(&dir).join(format!("{name}-{display}")))
}

/// The text of a small plain file. A pipe or device put in its place is not opened: it could hold us for ever.
pub fn read(path: &Path) -> Option<String> {
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    std::fs::File::open(path).ok()?.take(MOST_BYTES).read_to_string(&mut text).ok()?;
    Some(text)
}

/// The settings the compositor wrote. Without that file the usual ones, with the wallpaper the login script names.
pub fn settings() -> LockSettings {
    match file("zohara-lock-settings").and_then(|path| read(&path)) {
        Some(text) => LockSettings::parse(&text),
        None => LockSettings { wallpaper: std::env::var("ZOHARA_WALLPAPER").unwrap_or_default(), ..LockSettings::default() },
    }
}

/// Asks the compositor for the next keyboard layout, as Super+Space does. Never waits.
pub fn next_layout() {
    let Some(path) = file("zohara-control") else { return };
    let sent = UnixDatagram::unbound().and_then(|socket| {
        socket.set_nonblocking(true)?;
        socket.send_to(b"layout next", &path)
    });
    if let Err(e) = sent {
        eprintln!("zohara-lock: could not ask for the next layout: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_display_is_named_by_the_compositor_first_and_never_leads_elsewhere() {
        let named = |a: Option<&str>, b: Option<&str>| display_from(a.map(Into::into), b.map(Into::into));
        assert_eq!(named(Some("wayland-2"), Some("wayland-0")), Some("wayland-2".into()));
        assert_eq!(named(None, Some("/run/user/1000/wayland-1")), Some("wayland-1".into()));
        assert_eq!(named(Some(""), Some("wayland-1")), Some("wayland-1".into()));
        assert_eq!(named(Some("../.."), None), None);
        assert_eq!(named(None, None), None);
    }

    #[test]
    fn only_a_plain_file_is_read() {
        assert_eq!(read(Path::new("/dev/null")), None);
        assert_eq!(read(Path::new("/")), None);
    }
}
