//! What the screenshot card does with a picture. The file's name goes to each program as one argument; no shell reads it.
//! Each call may take a while: make it off the thread that draws.

use std::{
    fs::File,
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use shell_model::screenshot::Written;

use crate::child_env;

/// Whether the file at `path` is still the one that was written: a plain file, not a link, the same number, size and
/// time. Copy, Open, Delete and the small picture leave anything else alone.
pub fn unchanged(path: &Path, written: &Written) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| {
        m.is_file() && (m.dev(), m.ino(), m.len(), m.mtime()) == (written.disk, written.number, written.size, written.changed)
    })
}

fn run(command: &mut Command) -> bool {
    child_env::restore(command);
    command.stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

/// The words in the picture, as `tesseract` reads them (English; the picture does not leave the computer). Empty when it
/// sees none, `None` when it could not be run.
pub fn read_text(path: &Path) -> Option<String> {
    let mut command = Command::new("tesseract");
    crate::child_env::restore(&mut command);
    let out = command.arg(path).args(["stdout", "-l", "eng"]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| tidy(&String::from_utf8_lossy(&out.stdout)))
}

/// What `tesseract` wrote, without the spaces at the line ends, the empty lines around it and its page break.
fn tidy(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(|l| l.trim_matches(['\x0c', ' ', '\t', '\r'])).collect();
    lines.join("\n").trim().to_owned()
}

/// The picture on the clipboard. `wl-copy` reads all of it and goes on serving it by itself, so it stays when the card
/// and the file are gone.
pub fn copy(path: &Path) -> bool {
    let Ok(file) = File::open(path) else { return false };
    run(Command::new("wl-copy").args(["--type", "image/png"]).stdin(Stdio::from(file)))
}

/// Text on the clipboard: the colour picker's.
pub fn copy_text(text: &str) -> bool {
    copy_bytes("text/plain;charset=utf-8", text.as_bytes())
}

/// The picture's bytes on the clipboard, for a picture that is in the editor and not yet a file. Bounded by the caller.
pub fn copy_png(bytes: &[u8]) -> bool {
    copy_bytes("image/png", bytes)
}

fn copy_bytes(kind: &str, bytes: &[u8]) -> bool {
    let mut command = Command::new("wl-copy");
    command.args(["--type", kind]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    child_env::restore(&mut command);
    let Ok(mut child) = command.spawn() else { return false };
    let wrote = child.stdin.take().is_some_and(|mut stdin| {
        use std::io::Write;
        stdin.write_all(bytes).is_ok()
    });
    wrote && child.wait().is_ok_and(|s| s.success())
}

/// Writes `bytes` over the file the screenshot wrote, only while it is still that file. The new picture is written whole
/// beside it first and then takes its name, so a full disk or a stop half way leaves the old one. `None`: nothing was
/// changed.
pub fn write_over(path: &Path, written: &Written, bytes: &[u8]) -> Option<Written> {
    let dir = path.parent()?;
    let mode = std::fs::symlink_metadata(path).ok()?.permissions().mode() & 0o777;
    let temporary = dir.join(format!(".zohara-edit-{}.tmp", std::process::id()));
    let _ = std::fs::remove_file(&temporary);
    let done = new_file(&temporary, bytes, mode).is_ok() && unchanged(path, written) && std::fs::rename(&temporary, path).is_ok();
    if !done {
        let _ = std::fs::remove_file(&temporary);
        return None;
    }
    written_of(path)
}

/// The most "(edited N)" names tried.
const MOST_COPIES: u32 = 100;

/// Writes `bytes` as a new picture beside `path`: the same name with " (edited)" added, numbered when that is taken. No
/// file or link that is there is ever written into, and the new one is no more open than the picture it came from.
/// `None` when none could be made.
pub fn write_beside(path: &Path, bytes: &[u8]) -> Option<PathBuf> {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Screenshot".into());
    // a name longer than a file system takes is cut at a whole letter
    let stem: String = stem.char_indices().take_while(|(at, c)| at + c.len_utf8() <= 200).map(|(_, c)| c).collect();
    let dir = path.parent()?;
    let mode = std::fs::symlink_metadata(path).map_or(0o600, |m| m.permissions().mode() & 0o777);
    for number in 1..MOST_COPIES {
        let name = if number == 1 { format!("{stem} (edited).png") } else { format!("{stem} (edited {number}).png") };
        let candidate = dir.join(name);
        match new_file(&candidate, bytes, mode) {
            Ok(()) => return Some(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return None,
        }
    }
    None
}

/// A file that was not there, written whole; one half written is taken away.
fn new_file(path: &Path, bytes: &[u8], mode: u32) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(mode).open(path)?;
    let done = file.write_all(bytes).and_then(|()| file.sync_all());
    if done.is_err() {
        let _ = std::fs::remove_file(path);
    }
    done
}

/// What the file is now, as `unchanged` compares it: for the file the editor has just written.
pub fn written_of(path: &Path) -> Option<Written> {
    let m = std::fs::symlink_metadata(path).ok().filter(|m| m.is_file())?;
    Some(Written { disk: m.dev(), number: m.ino(), size: m.len(), changed: m.mtime() })
}

/// How long an opener is waited for. Some stay as long as the viewer they started: still running then counts as opened.
const OPENER: Duration = Duration::from_secs(5);

pub fn open(path: &Path) -> bool {
    let mut command = Command::new("xdg-open");
    command.arg(path).stdin(Stdio::null());
    started(&mut command, OPENER)
}

/// Starts a program and says whether it failed within `wait`; one still running is waited for elsewhere.
fn started(command: &mut Command, wait: Duration) -> bool {
    child_env::restore(command);
    let Ok(mut child) = command.stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return false };
    let until = Instant::now() + wait;
    while Instant::now() < until {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return false,
        }
    }
    std::thread::spawn(move || child.wait());
    true
}

/// The file manager shows the file picked out; one that cannot is given the folder.
pub fn show_in_folder(path: &Path, uri: &str) -> bool {
    let shown = run(Command::new("busctl")
        .args(["--user", "--timeout=5", "--", "call", "org.freedesktop.FileManager1", "/org/freedesktop/FileManager1"])
        .args(["org.freedesktop.FileManager1", "ShowItems", "ass", "1", uri, ""])
        .stdin(Stdio::null()));
    shown || path.parent().is_some_and(open)
}

/// To the trash, never erased: where there is no trash (some other disks) it fails and the file stays.
pub fn trash(path: &Path) -> bool {
    // a picture is a plain file: a folder or a link that has such a name is left alone
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) && run(Command::new("gio").args(["trash", "--"]).arg(path).stdin(Stdio::null()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_read_from_a_picture_are_tidied() {
        assert_eq!(super::tidy("\n  Window ONE \n\nsecond  line\t\n\x0c"), "Window ONE\n\nsecond  line");
        assert_eq!(super::tidy(" \n\x0c"), "");
    }

    #[test]
    fn an_opener_that_fails_is_told_and_one_that_stays_counts_as_opened() {
        let _program = crate::system::PROGRAM_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let wait = Duration::from_secs(5);
        assert!(started(&mut Command::new("true"), wait));
        assert!(!started(&mut Command::new("false"), wait));
        assert!(!started(&mut Command::new("zohara-no-such-program"), wait));
        let mut stays = Command::new("sleep");
        stays.arg("2");
        assert!(started(&mut stays, Duration::from_millis(100)));
    }

    #[test]
    fn a_file_that_took_the_pictures_name_is_not_the_picture() {
        let dir = std::env::temp_dir().join(format!("zohara-written-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Screenshot a.png");
        std::fs::write(&path, "picture").unwrap();
        let m = std::fs::metadata(&path).unwrap();
        let written = Written { disk: m.dev(), number: m.ino(), size: m.len(), changed: m.mtime() };
        assert!(unchanged(&path, &written));
        // moved away and a link to it in its place: the same file behind it, but not a file
        let away = dir.join("away");
        std::fs::rename(&path, &away).unwrap();
        std::os::unix::fs::symlink(&away, &path).unwrap();
        assert!(!unchanged(&path, &written));
        // another file of another size
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&path, "something else").unwrap();
        assert!(!unchanged(&path, &written));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_editor_writes_whole_files_and_never_into_another() {
        let dir = std::env::temp_dir().join(format!("zohara-write-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Screenshot a.png");
        std::fs::write(&path, "picture").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let written = written_of(&path).unwrap();
        // a new name beside it, and the next when that is taken, also by a link to somewhere else
        assert_eq!(write_beside(&path, b"one"), Some(dir.join("Screenshot a (edited).png")));
        let copy = std::fs::metadata(dir.join("Screenshot a (edited).png")).unwrap();
        assert_eq!(copy.permissions().mode() & 0o077, 0, "a private picture stays private");
        std::os::unix::fs::symlink(dir.join("away"), dir.join("Screenshot a (edited 2).png")).unwrap();
        assert_eq!(write_beside(&path, b"two"), Some(dir.join("Screenshot a (edited 3).png")));
        assert!(!dir.join("away").exists(), "nothing was written through the link");
        for n in 4..MOST_COPIES {
            std::fs::write(dir.join(format!("Screenshot a (edited {n}).png")), "x").unwrap();
        }
        assert_eq!(write_beside(&path, b"full"), None, "no file is written over when every name is taken");
        // over it: the new bytes, the same permissions, no temporary file left
        let now = write_over(&path, &written, b"edited picture").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"edited picture");
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(unchanged(&path, &now));
        // the old identity no longer writes
        assert_eq!(write_over(&path, &written, b"late"), None);
        assert_eq!(std::fs::read(&path).unwrap(), b"edited picture");
        assert!(!std::fs::read_dir(&dir).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_a_plain_file_goes_to_the_trash() {
        assert!(!trash(&std::env::temp_dir()));
        assert!(!trash(Path::new("/nonexistent/Screenshot a.png")));
    }
}
