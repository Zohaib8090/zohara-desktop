//! The screen layouts the person kept, remembered for each set of screens plugged. A layout is kept on the displays panel
//! (Super+P) when it is chosen and the question "Keep these screens?" is answered, or at once when it needed no question.
//! The file is `zohara/screens.toml` under `XDG_STATE_HOME` (else `~/.local/state`). A damaged or hostile file is ignored;
//! it is written whole (a temporary file, then a rename) and holds at most [`SETS`] sets, the newest first.

use std::{ffi::OsString, fs, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};

use serde::{Deserialize, Serialize};
use smithay::utils::Transform;

use crate::{
    config::usable_scale,
    screens::{self, Head, Rules, Wish},
};

/// How many sets of screens are remembered; the least recently kept goes first.
const SETS: usize = 8;
/// How many screens one set holds.
const SCREENS: usize = 16;
/// Longest name of a screen, its mirror or its mode text, in bytes.
const NAME_LEN: usize = 128;
/// Longest key of a set (the identities of its screens, joined).
const KEY_LEN: usize = SCREENS * (NAME_LEN + 1);
/// Largest file that is read; a bigger one is ignored.
const FILE_LEN: u64 = 64 * 1024;

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct File {
    set: Vec<Set>,
}

/// The layout of one set of screens, with the time it was last kept (seconds since 1970).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Set {
    key: String,
    used: u64,
    screen: Vec<Saved>,
    /// What `[screens]` asked of these screens when the layout was kept (only those it named), to see a later change.
    file: Vec<Saved>,
}

impl Default for Set {
    fn default() -> Self {
        Set { key: String::new(), used: 0, screen: Vec::new(), file: Vec::new() }
    }
}

/// What is kept of one screen: the same as its [`Wish`], with the names of the other screens as identities.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Saved {
    name: String,
    enabled: Option<bool>,
    /// `1920x1080` or `1920x1080@59.95`, as the settings file writes it.
    mode: Option<String>,
    position: Option<[i32; 2]>,
    scale: Option<f64>,
    rotate: Option<u32>,
    flipped: Option<bool>,
    mirror: Option<String>,
}

/// The identity of each plugged screen, in the order of `heads`: its make, model and serial when no other screen has the
/// same, else its connector name.
pub fn identities(heads: &[Head]) -> Vec<String> {
    heads
        .iter()
        .map(|h| match &h.alias {
            Some(alias) if heads.iter().filter(|o| o.alias.as_ref() == Some(alias)).count() == 1 => alias.chars().take(NAME_LEN).collect::<String>(),
            _ => h.name.chars().take(NAME_LEN).collect::<String>(),
        })
        .collect()
}

/// The key of the set of screens plugged: their identities, sorted and joined. Empty when none is plugged.
pub fn set_key(heads: &[Head]) -> String {
    let mut ids = identities(heads);
    ids.sort();
    ids.join("\n")
}

/// Where the file is: under `XDG_STATE_HOME`, or else under `~/.local/state`. Relative paths are not used.
pub fn path_from(state: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let absolute = |p: &OsString| Some(PathBuf::from(p)).filter(|p| p.is_absolute());
    let dir = state.as_ref().and_then(absolute).or_else(|| home.as_ref().and_then(absolute).map(|h| h.join(".local/state")))?;
    Some(dir.join("zohara/screens.toml"))
}

/// The file's path in this session, if there is a home directory.
pub fn path() -> Option<PathBuf> {
    path_from(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"))
}

/// Seconds since 1970, for the time a set was last kept.
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// What a text is when it is a name from the file or from the screen: short, and no control characters.
fn name_ok(text: &str) -> bool {
    !text.is_empty() && text.len() <= NAME_LEN && !text.chars().any(char::is_control)
}

fn valid_saved(s: &Saved) -> bool {
    name_ok(&s.name)
        && s.mirror.as_deref().is_none_or(name_ok)
        && s.mode.as_deref().is_none_or(|m| name_ok(m) && screens::parse_mode(m).is_some())
        && s.scale.is_none_or(usable_scale)
        && s.rotate.is_none_or(|r| screens::turn_of(r, s.flipped.unwrap_or(false)).is_some())
}

fn valid_set(set: &Set) -> bool {
    !set.key.is_empty() && set.key.len() <= KEY_LEN && set.screen.len() <= SCREENS && set.file.len() <= SCREENS && set.screen.iter().chain(&set.file).all(valid_saved)
}

/// The sets of a file's text, newest first. Anything damaged is left out, and everything of a file that is not TOML.
pub fn decode(text: &str) -> Vec<Set> {
    let Ok(file) = toml::from_str::<File>(text) else { return Vec::new() };
    let mut sets: Vec<Set> = Vec::new();
    for set in file.set {
        if valid_set(&set) && !sets.iter().any(|s| s.key == set.key) {
            sets.push(set);
        }
    }
    sets.sort_by(|a, b| b.used.cmp(&a.used));
    sets.truncate(SETS);
    sets
}

/// The file's text for `sets`.
pub fn encode(sets: &[Set]) -> Result<String, String> {
    toml::to_string(&File { set: sets.to_vec() }).map_err(|e| e.to_string())
}

/// `1920x1080` or `1920x1080@59.95`, the form of the settings file.
fn mode_text((width, height, rate): (i32, i32, Option<i32>)) -> String {
    match rate {
        Some(r) => format!("{width}x{height}@{}", f64::from(r) / 1000.0),
        None => format!("{width}x{height}"),
    }
}

/// How a turn is written in the file: its angle and whether the screen is flipped.
fn turn_parts(turn: Transform) -> (u32, bool) {
    match turn {
        Transform::Normal => (0, false),
        Transform::_90 => (90, false),
        Transform::_180 => (180, false),
        Transform::_270 => (270, false),
        Transform::Flipped => (0, true),
        Transform::Flipped90 => (90, true),
        Transform::Flipped180 => (180, true),
        Transform::Flipped270 => (270, true),
    }
}

/// What is kept of each plugged screen, in the order of `heads`. A mirror is written by the identity of the screen it shows.
pub fn saved_screens(heads: &[Head], rules: &Rules) -> Vec<Saved> {
    let ids = identities(heads);
    let index_of = |name: &str| heads.iter().position(|h| h.name == name || h.alias.as_deref() == Some(name));
    heads
        .iter()
        .zip(&ids)
        .map(|(head, id)| {
            let wish = screens::wish_for(rules, head).cloned().unwrap_or_default();
            let (rotate, flipped) = match wish.turn {
                Some(turn) => {
                    let (r, f) = turn_parts(turn);
                    (Some(r), Some(f))
                }
                None => (None, None),
            };
            Saved {
                name: id.clone(),
                enabled: wish.enabled,
                mode: wish.mode.map(mode_text),
                position: wish.position.map(|(x, y)| [x, y]),
                scale: wish.scale.filter(|s| usable_scale(*s)),
                rotate,
                flipped,
                mirror: wish.mirror.as_deref().and_then(index_of).map(|i| ids[i].clone()),
            }
        })
        .collect()
}

/// What the settings file asks of the plugged screens, only for those it says something about.
fn asked_by_file(heads: &[Head], file: &Rules) -> Vec<Saved> {
    let mut saved = saved_screens(heads, file);
    saved.retain(|s| *s != Saved { name: s.name.clone(), ..Saved::default() });
    saved
}

/// The wishes of the set with `key`, for the screens plugged now. A screen that is not plugged is left out, and so is one
/// whose entry in the settings file (`file`) has changed since the layout was kept: the file wins for it. `None` when
/// nothing is left. Whether the result lights a screen is for the caller to check.
pub fn recall(sets: &[Set], heads: &[Head], key: &str, file: &Rules) -> Option<Rules> {
    let set = sets.iter().find(|s| s.key == key)?;
    let ids = identities(heads);
    let asked = asked_by_file(heads, file);
    let mut rules = Rules::new();
    for saved in &set.screen {
        let Some(i) = ids.iter().position(|id| *id == saved.name) else { continue };
        if asked.iter().find(|s| s.name == saved.name) != set.file.iter().find(|s| s.name == saved.name) {
            continue;
        }
        let mirror = saved.mirror.as_ref().and_then(|m| ids.iter().position(|id| id == m)).map(|j| heads[j].name.clone());
        let wish = Wish {
            enabled: saved.enabled,
            mode: saved.mode.as_deref().and_then(screens::parse_mode),
            position: saved.position.map(|[x, y]| (x, y)),
            scale: saved.scale.filter(|s| usable_scale(*s)),
            turn: saved.rotate.and_then(|r| screens::turn_of(r, saved.flipped.unwrap_or(false))),
            mirror,
        };
        rules.insert(ids[i].clone(), wish);
    }
    (!rules.is_empty()).then_some(rules)
}

/// The file's text with the set of `heads` replaced by `rules`, as the newest set. Other sets are kept, up to [`SETS`].
pub fn remember_text(text: &str, heads: &[Head], rules: &Rules, file: &Rules, now: u64) -> Result<String, String> {
    let key = set_key(heads);
    if key.is_empty() || heads.len() > SCREENS {
        return Err("no screens to remember".into());
    }
    let mut sets = decode(text);
    sets.retain(|s| s.key != key);
    sets.insert(0, Set { key, used: now, screen: saved_screens(heads, rules), file: asked_by_file(heads, file) });
    sets.truncate(SETS);
    encode(&sets)
}

/// The layout remembered for the set plugged now, if the file holds one. A file that cannot be read counts as none.
pub fn remembered(heads: &[Head], settings: &Rules, file: &Path) -> Option<Rules> {
    let text = read_bounded(file)?;
    recall(&decode(&text), heads, &set_key(heads), settings)
}

/// Keeps `rules` for the set plugged now. The file is put in place whole.
pub fn remember(file: &Path, heads: &[Head], rules: &Rules, settings: &Rules, now: u64) -> Result<(), String> {
    let text = read_bounded(file).unwrap_or_default();
    let new = remember_text(&text, heads, rules, settings, now)?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let temporary = file.with_extension("toml.new");
    fs::write(&temporary, new).map_err(|e| e.to_string())?;
    fs::rename(&temporary, file).map_err(|e| e.to_string())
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
    use crate::screens::ModeInfo;

    fn head(name: &str, alias: Option<&str>) -> Head {
        Head { name: name.into(), modes: vec![ModeInfo { width: 1920, height: 1080, refresh: 60_000 }], preferred: 0, alias: alias.map(Into::into), dpi: None, dpi_scale: 1.0 }
    }

    fn wish(enabled: bool) -> Wish {
        Wish { enabled: Some(enabled), ..Default::default() }
    }

    #[test]
    fn a_screen_is_known_by_its_alias_unless_two_share_it() {
        let heads = [head("HDMI-A-1", Some("DEL Dell U2719D 123")), head("DP-1", Some("DEL Dell U2719D 123")), head("eDP-1", None), head("DP-2", Some("AUO 1234"))];
        assert_eq!(identities(&heads), ["HDMI-A-1", "DP-1", "eDP-1", "AUO 1234"]);
        let heads = [head("DP-3", Some("AUO 1234")), head("eDP-1", None)];
        assert_eq!(identities(&heads), ["AUO 1234", "eDP-1"]);
    }

    #[test]
    fn the_key_does_not_depend_on_the_order_screens_were_plugged() {
        let a = [head("DP-1", Some("AUO 1")), head("eDP-1", None)];
        let b = [head("eDP-1", None), head("DP-1", Some("AUO 1"))];
        assert_eq!(set_key(&a), set_key(&b));
        assert_eq!(set_key(&[]), "");
    }

    #[test]
    fn a_path_needs_an_absolute_directory() {
        assert_eq!(path_from(Some("/x/state".into()), Some("/home/a".into())), Some(PathBuf::from("/x/state/zohara/screens.toml")));
        assert_eq!(path_from(Some("rel".into()), Some("/home/a".into())), Some(PathBuf::from("/home/a/.local/state/zohara/screens.toml")));
        assert_eq!(path_from(None, None), None);
    }

    #[test]
    fn a_kept_layout_comes_back_for_the_same_screens_in_any_order() {
        let heads = [head("DP-1", Some("AUO 1")), head("eDP-1", None)];
        let mut rules = Rules::new();
        rules.insert("AUO 1".into(), Wish { enabled: Some(true), mode: Some((1280, 720, Some(59_950))), position: Some((-1280, 0)), scale: Some(1.5), turn: Some(Transform::_90), ..Default::default() });
        rules.insert("eDP-1".into(), wish(false));
        let text = remember_text("", &heads, &rules, &Rules::new(), 100).unwrap();
        let back = recall(&decode(&text), &[head("eDP-1", None), head("DP-7", Some("AUO 1"))], &set_key(&heads), &Rules::new()).unwrap();
        assert_eq!(back.get("AUO 1"), rules.get("AUO 1"));
        assert_eq!(back.get("eDP-1"), rules.get("eDP-1"));
    }

    #[test]
    fn a_mirror_is_kept_by_the_identity_of_its_source() {
        let heads = [head("DP-1", Some("AUO 1")), head("HDMI-A-1", None)];
        let mut rules = Rules::new();
        rules.insert("DP-1".into(), wish(true));
        rules.insert("HDMI-A-1".into(), Wish { enabled: Some(true), mirror: Some("DP-1".into()), ..Default::default() });
        let text = remember_text("", &heads, &rules, &Rules::new(), 1).unwrap();
        let back = recall(&decode(&text), &heads, &set_key(&heads), &Rules::new()).unwrap();
        assert_eq!(back["HDMI-A-1"].mirror.as_deref(), Some("DP-1"));
        assert!(text.contains("mirror = \"AUO 1\""), "{text}");
    }

    #[test]
    fn a_turn_is_kept_as_its_angle_and_flip() {
        let heads = [head("DP-1", None)];
        let mut rules = Rules::new();
        rules.insert("DP-1".into(), Wish { enabled: Some(true), turn: Some(Transform::Flipped270), ..Default::default() });
        let back = recall(&decode(&remember_text("", &heads, &rules, &Rules::new(), 1).unwrap()), &heads, &set_key(&heads), &Rules::new()).unwrap();
        assert_eq!(back["DP-1"].turn, Some(Transform::Flipped270));
    }

    #[test]
    fn a_damaged_or_hostile_file_is_ignored() {
        assert!(decode("this is not = toml [[").is_empty());
        assert!(decode("").is_empty());
        let long = "x".repeat(NAME_LEN + 1);
        let hostile = format!("[[set]]\nkey = \"DP-1\"\nused = 5\n[[set.screen]]\nname = \"{long}\"\nenabled = true\n");
        assert!(decode(&hostile).is_empty(), "a name too long");
        let control = "[[set]]\nkey = \"DP-1\"\nused = 5\n[[set.screen]]\nname = \"DP\\u0007-1\"\n";
        assert!(decode(control).is_empty(), "a control character");
        let bad_mode = "[[set]]\nkey = \"DP-1\"\nused = 5\n[[set.screen]]\nname = \"DP-1\"\nmode = \"big\"\n";
        assert!(decode(bad_mode).is_empty());
        let good = "[[set]]\nkey = \"DP-1\"\nused = 5\n[[set.screen]]\nname = \"DP-1\"\nmode = \"1920x1080@60\"\nenabled = true\n";
        assert_eq!(decode(good).len(), 1);
    }

    #[test]
    fn a_set_too_big_is_left_out_and_the_rest_kept() {
        let many: String = (0..SCREENS + 1).map(|i| format!("[[set.screen]]\nname = \"S{i}\"\n")).collect();
        let text = format!("[[set]]\nkey = \"big\"\nused = 9\n{many}[[set]]\nkey = \"DP-1\"\nused = 1\n[[set.screen]]\nname = \"DP-1\"\n");
        let sets = decode(&text);
        assert_eq!(sets.iter().map(|s| s.key.as_str()).collect::<Vec<_>>(), ["DP-1"]);
    }

    #[test]
    fn only_the_newest_sets_are_kept() {
        let mut text = String::new();
        for i in 0..SETS + 4 {
            let heads = [head(&format!("DP-{i}"), None)];
            let mut rules = Rules::new();
            rules.insert(format!("DP-{i}"), wish(true));
            text = remember_text(&text, &heads, &rules, &Rules::new(), i as u64).unwrap();
        }
        let sets = decode(&text);
        assert_eq!(sets.len(), SETS);
        assert_eq!(sets[0].used, (SETS + 3) as u64, "the newest first");
    }

    #[test]
    fn a_set_with_no_screens_is_not_remembered() {
        assert!(remember_text("", &[], &Rules::new(), &Rules::new(), 1).is_err());
    }

    #[test]
    fn a_set_not_plugged_is_not_recalled() {
        let heads = [head("DP-1", None)];
        let mut rules = Rules::new();
        rules.insert("DP-1".into(), wish(true));
        let sets = decode(&remember_text("", &heads, &rules, &Rules::new(), 1).unwrap());
        assert!(recall(&sets, &[head("HDMI-A-1", None)], &set_key(&heads), &Rules::new()).is_none());
    }

    #[test]
    fn a_changed_entry_of_the_settings_file_wins_over_the_memory() {
        let heads = [head("DP-1", None), head("eDP-1", None)];
        let mut file = Rules::new();
        file.insert("eDP-1".into(), wish(true));
        let mut kept = Rules::new();
        kept.insert("DP-1".into(), wish(true));
        kept.insert("eDP-1".into(), wish(false));
        let sets = decode(&remember_text("", &heads, &kept, &file, 1).unwrap());
        let key = set_key(&heads);
        // the file says what it said then: the memory holds
        assert_eq!(recall(&sets, &heads, &key, &file).unwrap()["eDP-1"].enabled, Some(false));
        // the file changed for that screen: it is left to the file, the other is still recalled
        file.insert("eDP-1".into(), Wish { enabled: Some(true), scale: Some(2.0), ..Default::default() });
        let back = recall(&sets, &heads, &key, &file).unwrap();
        assert!(!back.contains_key("eDP-1") && back.contains_key("DP-1"), "{back:?}");
        // and so is an entry taken out of the file
        assert!(!recall(&sets, &heads, &key, &Rules::new()).unwrap().contains_key("eDP-1"));
    }
}
