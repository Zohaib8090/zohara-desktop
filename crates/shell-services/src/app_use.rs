//! How often each program was started from the Start menu: an id and a count a line, kept on this computer only and
//! used to order search results. What was typed is never kept.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// No more of the file than this is read.
const MOST_BYTES: u64 = 64 * 1024;
/// No more programs than this are remembered; the least used give way.
const MOST_PROGRAMS: usize = 500;
const MOST_ID: usize = 200;

/// `$XDG_STATE_HOME/zohara/app-use.tsv`, else under `~/.local/state`.
pub fn default_path() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))?;
    Some(state.join("zohara/app-use.tsv"))
}

fn usable(id: &str) -> bool {
    !id.is_empty() && id.len() <= MOST_ID && !id.chars().any(char::is_control)
}

/// The record; empty when there is none. Lines that are not an id, a tab and a number are left out.
pub fn load(path: &Path) -> HashMap<String, u32> {
    let mut bytes = Vec::new();
    // only a plain file: something else put there must not stall the menu
    let plain = fs::symlink_metadata(path).is_ok_and(|m| m.is_file());
    if !plain || fs::File::open(path).and_then(|f| f.take(MOST_BYTES).read_to_end(&mut bytes)).is_err() {
        return HashMap::new();
    }
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(|line| {
            let (id, count) = line.split_once('\t')?;
            Some((id.to_owned(), count.parse().ok()?)).filter(|_| usable(id))
        })
        .take(MOST_PROGRAMS)
        .collect()
}

/// Counts one more start of `id`.
pub fn bump(path: &Path, id: &str) -> io::Result<()> {
    if !usable(id) {
        return Ok(());
    }
    let mut uses = load(path);
    let count = uses.entry(id.to_owned()).or_insert(0);
    *count = count.saturating_add(1);
    let mut kept: Vec<(String, u32)> = uses.into_iter().collect();
    // the one just started stays whatever its count
    kept.sort_by(|a, b| (b.0 == id).cmp(&(a.0 == id)).then(b.1.cmp(&a.1)).then(a.0.cmp(&b.0)));
    let mut text = String::new();
    for (id, count) in kept.iter().take(MOST_PROGRAMS) {
        let line = format!("{id}\t{count}\n");
        if text.len() + line.len() > MOST_BYTES as usize {
            break;
        }
        text.push_str(&line);
    }
    save(path, &text)
}

/// Written beside the file and renamed over it, readable by this user only.
fn save(path: &Path, text: &str) -> io::Result<()> {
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
