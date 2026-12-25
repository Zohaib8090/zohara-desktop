//! One text size for everything: `[appearance] text_scale` in the settings file (0.8 to 2.0; 1 when absent), or the slider
//! in quick settings. The compositor's own text (window titles, the window menu, the switcher, the overview) follows it at
//! once. Programs of the shell and GTK programs follow it through the GNOME key `text-scaling-factor`, which the shell sets
//! from the state file the compositor writes (see `control::sync_text_file`).
//!
//! The slider's choice is kept in `zohara/text-size.toml` under `XDG_STATE_HOME` (else `~/.local/state`), as the number of
//! desktops is kept: it holds while the settings file says the same, and a changed settings file wins. The file is written
//! whole. A damaged or hostile file is ignored.

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::state::State;

/// The smallest and largest text size, as a factor of the usual one.
pub const LEAST: f64 = 0.8;
pub const MOST: f64 = 2.0;
/// Largest file that is read; a bigger one is ignored.
const FILE_LEN: u64 = 1024;

/// Whether a factor is a text size that may be used.
pub fn usable(factor: f64) -> bool {
    factor.is_finite() && (LEAST..=MOST).contains(&factor)
}

/// The text size in use: the chosen one, else the settings', else the usual size.
pub fn in_use(chosen: Option<f64>, settings: Option<f64>) -> f64 {
    chosen.or(settings).unwrap_or(1.0)
}

/// The state file the shell reads: the size in use (two decimals), and `set` when a person chose it (in the settings or
/// the slider), `default` when nobody did.
pub fn state_text(factor: f64, set: bool) -> String {
    format!("{factor:.2}\n{}\n", if set { "set" } else { "default" })
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
#[serde(default)]
struct File {
    value: f64,
    /// The settings file's `text_scale` when this was chosen, and whether it had one.
    from_set: bool,
    from: f64,
}

/// The size kept by hand, if the file holds it for these settings. A file that does not read counts as none.
pub fn chosen_text(text: &str, settings: Option<f64>) -> Option<f64> {
    let file: File = toml::from_str(text).ok()?;
    let from = file.from_set.then_some(file.from);
    if from != settings {
        return None;
    }
    usable(file.value).then_some(file.value)
}

/// The file's text for a size chosen with these settings.
pub fn encode(value: f64, settings: Option<f64>) -> Result<String, String> {
    let file = File { value, from_set: settings.is_some(), from: settings.unwrap_or(0.0) };
    toml::to_string(&file).map_err(|e| e.to_string())
}

/// Where the file is: under `XDG_STATE_HOME`, or else under `~/.local/state`. Relative paths are not used.
pub fn path_from(state: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let absolute = |p: &OsString| Some(PathBuf::from(p)).filter(|p| p.is_absolute());
    let dir = state.as_ref().and_then(absolute).or_else(|| home.as_ref().and_then(absolute).map(|h| h.join(".local/state")))?;
    Some(dir.join("zohara/text-size.toml"))
}

/// The file's path in this session, if there is a home directory.
pub fn path() -> Option<PathBuf> {
    path_from(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"))
}

/// The size kept by hand for `settings`, if the file at `file` holds it.
pub fn chosen(file: &Path, settings: Option<f64>) -> Option<f64> {
    chosen_text(&read_bounded(file)?, settings)
}

/// Keeps the size for the next start. The file is put in place whole.
pub fn remember(file: &Path, value: f64, settings: Option<f64>) -> Result<(), String> {
    let text = encode(value, settings)?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let temporary = file.with_extension("toml.new");
    fs::write(&temporary, text).map_err(|e| e.to_string())?;
    fs::rename(&temporary, file).map_err(|e| e.to_string())
}

/// Takes the file away. A file that is not there is not an error.
pub fn forget(file: &Path) {
    let _ = fs::remove_file(file);
}

impl State {
    /// The size kept by hand for the settings in use, if the file holds one. Called once at the start.
    pub fn recall_text_size(&mut self) {
        let settings = self.config.appearance.text_scale;
        if let Some(file) = path() {
            if let Some(value) = chosen(&file, settings) {
                self.text_hand = Some((value, settings));
            }
        }
        self.apply_text_size();
    }

    /// The size of all text now, as a factor.
    pub fn text_size_in_use(&self) -> f64 {
        in_use(self.text_hand.map(|h| h.0), self.config.appearance.text_scale)
    }

    /// Whether a person chose the size: in the settings file or by the slider.
    pub fn text_size_set(&self) -> bool {
        self.text_hand.is_some() || self.config.appearance.text_scale.is_some()
    }

    /// The slider's choice: held until the settings file's size changes, and kept for the next start.
    pub fn choose_text_size(&mut self, factor: f64) {
        let settings = self.config.appearance.text_scale;
        self.text_hand = Some((factor, settings));
        match path() {
            Some(file) => {
                if let Err(e) = remember(&file, factor, settings) {
                    eprintln!("zohara-session: the text size is not kept for the next start: {e}");
                }
            }
            None => eprintln!("zohara-session: the text size is not kept for the next start: no home folder"),
        }
        self.apply_text_size();
    }

    /// Puts the size in use into the frames and the overview. A choice made with other settings is dropped: the settings
    /// file wins over a size chosen before it changed.
    pub fn apply_text_size(&mut self) {
        let settings = self.config.appearance.text_scale;
        if self.text_hand.is_some_and(|(_, from)| from != settings) {
            self.text_hand = None;
            if let Some(file) = path() {
                forget(&file);
            }
        }
        let factor = self.text_size_in_use();
        let before = self.frames.text;
        if self.frames.set_text_size(factor) {
            self.refit();
        }
        if factor != before {
            eprintln!("text: size {factor:.2}");
        }
        if factor != before && self.overview.is_some() {
            let mark = self.overview_mark();
            self.overview_relayout(None, None, mark);
        }
    }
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

    #[test]
    fn only_sizes_from_four_fifths_to_twice_are_used() {
        for (factor, ok) in [(0.8, true), (1.0, true), (1.25, true), (2.0, true), (0.79, false), (2.01, false), (f64::NAN, false), (f64::INFINITY, false)] {
            assert_eq!(usable(factor), ok, "{factor}");
        }
    }

    #[test]
    fn the_size_in_use_is_the_chosen_one_then_the_settings_then_one() {
        assert_eq!(in_use(Some(1.5), Some(1.2)), 1.5);
        assert_eq!(in_use(None, Some(1.2)), 1.2);
        assert_eq!(in_use(None, None), 1.0);
    }

    #[test]
    fn the_state_text_says_the_size_and_whether_a_person_set_it() {
        assert_eq!(state_text(1.25, true), "1.25\nset\n");
        assert_eq!(state_text(1.0, false), "1.00\ndefault\n");
    }

    #[test]
    fn what_was_chosen_comes_back_for_the_same_settings() {
        for settings in [None, Some(1.2)] {
            let text = encode(1.6, settings).unwrap();
            assert_eq!(chosen_text(&text, settings), Some(1.6), "{settings:?}");
        }
    }

    #[test]
    fn a_changed_settings_file_makes_the_choice_stale() {
        let text = encode(1.6, Some(1.2)).unwrap();
        assert_eq!(chosen_text(&text, Some(1.3)), None, "the settings value changed");
        assert_eq!(chosen_text(&text, None), None, "the settings value was taken away");
        let none = encode(1.6, None).unwrap();
        assert_eq!(chosen_text(&none, Some(1.2)), None, "the settings now have a value");
    }

    #[test]
    fn a_damaged_or_hostile_file_is_ignored() {
        assert_eq!(chosen_text("not toml [[[", None), None);
        assert_eq!(chosen_text("value = 9.0\nfrom_set = false\n", None), None);
        assert_eq!(chosen_text("value = nan\nfrom_set = false\n", None), None);
        assert_eq!(chosen_text("value = 1.5\n", Some(1.2)), None, "no record of the settings it was made from");
    }

    #[test]
    fn the_file_is_in_the_state_folder_and_not_relative() {
        assert_eq!(path_from(Some("/s".into()), None), Some(PathBuf::from("/s/zohara/text-size.toml")));
        assert_eq!(path_from(None, Some("/h".into())), Some(PathBuf::from("/h/.local/state/zohara/text-size.toml")));
        assert_eq!(path_from(Some("rel".into()), None), None);
    }

    #[test]
    fn a_file_on_disk_is_written_whole_and_read_back_or_forgotten() {
        let dir = std::env::temp_dir().join(format!("zohara-text-size-{}", std::process::id()));
        let file = dir.join("zohara/text-size.toml");
        remember(&file, 1.4, Some(1.1)).unwrap();
        assert_eq!(chosen(&file, Some(1.1)), Some(1.4));
        assert_eq!(chosen(&file, None), None);
        forget(&file);
        assert_eq!(chosen(&file, Some(1.1)), None);
        let _ = fs::remove_dir_all(&dir);
    }
}
