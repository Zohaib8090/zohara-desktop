//! The number of desktops and their names as the person changed them by hand (the overview's plus, cross and names), kept
//! in `zohara/desktops.toml` under `XDG_STATE_HOME` (else `~/.local/state`). The settings file is never written. The file
//! also holds the `[desktops]` settings it was made from, and is used only while those are the settings read: a changed
//! settings file wins. A damaged or hostile file is ignored; it is written whole (a temporary file, then a rename).

use std::{ffi::OsString, fs, path::{Path, PathBuf}};

use serde::{Deserialize, Serialize};

use crate::{config, desktops};

/// Largest file that is read; a bigger one is ignored.
const FILE_LEN: u64 = 16 * 1024;

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
#[serde(default)]
struct File {
    count: usize,
    names: Vec<String>,
    /// The settings file's `count` and `names` when this was written.
    from_count: usize,
    from_names: Vec<String>,
}

/// The number and names kept by hand, if the file holds them for these settings. A file that does not read counts as none.
pub fn chosen_text(text: &str, settings: &config::Desktops) -> Option<(usize, Vec<String>)> {
    let file: File = toml::from_str(text).ok()?;
    if file.from_count != settings.count || file.from_names != settings.names {
        return None;
    }
    if !(1..=desktops::MOST).contains(&file.count) {
        return None;
    }
    Some((file.count, desktops::clean_names(&file.names)))
}

/// The file's text for `count` desktops with these names, made from `settings`.
pub fn encode(count: usize, names: &[String], settings: &config::Desktops) -> Result<String, String> {
    let file = File {
        count,
        names: desktops::clean_names(names),
        from_count: settings.count,
        from_names: settings.names.clone(),
    };
    toml::to_string(&file).map_err(|e| e.to_string())
}

/// Where the file is: under `XDG_STATE_HOME`, or else under `~/.local/state`. Relative paths are not used.
pub fn path_from(state: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let absolute = |p: &OsString| Some(PathBuf::from(p)).filter(|p| p.is_absolute());
    let dir = state.as_ref().and_then(absolute).or_else(|| home.as_ref().and_then(absolute).map(|h| h.join(".local/state")))?;
    Some(dir.join("zohara/desktops.toml"))
}

/// The file's path in this session, if there is a home directory.
pub fn path() -> Option<PathBuf> {
    path_from(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"))
}

/// The number and names kept by hand for `settings`, if the file at `file` holds them.
pub fn chosen(file: &Path, settings: &config::Desktops) -> Option<(usize, Vec<String>)> {
    chosen_text(&read_bounded(file)?, settings)
}

/// Keeps the number and names for the next start. The file is put in place whole.
pub fn remember(file: &Path, count: usize, names: &[String], settings: &config::Desktops) -> Result<(), String> {
    let text = encode(count, names, settings)?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let temporary = file.with_extension("toml.new");
    fs::write(&temporary, text).map_err(|e| e.to_string())?;
    fs::rename(&temporary, file).map_err(|e| e.to_string())
}

/// Takes the file away: its settings are no longer the ones read. A file that is not there is not an error.
pub fn forget(file: &Path) {
    let _ = fs::remove_file(file);
}

/// The file's text, when it is a plain file of a sensible size.
fn read_bounded(file: &Path) -> Option<String> {
    let meta = fs::metadata(file).ok()?;
    if !meta.is_file() || meta.len() > FILE_LEN {
        return None;
    }
    fs::read_to_string(file).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(count: usize, names: &[&str]) -> config::Desktops {
        config::Desktops { count, names: names.iter().map(|s| s.to_string()).collect(), dynamic: false, switch_style: Default::default(), overview_strip: Default::default(), cube_side_panel: true }
    }

    #[test]
    fn what_was_chosen_comes_back_for_the_same_settings() {
        let s = settings(4, &["Mail"]);
        let text = encode(6, &["Mail".into(), "Work".into()], &s).unwrap();
        assert_eq!(chosen_text(&text, &s), Some((6, vec!["Mail".to_owned(), "Work".to_owned()])));
    }

    #[test]
    fn other_settings_make_the_file_stale() {
        let text = encode(6, &["Work".into()], &settings(4, &[])).unwrap();
        assert_eq!(chosen_text(&text, &settings(5, &[])), None, "the count in the settings changed");
        assert_eq!(chosen_text(&text, &settings(4, &["x"])), None, "a name in the settings changed");
    }

    #[test]
    fn a_damaged_or_hostile_file_is_ignored() {
        let s = settings(4, &[]);
        assert_eq!(chosen_text("not toml [[[", &s), None);
        assert_eq!(chosen_text("count = 0\nfrom_count = 4\n", &s), None);
        assert_eq!(chosen_text("count = 99\nfrom_count = 4\n", &s), None);
        // names are cleaned again, and cut to the most there are
        let text = "count = 2\nnames = [\"a\\u0007b\", \"\"]\nfrom_count = 4\nfrom_names = []\n";
        assert_eq!(chosen_text(text, &s), Some((2, vec!["ab".to_owned(), String::new()])));
    }

    #[test]
    fn the_file_is_in_the_state_folder_and_not_relative() {
        assert_eq!(path_from(Some("/s".into()), None), Some(PathBuf::from("/s/zohara/desktops.toml")));
        assert_eq!(path_from(None, Some("/h".into())), Some(PathBuf::from("/h/.local/state/zohara/desktops.toml")));
        assert_eq!(path_from(Some("rel".into()), None), None);
    }
}
