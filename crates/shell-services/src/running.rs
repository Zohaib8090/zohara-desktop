//! The person's own running programs, for `kill name` in the Start menu. Only processes of this user are listed, and
//! never the ones the session stands on. A program is asked to end (`SIGTERM`), so it may still save and close.

use std::collections::{BTreeMap, HashSet};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::Command;

/// Fewer letters than this match nothing: one letter would name almost everything.
const SHORTEST: usize = 2;

/// Ending one of these would take the desktop, the sound or the session with it. Matched from the start of the name.
const KEPT: [&str; 10] = [
    "systemd",
    "(sd-pam)",
    "dbus-",
    "zohara-composit",
    "zohara-shell",
    "zohara-session",
    "Xwayland",
    "pipewire",
    "wireplumber",
    "sshd",
];

/// Processes of one name.
#[derive(Debug, PartialEq, Eq)]
pub struct Program {
    pub name: String,
    pub pids: Vec<u32>,
}

/// `comm` is cut at 15 bytes by the kernel; the first word of the command line gives the whole name when it agrees.
fn full_name(comm: &str, cmdline: &[u8]) -> String {
    let first = cmdline.split(|b| *b == 0).next().unwrap_or_default();
    let first = String::from_utf8_lossy(first);
    let base = first.rsplit('/').next().unwrap_or_default();
    if base.starts_with(comm) && !base.contains(' ') { base.to_owned() } else { comm.to_owned() }
}

fn parent(proc: &Path, pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(proc.join(pid.to_string()).join("stat")).ok()?;
    // the name stands in brackets and may hold anything, so count from the last bracket
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

/// The programs under `proc` whose name holds `wanted`, those starting with it first.
fn matching_in(proc: &Path, wanted: &str, uid: u32, own: u32) -> Vec<Program> {
    let wanted = wanted.trim().to_lowercase();
    if wanted.chars().count() < SHORTEST {
        return Vec::new();
    }
    // this process and what started it
    let mut above = HashSet::new();
    let mut at = Some(own);
    while let Some(pid) = at.filter(|pid| *pid > 1) {
        if !above.insert(pid) {
            break;
        }
        at = parent(proc, pid);
    }
    let mut found: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for entry in std::fs::read_dir(proc).into_iter().flatten().flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        if above.contains(&pid) || entry.metadata().map_or(true, |m| m.uid() != uid) {
            continue;
        }
        let dir = entry.path();
        let (Ok(comm), Ok(cmdline)) = (std::fs::read_to_string(dir.join("comm")), std::fs::read(dir.join("cmdline")))
        else {
            continue;
        };
        // kernel threads and processes that already ended have no command line
        if cmdline.is_empty() {
            continue;
        }
        let name = full_name(comm.trim_end_matches('\n'), &cmdline);
        if KEPT.iter().any(|kept| name.starts_with(kept)) || !name.to_lowercase().contains(&wanted) {
            continue;
        }
        found.entry(name).or_default().push(pid);
    }
    let mut programs: Vec<Program> = found
        .into_iter()
        .map(|(name, mut pids)| {
            pids.sort_unstable();
            Program { name, pids }
        })
        .collect();
    programs.sort_by_key(|p| !p.name.to_lowercase().starts_with(&wanted));
    programs
}

/// The person's programs whose name holds `wanted`.
pub fn matching(wanted: &str) -> Vec<Program> {
    let Ok(own) = std::fs::metadata("/proc/self") else { return Vec::new() };
    matching_in(Path::new("/proc"), wanted, own.uid(), std::process::id())
}

/// Asks every process of the program named exactly `name` to end. They are looked up again now, so that a number that
/// was given to another process since the list was drawn is not signalled.
pub fn end(name: &str) -> std::io::Result<()> {
    let pids: Vec<String> = matching(name)
        .into_iter()
        .filter(|p| p.name == name)
        .flat_map(|p| p.pids)
        .map(|pid| pid.to_string())
        .collect();
    if pids.is_empty() {
        return Ok(());
    }
    let status = Command::new("kill").arg("--").args(&pids).status()?;
    if status.success() { Ok(()) } else { Err(std::io::Error::other(format!("kill: {status}"))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(proc: &Path, pid: u32, comm: &str, cmdline: &str, ppid: u32) {
        let dir = proc.join(pid.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("comm"), format!("{comm}\n")).unwrap();
        std::fs::write(dir.join("cmdline"), cmdline.replace(' ', "\0")).unwrap();
        std::fs::write(dir.join("stat"), format!("{pid} ({comm}) S {ppid} 0 0")).unwrap();
    }

    #[test]
    fn processes_are_grouped_by_name_and_the_session_is_left_out() {
        let proc = std::env::temp_dir().join(format!("zohara-running-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&proc);
        process(&proc, 10, "firefox", "/usr/lib/firefox/firefox", 1);
        process(&proc, 11, "firefox", "/usr/lib/firefox/firefox -contentproc", 10);
        process(&proc, 12, "gnome-text-edit", "/usr/bin/gnome-text-editor x", 1);
        process(&proc, 13, "zohara-composit", "/usr/bin/zohara-compositor", 1);
        process(&proc, 14, "kworker/0:1", "", 2);
        process(&proc, 15, "waterfox", "waterfox", 1);
        // the one asking, and its own starter
        process(&proc, 20, "firewrapper", "firewrapper", 1);
        process(&proc, 21, "fire-asker", "fire-asker", 20);
        let uid = std::fs::metadata(&proc).unwrap().uid();
        let names = |wanted: &str| {
            matching_in(&proc, wanted, uid, 21).into_iter().map(|p| (p.name, p.pids)).collect::<Vec<_>>()
        };
        assert_eq!(names("FIRE"), [("firefox".to_owned(), vec![10, 11])]);
        // those that start with the letters come first
        assert_eq!(names("fox"), [("firefox".to_owned(), vec![10, 11]), ("waterfox".to_owned(), vec![15])]);
        assert_eq!(names("text-editor"), [("gnome-text-editor".to_owned(), vec![12])]);
        assert!(names("zohara").is_empty());
        assert!(names("kworker").is_empty());
        assert!(names("f").is_empty());
        assert!(matching_in(&proc, "firefox", uid + 1, 21).is_empty(), "another user's processes");
        std::fs::remove_dir_all(&proc).unwrap();
    }
}
