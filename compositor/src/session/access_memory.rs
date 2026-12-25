//! The accessibility choices of quick settings' page (and of the control socket), kept for the next start in
//! `zohara/access.toml` under `XDG_STATE_HOME` (else `~/.local/state`), as the text size is (`text_size.rs`). Each choice
//! is kept with the settings file's value of the same setting at the time: while the settings file still says that value,
//! the choice holds. A changed settings file wins, and the choice for that setting is dropped, so that it does not come
//! back if the file is changed back. Only what was chosen is written: what a shortcut changed is not. The file is written
//! whole. A damaged or hostile file is ignored.

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{access::Switch, colour::Filter, magnify, state::State};

/// Largest file that is read; a bigger one is ignored.
const FILE_LEN: u64 = 1024;

/// The choices of the page: the switches, the animations, the magnifier's step and the colour filter's name.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct Picks {
    pub sticky_keys: bool,
    pub slow_keys: bool,
    pub bounce_keys: bool,
    pub mouse_keys: bool,
    pub locate_pointer: bool,
    pub shake_pointer: bool,
    pub animations: bool,
    pub magnifier: u8,
    pub colour_filter: String,
}

impl Default for Picks {
    fn default() -> Self {
        Self {
            sticky_keys: false,
            slow_keys: false,
            bounce_keys: false,
            mouse_keys: false,
            locate_pointer: false,
            shake_pointer: false,
            animations: true,
            magnifier: 0,
            colour_filter: Filter::Off.name().to_owned(),
        }
    }
}

/// What the file holds: the choices, and the settings' values they were made with.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(default)]
pub struct Kept {
    pub value: Picks,
    pub from: Picks,
}

/// The choices in use: each one the file's, unless the settings file now says something else than it did when the
/// choice was made. The step and the filter are read back with the same limits the shortcuts keep.
pub fn merge(settings: &Picks, kept: &Kept) -> Picks {
    macro_rules! pick {
        ($($field:ident),*) => {
            Picks { $($field: if settings.$field == kept.from.$field { kept.value.$field.clone() } else { settings.$field.clone() },)* }
        };
    }
    let mut picks = pick!(sticky_keys, slow_keys, bounce_keys, mouse_keys, locate_pointer, shake_pointer, animations, magnifier, colour_filter);
    picks.magnifier = picks.magnifier.min(magnify::STEPS);
    if Filter::named(&picks.colour_filter).is_none() {
        picks.colour_filter = Filter::Off.name().to_owned();
    }
    picks
}

/// One of the choices that are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Switch(Switch),
    Magnifier,
    Filter,
    Animations,
}

impl Picks {
    /// Takes over the one value `pick` names from `other`.
    fn take(&mut self, pick: Pick, other: &Picks) {
        match pick {
            Pick::Switch(Switch::StickyKeys) => self.sticky_keys = other.sticky_keys,
            Pick::Switch(Switch::SlowKeys) => self.slow_keys = other.slow_keys,
            Pick::Switch(Switch::BounceKeys) => self.bounce_keys = other.bounce_keys,
            Pick::Switch(Switch::MouseKeys) => self.mouse_keys = other.mouse_keys,
            Pick::Switch(Switch::LocatePointer) => self.locate_pointer = other.locate_pointer,
            Pick::Switch(Switch::ShakePointer) => self.shake_pointer = other.shake_pointer,
            Pick::Magnifier => self.magnifier = other.magnifier,
            Pick::Filter => self.colour_filter.clone_from(&other.colour_filter),
            Pick::Animations => self.animations = other.animations,
        }
    }
}

/// The file as it stands with these settings: a choice for a setting that has changed since gives way to it for good.
pub fn settle(settings: &Picks, kept: &Kept) -> Kept {
    Kept { value: merge(settings, kept), from: settings.clone() }
}

/// The file with one more choice: `pick`, as it is `now`. Without a file, nothing else counts as chosen.
pub fn noted(kept: Option<Kept>, pick: Pick, now: &Picks, settings: &Picks) -> Kept {
    let mut kept = kept.map_or_else(
        || Kept { value: settings.clone(), from: settings.clone() },
        |kept| settle(settings, &kept),
    );
    kept.value.take(pick, now);
    kept
}

/// The file's text for these choices, made with these settings.
pub fn encode(value: &Picks, from: &Picks) -> Result<String, String> {
    toml::to_string(&Kept { value: value.clone(), from: from.clone() }).map_err(|e| e.to_string())
}

/// The choices the file holds, if it reads. A file that does not read, or is too large, counts as none.
pub fn decode(text: &str) -> Option<Kept> {
    if text.len() as u64 > FILE_LEN {
        return None;
    }
    toml::from_str(text).ok()
}

/// Where the file is: under `XDG_STATE_HOME`, or else under `~/.local/state`. Relative paths are not used.
pub fn path_from(state: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let absolute = |p: &OsString| Some(PathBuf::from(p)).filter(|p| p.is_absolute());
    let dir = state.as_ref().and_then(absolute).or_else(|| home.as_ref().and_then(absolute).map(|h| h.join(".local/state")))?;
    Some(dir.join("zohara/access.toml"))
}

/// The file's path in this session, if there is a home directory.
pub fn path() -> Option<PathBuf> {
    path_from(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"))
}

/// The choices kept in `file`, read bounded.
pub fn read(file: &Path) -> Option<Kept> {
    let meta = fs::metadata(file).ok()?;
    if !meta.is_file() || meta.len() > FILE_LEN {
        return None;
    }
    decode(&fs::read_to_string(file).ok()?)
}

impl State {
    /// The settings file's own values for the choices: the file's choices are kept only while these are the same.
    pub fn settings_picks(&self) -> Picks {
        Picks {
            sticky_keys: self.config.accessibility.sticky_keys,
            slow_keys: self.config.accessibility.slow_keys,
            bounce_keys: self.config.accessibility.bounce_keys,
            mouse_keys: self.config.accessibility.mouse_keys,
            locate_pointer: self.config.accessibility.locate_pointer,
            shake_pointer: self.config.accessibility.shake_pointer,
            animations: self.config.appearance.animations != Some(false),
            magnifier: 0,
            colour_filter: self.config.accessibility.colour_filter.name().to_owned(),
        }
    }

    /// The choices as they are now.
    pub fn picks_now(&self) -> Picks {
        Picks {
            sticky_keys: self.access.sticky_keys,
            slow_keys: self.access.slow_keys,
            bounce_keys: self.access.bounce_keys,
            mouse_keys: self.access.mouse_keys,
            locate_pointer: self.access.locate_pointer,
            shake_pointer: self.access.shake_pointer,
            animations: self.animations_on(),
            magnifier: self.magnifier.level(),
            colour_filter: self.colour_filter.get().name().to_owned(),
        }
    }

    /// Called once the settings have been read: the choices kept for them are put in use.
    pub fn recall_access(&mut self) {
        if let Some(kept) = self.settle_access() {
            self.apply_picks(&kept.value);
        }
    }

    /// Called when the settings have changed (and at the start): choices for settings that say something new now are
    /// dropped from the file. Returns what it holds.
    pub fn settle_access(&self) -> Option<Kept> {
        let file = path()?;
        let kept = read(&file)?;
        let settled = settle(&self.settings_picks(), &kept);
        if settled != kept {
            write(&file, &settled);
        }
        Some(settled)
    }

    /// Puts the choices in use. The switches go through the same path as the control socket's.
    fn apply_picks(&mut self, picks: &Picks) {
        use crate::access::Switch;
        for (which, on) in [
            (Switch::StickyKeys, picks.sticky_keys),
            (Switch::SlowKeys, picks.slow_keys),
            (Switch::BounceKeys, picks.bounce_keys),
            (Switch::MouseKeys, picks.mouse_keys),
            (Switch::LocatePointer, picks.locate_pointer),
            (Switch::ShakePointer, picks.shake_pointer),
        ] {
            self.access.turn(which, Some(on));
        }
        self.access_switched();
        self.animations_hand = Some(picks.animations);
        self.colour_filter.set(Filter::named(&picks.colour_filter).unwrap_or_default());
        self.magnifier.set_level(picks.magnifier);
        if self.magnifier.on() {
            self.magnifier.follow(self.pointer_location);
        }
    }

    /// Keeps one choice as it is now, for the next start. Called after every change made from the page.
    pub fn remember_access(&self, pick: Pick) {
        let Some(file) = path() else {
            eprintln!("zohara-session: the accessibility choices are not kept: no home folder");
            return;
        };
        write(&file, &noted(read(&file), pick, &self.picks_now(), &self.settings_picks()));
    }
}

/// Puts the file in place whole, so that the next start never reads half of it.
fn write(file: &Path, kept: &Kept) {
    let written = encode(&kept.value, &kept.from).and_then(|text| {
        let new = file.with_extension("toml.new");
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        fs::write(&new, text).and_then(|()| fs::rename(&new, file)).map_err(|e| e.to_string())
    });
    if let Err(e) = written {
        eprintln!("zohara-session: the accessibility choices are not kept for the next start: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(value: Picks, from: Picks) -> Kept {
        Kept { value, from }
    }

    #[test]
    fn a_choice_holds_while_the_settings_say_what_they_said() {
        let from = Picks::default();
        let value = Picks { sticky_keys: true, magnifier: 3, colour_filter: "invert".into(), ..Picks::default() };
        let got = merge(&from, &kept(value.clone(), from.clone()));
        assert_eq!(got, value);
    }

    #[test]
    fn a_changed_setting_wins_over_the_choice_for_that_setting_only() {
        // the choice was made with both settings off; the settings file now turns sticky keys on and leaves slow keys off
        let from = Picks::default();
        let value = Picks { sticky_keys: false, slow_keys: true, ..Picks::default() };
        let settings = Picks { sticky_keys: true, slow_keys: false, ..Picks::default() };
        let got = merge(&settings, &kept(value, from));
        assert!(got.sticky_keys, "sticky keys changed in the settings: the settings win over the choice");
        assert!(got.slow_keys, "slow keys did not change in the settings: the choice holds");
    }

    #[test]
    fn a_choice_the_settings_overruled_does_not_come_back() {
        let off = Picks::default();
        let on = Picks { sticky_keys: true, ..Picks::default() };
        // chosen on while the file said off, then the file says on, then off again
        let chosen = kept(on.clone(), off.clone());
        let after = settle(&on, &chosen);
        assert_eq!(after, kept(on.clone(), on.clone()));
        assert!(!merge(&off, &after).sticky_keys, "the file changed back: it wins, not the old choice");
    }

    #[test]
    fn only_what_was_chosen_is_written() {
        let settings = Picks::default();
        // a shortcut left the magnifier at step 3 and the filter on; the person turns slow keys on
        let now = Picks { slow_keys: true, magnifier: 3, colour_filter: "invert".into(), ..Picks::default() };
        let first = noted(None, Pick::Switch(Switch::SlowKeys), &now, &settings);
        assert_eq!(first.value, Picks { slow_keys: true, ..Picks::default() });
        let second = noted(Some(first), Pick::Magnifier, &now, &settings);
        assert_eq!(second.value, Picks { slow_keys: true, magnifier: 3, ..Picks::default() });
        let third = noted(Some(second), Pick::Filter, &now, &settings);
        assert_eq!(third.value.colour_filter, "invert");
    }

    #[test]
    fn a_hostile_or_damaged_file_gives_no_choice() {
        assert_eq!(decode("this is not toml ["), None);
        assert_eq!(decode(&"x".repeat(2000)), None, "too large");
        assert_eq!(decode("[value]\nmagnifier = 300\n"), None, "a step that does not fit is refused");
        assert_eq!(decode("[value]\nsticky_keys = \"yes\"\n"), None);
        assert!(decode("[value]\nsticky_keys = true\n").is_some_and(|k| k.value.sticky_keys));
    }

    #[test]
    fn the_step_and_the_filter_are_kept_within_their_limits() {
        let from = Picks::default();
        let value = Picks { magnifier: 200, colour_filter: "sepia".into(), ..Picks::default() };
        let got = merge(&from, &kept(value, from.clone()));
        assert_eq!(got.magnifier, magnify::STEPS);
        assert_eq!(got.colour_filter, "off");
    }

    #[test]
    fn what_is_written_is_read_back() {
        let value = Picks { mouse_keys: true, animations: false, magnifier: 2, colour_filter: "grey".into(), ..Picks::default() };
        let from = Picks { animations: true, ..Picks::default() };
        let text = encode(&value, &from).unwrap();
        assert_eq!(decode(&text), Some(kept(value, from)));
    }

    #[test]
    fn the_file_is_in_the_state_folder_and_not_relative() {
        assert_eq!(path_from(Some("/s".into()), None), Some(PathBuf::from("/s/zohara/access.toml")));
        assert_eq!(path_from(None, Some("/h".into())), Some(PathBuf::from("/h/.local/state/zohara/access.toml")));
        assert_eq!(path_from(Some("relative".into()), None), None);
        assert_eq!(path_from(None, None), None);
    }
}
