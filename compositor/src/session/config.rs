//! The person's settings: `~/.config/zohara/compositor.toml`. Read at the start and again whenever the file changes. A
//! file with a mistake is reported and the settings in use stay.
//!
//! ```toml
//! [display]
//! scale = 1.25                   # 1 to 3, in steps of 0.25
//!
//! [appearance]
//! wallpaper = "/home/me/Pictures/sea.jpg"
//!
//! [keyboard]
//! layout = "us,ur"               # xkb layouts
//! variant = ""
//! options = "grp:alt_shift_toggle"
//! repeat_rate = 25               # per second
//! repeat_delay = 200             # milliseconds
//!
//! [touchpad]
//! tap = true
//! natural_scroll = false
//! speed = 0.0                    # -1 (slow) to 1 (fast)
//!
//! [mouse]
//! natural_scroll = false
//! speed = 0.0
//!
//! [power]
//! screen_off_after = 600         # seconds; 0 never
//!
//! [programs]
//! terminal = "foot"
//!
//! [shortcuts]                    # replaces the usual keys of that action
//! terminal = "Super+T"
//! close = ["Alt+F4", "Super+W"]
//! ```

use std::{collections::BTreeMap, path::PathBuf, time::SystemTime};

use serde::Deserialize;
use smithay::input::keyboard::{Keysym, ModifiersState, xkb};

/// More than any hand-written settings file needs.
const MOST_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Terminal,
    Close,
    Maximise,
    Lower,
    Minimise,
    Fullscreen,
    NextWindow,
    Screenshot,
    SnapLeft,
    SnapRight,
    Lock,
}

impl Action {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "terminal" => Self::Terminal,
            "close" => Self::Close,
            "maximise" => Self::Maximise,
            "lower" => Self::Lower,
            "minimise" => Self::Minimise,
            "fullscreen" => Self::Fullscreen,
            "next-window" => Self::NextWindow,
            "screenshot" => Self::Screenshot,
            "snap-left" => Self::SnapLeft,
            "snap-right" => Self::SnapRight,
            "lock" => Self::Lock,
            _ => return None,
        })
    }
}

const USUAL: &[(Action, &str)] = &[
    (Action::Terminal, "Super+Return"),
    (Action::Close, "Alt+F4"),
    (Action::Close, "Super+Q"),
    (Action::Maximise, "Super+Up"),
    (Action::Lower, "Super+Down"),
    (Action::Minimise, "Super+M"),
    (Action::Fullscreen, "Super+F"),
    (Action::NextWindow, "Alt+Tab"),
    (Action::NextWindow, "Super+Tab"),
    (Action::NextWindow, "Alt+Shift+Tab"),
    (Action::NextWindow, "Super+Shift+Tab"),
    (Action::Screenshot, "Print"),
    (Action::SnapLeft, "Super+Left"),
    (Action::SnapRight, "Super+Right"),
    (Action::Lock, "Super+L"),
];

/// A key with the modifiers that go with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chord {
    ctrl: bool,
    alt: bool,
    shift: bool,
    logo: bool,
    key: Keysym,
}

impl Chord {
    fn parse(text: &str) -> Result<Self, String> {
        let mut chord = Chord { ctrl: false, alt: false, shift: false, logo: false, key: Keysym::NoSymbol };
        let mut parts = text.split('+').map(str::trim).peekable();
        while let Some(part) = parts.next() {
            if parts.peek().is_some() {
                match part.to_ascii_lowercase().as_str() {
                    "ctrl" | "control" => chord.ctrl = true,
                    "alt" => chord.alt = true,
                    "shift" => chord.shift = true,
                    "super" | "meta" | "win" => chord.logo = true,
                    _ => return Err(format!("\"{part}\" in \"{text}\" is not Ctrl, Alt, Shift or Super")),
                }
            } else {
                // letters are written either way round; they are matched without Shift
                let name = if part.chars().count() == 1 { part.to_ascii_lowercase() } else { part.to_string() };
                let mut key = xkb::keysym_from_name(&name, xkb::KEYSYM_NO_FLAGS);
                if key == Keysym::NoSymbol {
                    key = xkb::keysym_from_name(&name, xkb::KEYSYM_CASE_INSENSITIVE);
                }
                if key == Keysym::NoSymbol {
                    return Err(format!("\"{part}\" in \"{text}\" is not the name of a key"));
                }
                chord.key = key;
            }
        }
        // a plain letter or digit as a shortcut would take that character away from every program
        let types_text = chord.key.key_char().is_some_and(|c| !c.is_control());
        if types_text && !(chord.ctrl || chord.alt || chord.logo) {
            return Err(format!("\"{text}\" needs Ctrl, Alt or Super, or programs could not type it"));
        }
        Ok(chord)
    }

    pub fn matches(&self, mods: &ModifiersState, key: Keysym) -> bool {
        self.key == key && self.ctrl == mods.ctrl && self.alt == mods.alt && self.shift == mods.shift && self.logo == mods.logo
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Display {
    /// Not set: the size chosen elsewhere (`ZOHARA_DEFAULT_SCALE`), else 1.
    pub scale: Option<Number>,
}

/// A number written with or without a decimal point.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Number {
    Whole(i64),
    Part(f64),
}

impl Number {
    pub fn value(self) -> f64 {
        match self {
            Number::Whole(n) => n as f64,
            Number::Part(n) => n,
        }
    }
}

/// A size of everything the screen can be shown at: 1 to 3 in quarters.
pub fn usable_scale(scale: f64) -> bool {
    (1.0..=3.0).contains(&scale) && (scale * 4.0).fract() == 0.0
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Appearance {
    /// A PNG or JPEG file, or a Plasma wallpaper folder. Empty or not set: `ZOHARA_WALLPAPER`.
    pub wallpaper: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Keyboard {
    pub layout: String,
    pub variant: String,
    pub options: String,
    pub repeat_rate: i32,
    pub repeat_delay: i32,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self { layout: String::new(), variant: String::new(), options: String::new(), repeat_rate: 25, repeat_delay: 200 }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Pointing {
    /// A tap counts as a click (touchpads).
    pub tap: bool,
    pub natural_scroll: bool,
    pub speed: f64,
}

impl Default for Pointing {
    fn default() -> Self {
        Self { tap: true, natural_scroll: false, speed: 0.0 }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Power {
    /// Seconds without a key, movement or touch before the screens go off. 0: never.
    pub screen_off_after: u64,
}

impl Default for Power {
    fn default() -> Self {
        Self { screen_off_after: 600 }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Programs {
    pub terminal: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum Keys {
    One(String),
    Several(Vec<String>),
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct File {
    display: Display,
    appearance: Appearance,
    keyboard: Keyboard,
    touchpad: Pointing,
    mouse: Pointing,
    programs: Programs,
    power: Power,
    shortcuts: BTreeMap<String, Keys>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub display: Display,
    pub appearance: Appearance,
    pub keyboard: Keyboard,
    pub touchpad: Pointing,
    pub mouse: Pointing,
    pub programs: Programs,
    pub power: Power,
    pub shortcuts: Vec<(Chord, Action)>,
}

impl Default for Config {
    fn default() -> Self {
        Self::from_text("").expect("the built-in settings are valid")
    }
}

impl Config {
    pub fn from_text(text: &str) -> Result<Self, String> {
        let file: File = toml::from_str(text).map_err(|e| e.to_string())?;
        if file.display.scale.is_some_and(|s| !usable_scale(s.value())) {
            return Err("display.scale must be 1 to 3 in steps of 0.25".into());
        }
        if !(0..=100).contains(&file.keyboard.repeat_rate) || !(100..=2000).contains(&file.keyboard.repeat_delay) {
            return Err("keyboard.repeat_rate must be 0 to 100 and repeat_delay 100 to 2000".into());
        }
        for (name, p) in [("touchpad", &file.touchpad), ("mouse", &file.mouse)] {
            if !(-1.0..=1.0).contains(&p.speed) {
                return Err(format!("{name}.speed must be between -1 and 1"));
            }
        }
        let off = file.power.screen_off_after;
        if off != 0 && !(5..=86_400).contains(&off) {
            return Err("power.screen_off_after must be 0 (never) or 5 to 86400 seconds".into());
        }
        let mut chosen = Vec::new();
        for (name, keys) in &file.shortcuts {
            let action = Action::named(name).ok_or_else(|| format!("there is no action called \"{name}\""))?;
            let keys = match keys {
                Keys::One(k) => std::slice::from_ref(k),
                Keys::Several(k) => k.as_slice(),
            };
            for k in keys {
                chosen.push((Chord::parse(k)?, action));
            }
        }
        // the person's keys come first; the usual ones stay for the actions they did not mention
        let mut shortcuts = chosen;
        for (action, keys) in USUAL {
            let chord = Chord::parse(keys)?;
            let replaced = file.shortcuts.keys().any(|n| Action::named(n) == Some(*action));
            if !replaced && !shortcuts.iter().any(|(c, _)| *c == chord) {
                shortcuts.push((chord, *action));
            }
        }
        Ok(Self {
            display: file.display,
            appearance: file.appearance,
            keyboard: file.keyboard,
            touchpad: file.touchpad,
            mouse: file.mouse,
            programs: file.programs,
            power: file.power,
            shortcuts,
        })
    }

    pub fn action_for(&self, mods: &ModifiersState, key: Keysym) -> Option<Action> {
        self.shortcuts.iter().find(|(c, _)| c.matches(mods, key)).map(|(_, a)| *a)
    }
}

/// Watches the settings file.
pub struct Source {
    path: Option<PathBuf>,
    seen: Option<(SystemTime, u64)>,
}

impl Source {
    pub fn new() -> Self {
        let dir = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
        // "never looked" differs from "no file", so the first look always reports
        Self { path: dir.map(|d| d.join("zohara/compositor.toml")), seen: Some((SystemTime::UNIX_EPOCH, u64::MAX)) }
    }

    /// The new settings when the file changed since the last look: `Ok(None)` when nothing changed.
    pub fn changed(&mut self) -> Result<Option<Config>, String> {
        let Some(path) = &self.path else { return Ok(None) };
        let now = std::fs::metadata(path)
            .ok()
            .filter(std::fs::Metadata::is_file)
            .map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()));
        if now == self.seen {
            return Ok(None);
        }
        self.seen = now;
        let Some((_, length)) = now else {
            // the file was removed (or never there): the built-in settings
            return Ok(Some(Config::default()));
        };
        if length > MOST_BYTES {
            return Err(format!("{} is too big to be a settings file", path.display()));
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Config::from_text(&text).map(Some).map_err(|e| format!("{}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mods(ctrl: bool, alt: bool, shift: bool, logo: bool) -> ModifiersState {
        ModifiersState { ctrl, alt, shift, logo, ..Default::default() }
    }

    #[test]
    fn usual_keys_without_a_file() {
        let c = Config::default();
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::Return), Some(Action::Terminal));
        assert_eq!(c.action_for(&mods(false, true, false, false), Keysym::F4), Some(Action::Close));
        assert_eq!(c.action_for(&mods(false, true, true, false), Keysym::Tab), Some(Action::NextWindow));
        assert_eq!(c.action_for(&mods(false, false, false, false), Keysym::Print), Some(Action::Screenshot));
        assert_eq!(c.action_for(&mods(false, false, false, false), Keysym::q), None);
    }

    #[test]
    fn a_chosen_key_replaces_the_usual_ones_of_that_action_only() {
        let c = Config::from_text("[shortcuts]\nterminal = \"Super+T\"\nclose = [\"Super+W\", \"Ctrl+Alt+K\"]\n").unwrap();
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::t), Some(Action::Terminal));
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::Return), None);
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::q), None);
        assert_eq!(c.action_for(&mods(true, true, false, false), Keysym::k), Some(Action::Close));
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::m), Some(Action::Minimise));
    }

    #[test]
    fn a_chosen_key_wins_over_a_usual_one() {
        let c = Config::from_text("[shortcuts]\nterminal = \"Super+M\"\n").unwrap();
        assert_eq!(c.action_for(&mods(false, false, false, true), Keysym::m), Some(Action::Terminal));
    }

    #[test]
    fn sizes_in_quarters() {
        for good in ["1", "2", "1.25", "1.5", "1.75", "2.0", "3"] {
            let c = Config::from_text(&format!("[display]\nscale = {good}\n")).unwrap();
            assert_eq!(c.display.scale.unwrap().value(), good.parse::<f64>().unwrap());
        }
        assert_eq!(Config::default().display.scale, None);
    }

    #[test]
    fn mistakes_are_refused_with_a_reason() {
        for bad in [
            "[display]\nscale = 0\n",
            "[display]\nscale = 1.1\n",
            "[display]\nscale = 3.25\n",
            "[display]\nscale = \"2\"\n",
            "[keyboard]\nrepeat_delay = 1\n",
            "[mouse]\nspeed = 3.0\n",
            "[shortcuts]\nfly = \"Super+F\"\n",
            "[shortcuts]\nclose = \"Hyper+F\"\n",
            "[shortcuts]\nclose = \"Super+Nothing\"\n",
            "[shortcuts]\nclose = \"q\"\n",
            "[shortcuts]\nclose = \"Shift+q\"\n",
            "[display]\nscail = 2\n",
            "[power]\nscreen_off_after = 1\n",
            "not toml [",
        ] {
            assert!(Config::from_text(bad).is_err(), "accepted: {bad}");
        }
    }
}
