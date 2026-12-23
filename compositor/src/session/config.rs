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
//! suspend_after = 0              # on mains; seconds, 0 never
//! suspend_after_on_battery = 900
//! suspend_on_lid_close = true
//!
//! [programs]
//! terminal = "foot"
//!
//! [screens."HDMI-A-1"]           # one screen; each entry may be left out
//! enabled = true
//! mode = "1920x1080@60"
//! position = [1920, 0]
//! scale = 1.25
//!
//! [window_rules]                 # how a program's new windows start, by its app_id
//! "org.kde.dolphin" = "maximised"    # or "left", "right"
//!
//! [shortcuts]                    # replaces the usual keys of that action
//! terminal = "Super+T"
//! close = ["Alt+F4", "Super+W"]
//! ```

use std::{collections::BTreeMap, path::PathBuf, time::SystemTime};

use serde::Deserialize;
use smithay::input::keyboard::{Keysym, ModifiersState, xkb};

use crate::screens::{Rules, Wish, parse_mode};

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
    ScreenshotArea,
    SnapLeft,
    SnapRight,
    Lock,
    WindowMenu,
    ShowDesktop,
    ScreenLeft,
    ScreenRight,
    DesktopLeft,
    DesktopRight,
    /// Counted from 0.
    Desktop(u8),
    /// The focused window goes there and the screens stay.
    ToDesktop(u8),
    CarryLeft,
    CarryRight,
    VolumeUp,
    VolumeDown,
    VolumeMute,
    MicMute,
    BrightnessUp,
    BrightnessDown,
}

impl Action {
    /// The sound and screen-light keys: they change nothing that can be read, so they work on the lock screen too.
    pub fn works_locked(self) -> bool {
        self.media().is_some()
    }

    /// What `zohara-shell --media` is told for this action.
    pub fn media(self) -> Option<&'static str> {
        Some(match self {
            Self::VolumeUp => "volume-up",
            Self::VolumeDown => "volume-down",
            Self::VolumeMute => "volume-mute",
            Self::MicMute => "mic-mute",
            Self::BrightnessUp => "brightness-up",
            Self::BrightnessDown => "brightness-down",
            _ => return None,
        })
    }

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
            "screenshot-area" => Self::ScreenshotArea,
            "snap-left" => Self::SnapLeft,
            "snap-right" => Self::SnapRight,
            "lock" => Self::Lock,
            "window-menu" => Self::WindowMenu,
            "show-desktop" => Self::ShowDesktop,
            "screen-left" => Self::ScreenLeft,
            "screen-right" => Self::ScreenRight,
            "desktop-left" => Self::DesktopLeft,
            "desktop-right" => Self::DesktopRight,
            "desktop-1" => Self::Desktop(0),
            "desktop-2" => Self::Desktop(1),
            "desktop-3" => Self::Desktop(2),
            "desktop-4" => Self::Desktop(3),
            "to-desktop-1" => Self::ToDesktop(0),
            "to-desktop-2" => Self::ToDesktop(1),
            "to-desktop-3" => Self::ToDesktop(2),
            "to-desktop-4" => Self::ToDesktop(3),
            "carry-left" => Self::CarryLeft,
            "carry-right" => Self::CarryRight,
            "volume-up" => Self::VolumeUp,
            "volume-down" => Self::VolumeDown,
            "volume-mute" => Self::VolumeMute,
            "mic-mute" => Self::MicMute,
            "brightness-up" => Self::BrightnessUp,
            "brightness-down" => Self::BrightnessDown,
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
    (Action::ScreenshotArea, "Super+Shift+S"),
    (Action::SnapLeft, "Super+Left"),
    (Action::SnapRight, "Super+Right"),
    (Action::Lock, "Super+L"),
    (Action::WindowMenu, "Alt+Space"),
    (Action::ShowDesktop, "Super+D"),
    (Action::ScreenLeft, "Super+Shift+Left"),
    (Action::ScreenRight, "Super+Shift+Right"),
    (Action::DesktopLeft, "Super+Ctrl+Left"),
    (Action::DesktopRight, "Super+Ctrl+Right"),
    (Action::Desktop(0), "Super+1"),
    (Action::Desktop(1), "Super+2"),
    (Action::Desktop(2), "Super+3"),
    (Action::Desktop(3), "Super+4"),
    (Action::ToDesktop(0), "Super+Shift+1"),
    (Action::ToDesktop(1), "Super+Shift+2"),
    (Action::ToDesktop(2), "Super+Shift+3"),
    (Action::ToDesktop(3), "Super+Shift+4"),
    (Action::CarryLeft, "Super+Ctrl+Shift+Left"),
    (Action::CarryRight, "Super+Ctrl+Shift+Right"),
    (Action::VolumeUp, "XF86AudioRaiseVolume"),
    (Action::VolumeDown, "XF86AudioLowerVolume"),
    (Action::VolumeMute, "XF86AudioMute"),
    (Action::MicMute, "XF86AudioMicMute"),
    (Action::BrightnessUp, "XF86MonBrightnessUp"),
    (Action::BrightnessDown, "XF86MonBrightnessDown"),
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
    /// Windows and menus fade and move as they come and go. Not set: yes.
    pub animations: Option<bool>,
    /// How round the corners of framed windows are, in points; 0 is square. Not set: 8.
    pub corner_radius: Option<u8>,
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
    /// Seconds without input before the machine suspends, on mains and on battery. 0: never.
    pub suspend_after: u64,
    pub suspend_after_on_battery: u64,
    /// Suspend when the lid closes (not with a second screen). `logind`'s own lid setting acts as well.
    pub suspend_on_lid_close: bool,
}

impl Default for Power {
    fn default() -> Self {
        Self { screen_off_after: 600, suspend_after: 0, suspend_after_on_battery: 900, suspend_on_lid_close: true }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Programs {
    pub terminal: Option<String>,
}

/// One screen, by its name (`HDMI-A-1`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct ScreenEntry {
    enabled: Option<bool>,
    mode: Option<String>,
    position: Option<[i32; 2]>,
    scale: Option<Number>,
}

/// How the new windows of a program start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Start {
    Maximised,
    Left,
    Right,
}

/// More screens or rules than anyone has.
const MOST_SCREENS: usize = 16;
const MOST_RULES: usize = 64;

fn plain_name(name: &str, longest: usize) -> bool {
    !name.is_empty() && name.len() <= longest && !name.chars().any(char::is_control)
}

fn screen_rules(entries: &BTreeMap<String, ScreenEntry>) -> Result<Rules, String> {
    if entries.len() > MOST_SCREENS {
        return Err(format!("at most {MOST_SCREENS} screens can be listed"));
    }
    let mut rules = Rules::new();
    for (name, e) in entries {
        if !plain_name(name, 64) {
            return Err("a screen's name is empty, too long or odd".into());
        }
        let mode = match &e.mode {
            Some(text) => Some(parse_mode(text).ok_or_else(|| format!("screens.{name}.mode: \"{text}\" is not like 1920x1080 or 1920x1080@60"))?),
            None => None,
        };
        let scale = e.scale.map(Number::value);
        if scale.is_some_and(|s| !usable_scale(s)) {
            return Err(format!("screens.{name}.scale must be 1 to 3 in steps of 0.25"));
        }
        if e.position.is_some_and(|p| p.iter().any(|v| v.unsigned_abs() > 32_767)) {
            return Err(format!("screens.{name}.position is too far away"));
        }
        rules.insert(name.clone(), Wish { enabled: e.enabled, mode, position: e.position.map(|[x, y]| (x, y)), scale });
    }
    Ok(rules)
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
    screens: BTreeMap<String, ScreenEntry>,
    window_rules: BTreeMap<String, Start>,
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
    pub screens: Rules,
    /// Exact `app_id`s; nothing is matched by pattern and nothing is run.
    pub window_rules: BTreeMap<String, Start>,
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
        for (name, after) in [("suspend_after", file.power.suspend_after), ("suspend_after_on_battery", file.power.suspend_after_on_battery)] {
            if after != 0 && !(10..=86_400).contains(&after) {
                return Err(format!("power.{name} must be 0 (never) or 10 to 86400 seconds"));
            }
        }
        let screens = screen_rules(&file.screens)?;
        if file.window_rules.len() > MOST_RULES || !file.window_rules.keys().all(|id| plain_name(id, 255)) {
            return Err(format!("window_rules takes at most {MOST_RULES} app_ids of 1 to 255 characters"));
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
            screens,
            window_rules: file.window_rules,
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
    fn screens_and_window_rules_are_read() {
        let c = Config::from_text(
            "[screens.\"HDMI-A-1\"]\nmode = \"1920x1080@60\"\nposition = [1280, 0]\nscale = 1.5\n[screens.eDP-1]\nenabled = false\n[window_rules]\n\"org.kde.dolphin\" = \"maximised\"\nfoot = \"left\"\n",
        )
        .unwrap();
        let hdmi = &c.screens["HDMI-A-1"];
        assert_eq!((hdmi.mode, hdmi.position, hdmi.scale), (Some((1920, 1080, Some(60_000))), Some((1280, 0)), Some(1.5)));
        assert_eq!(c.screens["eDP-1"].enabled, Some(false));
        assert_eq!(c.window_rules["org.kde.dolphin"], Start::Maximised);
        assert_eq!(c.window_rules["foot"], Start::Left);
        assert!(Config::default().screens.is_empty() && Config::default().window_rules.is_empty());
        for bad in [
            "[screens.A]\nmode = \"big\"\n",
            "[screens.A]\nscale = 1.1\n",
            "[screens.A]\nposition = [100000, 0]\n",
            "[screens.A]\nposition = [1]\n",
            "[screens.A]\nrotate = 90\n",
            "[window_rules]\nfoot = \"floating\"\n",
            "[window_rules]\nfoot = { exec = \"rm\" }\n",
            "[window_rules]\n\"\" = \"left\"\n",
        ] {
            assert!(Config::from_text(bad).is_err(), "accepted: {bad}");
        }
    }

    #[test]
    fn suspend_times_are_read() {
        let p = Config::from_text("[power]\nsuspend_after = 1800\nsuspend_after_on_battery = 0\nsuspend_on_lid_close = false\n").unwrap().power;
        assert_eq!((p.suspend_after, p.suspend_after_on_battery, p.suspend_on_lid_close, p.screen_off_after), (1800, 0, false, 600));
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
            "[power]\nsuspend_after = 5\n",
            "[power]\nsuspend_after_on_battery = 100000\n",
            "[power]\nsuspend_on_lid_close = 1\n",
            "not toml [",
        ] {
            assert!(Config::from_text(bad).is_err(), "accepted: {bad}");
        }
    }

    #[test]
    fn the_sound_and_light_keys_are_there_and_work_locked() {
        let c = Config::default();
        let none = mods(false, false, false, false);
        for (key, action) in [
            (Keysym::XF86_AudioRaiseVolume, Action::VolumeUp),
            (Keysym::XF86_AudioMute, Action::VolumeMute),
            (Keysym::XF86_MonBrightnessDown, Action::BrightnessDown),
        ] {
            assert_eq!(c.action_for(&none, key), Some(action));
            assert!(action.works_locked());
        }
        assert!(!Action::Terminal.works_locked() && !Action::Close.works_locked() && !Action::Screenshot.works_locked());
    }
}
