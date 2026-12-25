//! What the screenshot card does with a picture. The file's name goes to each program as one argument; no shell reads it.
//! Each call may take a while: make it off the thread that draws.

use std::{
    fs::File,
    os::unix::fs::MetadataExt,
    path::Path,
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

/// The picture on the clipboard. `wl-copy` reads all of it and goes on serving it by itself, so it stays when the card
/// and the file are gone.
pub fn copy(path: &Path) -> bool {
    let Ok(file) = File::open(path) else { return false };
    run(Command::new("wl-copy").args(["--type", "image/png"]).stdin(Stdio::from(file)))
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
    fn only_a_plain_file_goes_to_the_trash() {
        assert!(!trash(&std::env::temp_dir()));
        assert!(!trash(Path::new("/nonexistent/Screenshot a.png")));
    }
}
