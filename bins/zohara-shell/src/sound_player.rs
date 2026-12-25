//! Plays a notification's sound through a program that is installed: `canberra-gtk-play` (a sound name or a file), else
//! `pw-play` or `paplay` (files only; a name is looked up in the freedesktop theme). With none of them installed nothing
//! plays. The program runs in the background and nothing waits for it.

use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use notifications::sound::{Cue, usable_file, valid_name};

/// Where the freedesktop sound theme keeps its stereo sounds.
const THEME_DIRS: [&str; 2] = [
    "/usr/share/sounds/freedesktop/stereo",
    "/usr/local/share/sounds/freedesktop/stereo",
];
const EXTENSIONS: [&str; 3] = ["oga", "ogg", "wav"];

/// Plays the cue on a thread of its own: looking for the file and the program, and waiting for the program to end, can
/// all take a while, and the shell waits for none of it.
pub fn play(cue: &Cue) {
    let cue = cue.clone();
    std::thread::spawn(move || match cue {
        Cue::Named(name) => play_named(&name),
        Cue::File { path, name } => match usable_file(&path) {
            Some(file) => play_file(&file),
            None => play_named(&name),
        },
    });
}

fn play_named(name: &str) {
    match program("canberra-gtk-play") {
        Some(canberra) => run(&canberra, &[OsStr::new("--id"), OsStr::new(name)]),
        None => {
            if let Some(file) = theme_file(name) {
                play_file(&file);
            }
        }
    }
}

fn play_file(file: &Path) {
    if let Some(canberra) = program("canberra-gtk-play") {
        return run(&canberra, &[OsStr::new("--file"), file.as_os_str()]);
    }
    for player in ["pw-play", "paplay"] {
        if let Some(player) = program(player) {
            return run(&player, &[file.as_os_str()]);
        }
    }
}

/// The file of a sound name in the freedesktop theme.
fn theme_file(name: &str) -> Option<PathBuf> {
    if !valid_name(name) {
        return None;
    }
    THEME_DIRS.iter().find_map(|dir| {
        EXTENSIONS
            .iter()
            .map(|ext| Path::new(dir).join(format!("{name}.{ext}")))
            .find(|path| path.is_file())
    })
}

/// The first program of this name on the search path that can be run.
fn program(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|p| {
            std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

/// Runs the program to its end, which also reaps it. A program that cannot start means silence.
fn run(program: &Path, args: &[&OsStr]) {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    shell_services::child_env::restore(&mut command);
    let _ = command.status();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_outside_the_theme_has_no_file() {
        assert_eq!(theme_file("../../etc/passwd"), None);
        assert_eq!(theme_file("no-such-sound-name-here"), None);
    }

    #[test]
    fn a_missing_program_is_not_found() {
        assert_eq!(program("zohara-no-such-program"), None);
    }
}
