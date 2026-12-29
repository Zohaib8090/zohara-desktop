//! How often each program was started from the Start menu: an id, a count and when it was last started a line, kept on
//! this computer only and used to order search results and "Recommended". What was typed is never kept.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// No more of the file than this is read.
const MOST_BYTES: u64 = 64 * 1024;
/// No more programs than this are remembered; the least used give way.
const MOST_PROGRAMS: usize = 500;
const MOST_ID: usize = 200;
/// For "Recommended" a count is worth half as much for every week since the program was last started.
const HALF_LIFE: f64 = 7.0 * 24.0 * 3600.0;

/// `$XDG_STATE_HOME/zohara/<name>`, else under `~/.local/state`.
pub(crate) fn state_path(name: &str) -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))?;
    Some(state.join("zohara").join(name))
}

/// Where the record is kept.
pub fn default_path() -> Option<PathBuf> {
    state_path("app-use.tsv")
}

pub(crate) fn usable(id: &str) -> bool {
    !id.is_empty() && id.len() <= MOST_ID && !id.chars().any(char::is_control)
}

/// One program of the record.
struct Start {
    id: String,
    count: u32,
    /// Seconds since 1970; 0 where the line says nothing (a record written before this was kept).
    last: u64,
}

impl Start {
    fn worth(&self, now: u64) -> f64 {
        f64::from(self.count) * 0.5_f64.powf(now.saturating_sub(self.last) as f64 / HALF_LIFE)
    }
}

/// The lines of the record that are an id, a tab and a number, with or without the time of the last start.
fn read(path: &Path) -> Vec<Start> {
    let mut bytes = Vec::new();
    // only a plain file: something else put there must not stall the menu
    let plain = fs::symlink_metadata(path).is_ok_and(|m| m.is_file());
    if !plain || fs::File::open(path).and_then(|f| f.take(MOST_BYTES).read_to_end(&mut bytes)).is_err() {
        return Vec::new();
    }
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(|line| {
            let (id, rest) = line.split_once('\t')?;
            let mut rest = rest.split('\t');
            let count = rest.next()?.parse().ok()?;
            let last = rest.next().and_then(|t| t.parse().ok()).unwrap_or(0);
            Some(Start { id: id.to_owned(), count, last }).filter(|s| usable(&s.id))
        })
        .take(MOST_PROGRAMS)
        .collect()
}

/// The count of each program; empty when there is no record.
pub fn load(path: &Path) -> HashMap<String, u32> {
    read(path).into_iter().map(|s| (s.id, s.count)).collect()
}

/// The programs for "Recommended", the one used most and lately first.
pub fn ranked(path: &Path) -> Vec<String> {
    ranked_at(path, now())
}

fn ranked_at(path: &Path, now: u64) -> Vec<String> {
    let mut all = read(path);
    all.sort_by(|a, b| b.worth(now).total_cmp(&a.worth(now)).then(b.count.cmp(&a.count)).then_with(|| a.id.cmp(&b.id)));
    all.into_iter().map(|s| s.id).collect()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Counts one more start of `id`.
pub fn bump(path: &Path, id: &str) -> io::Result<()> {
    bump_at(path, id, now())
}

fn bump_at(path: &Path, id: &str, now: u64) -> io::Result<()> {
    if !usable(id) {
        return Ok(());
    }
    let mut kept = read(path);
    // a clock that ran ahead must not keep a program first for ever
    for start in &mut kept {
        start.last = start.last.min(now);
    }
    match kept.iter_mut().find(|s| s.id == id) {
        Some(start) => {
            start.count = start.count.saturating_add(1);
            start.last = now;
        }
        None => kept.push(Start { id: id.to_owned(), count: 1, last: now }),
    }
    // the one just started stays whatever its count
    kept.sort_by(|a, b| (b.id == id).cmp(&(a.id == id)).then(b.count.cmp(&a.count)).then_with(|| a.id.cmp(&b.id)));
    let mut text = String::new();
    for start in kept.iter().take(MOST_PROGRAMS) {
        let line = format!("{}\t{}\t{}\n", start.id, start.count, start.last);
        if text.len() + line.len() > MOST_BYTES as usize {
            break;
        }
        text.push_str(&line);
    }
    save(path, &text)
}

/// Written beside the file and renamed over it, readable by this user only.
pub(crate) fn save(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension(format!("tmp{}", std::process::id()));
    let _ = fs::remove_file(&temp);
    let mut file = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&temp)?;
    file.write_all(text.as_bytes())?;
    fs::rename(&temp, path)
}

/// Forgets everything.
pub fn clear(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn place(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zohara-use-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir.join("sub/app-use.tsv")
    }

    #[test]
    fn counts_are_kept_and_forgotten() {
        let path = place("round");
        assert!(load(&path).is_empty(), "no folder yet");
        for id in ["a.desktop", "b", "a.desktop"] {
            bump(&path, id).unwrap();
        }
        assert_eq!(load(&path), HashMap::from([("a.desktop".to_owned(), 2), ("b".to_owned(), 1)]));
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        clear(&path).unwrap();
        assert!(!path.exists() && load(&path).is_empty());
        clear(&path).unwrap();
    }

    #[test]
    fn junk_is_left_out_and_counts_stop_at_the_top() {
        let path = place("junk");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, format!("no tab\nx\tmany\n\t3\ngood\t{}\na\tb\t2\n{}\t1\n", u32::MAX, "i".repeat(300))).unwrap();
        assert_eq!(load(&path), HashMap::from([("good".to_owned(), u32::MAX)]));
        bump(&path, "good").unwrap();
        assert_eq!(load(&path)["good"], u32::MAX);
        bump(&path, "bad\tid").unwrap();
        bump(&path, "bad\nid").unwrap();
        assert_eq!(load(&path).len(), 1);
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(load(&path).is_empty(), "not a plain file");
    }

    #[test]
    fn what_was_used_lately_is_recommended_first_and_an_older_record_still_counts() {
        const DAY: u64 = 24 * 3600;
        const NOW: u64 = 1_800_000_000;
        let path = place("ranked");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        // two columns, as written before the time was kept
        fs::write(&path, "seldom\t2\nmuch\t9\n").unwrap();
        assert_eq!(load(&path), HashMap::from([("seldom".to_owned(), 2), ("much".to_owned(), 9)]));
        assert_eq!(ranked_at(&path, NOW), ["much", "seldom"], "by the count where no time is known");
        for _ in 0..5 {
            bump_at(&path, "old", NOW).unwrap();
        }
        bump_at(&path, "new", NOW + 28 * DAY).unwrap();
        assert_eq!(ranked_at(&path, NOW + 28 * DAY), ["new", "old", "much", "seldom"]);
        assert_eq!(load(&path)["much"], 9, "the others keep their counts");
    }

    #[test]
    fn a_clock_that_ran_ahead_does_not_keep_a_program_first() {
        let path = place("ahead");
        bump_at(&path, "ahead", 4_000_000_000).unwrap();
        bump_at(&path, "now", 1_800_000_000).unwrap();
        bump_at(&path, "now", 1_800_000_000).unwrap();
        assert_eq!(ranked_at(&path, 1_800_000_000), ["now", "ahead"]);
    }

    #[test]
    fn the_record_stays_small() {
        let path = place("cap");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let many: String = (0..800).map(|i| format!("p{i}\t{}\n", i + 2)).collect();
        fs::write(&path, many).unwrap();
        bump(&path, "new").unwrap();
        let uses = load(&path);
        assert_eq!(uses.len(), MOST_PROGRAMS);
        assert_eq!(uses["new"], 1, "the one just started stays");
        assert!(fs::metadata(&path).unwrap().len() <= MOST_BYTES);
    }
}
