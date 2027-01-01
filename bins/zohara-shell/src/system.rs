//! What the shell asks of the system: sound and screen-light keys (`zohara-shell --media`), the power menu, and the
//! small socket through which a key press tells the running shell what to show.

use std::{
    os::unix::net::UnixDatagram,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use shell_model::polkit::clean_text;
use shell_services::{
    media,
    system::{self, SINK, SOURCE},
};

/// What to show on the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Level {
    pub kind: Kind,
    pub percent: u8,
    pub muted: bool,
    /// The output the volume is of, as a person calls it: the notice says which one is meant.
    pub output: Option<String>,
}

/// Longest output name the notice shows; a name from a device is cut, never drawn whole.
const OUTPUT_CHARS: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Volume,
    Mic,
    Brightness,
    /// The virtual desktop now shown; `percent` is its number.
    Desktop,
    KeyboardLight,
}

impl Level {
    /// The picture that goes with it, by its name in the icon theme.
    pub fn icon(&self) -> &'static str {
        match self.kind {
            Kind::Brightness => "display-brightness-symbolic",
            Kind::Desktop => "view-grid-symbolic",
            Kind::KeyboardLight => "keyboard-brightness-symbolic",
            Kind::Mic if self.muted => "microphone-sensitivity-muted-symbolic",
            Kind::Mic => "audio-input-microphone-symbolic",
            Kind::Volume if self.muted || self.percent == 0 => "audio-volume-muted-symbolic",
            Kind::Volume if self.percent < 34 => "audio-volume-low-symbolic",
            Kind::Volume if self.percent < 67 => "audio-volume-medium-symbolic",
            Kind::Volume => "audio-volume-high-symbolic",
        }
    }

    pub fn to_line(&self) -> String {
        let kind = match self.kind {
            Kind::Volume => "volume",
            Kind::Mic => "mic",
            Kind::Brightness => "brightness",
            Kind::Desktop => "desktop",
            Kind::KeyboardLight => "keyboard-light",
        };
        let line = format!("osd {kind} {} {}", self.percent, u8::from(self.muted));
        match self.output.as_deref().map(output_text).filter(|t| !t.is_empty()) {
            Some(name) => format!("{line} {name}"),
            None => line,
        }
    }

    pub fn from_line(line: &str) -> Option<Self> {
        let mut words = line.split_whitespace();
        if words.next()? != "osd" {
            return None;
        }
        let kind = match words.next()? {
            "volume" => Kind::Volume,
            "mic" => Kind::Mic,
            "brightness" => Kind::Brightness,
            "desktop" => Kind::Desktop,
            "keyboard-light" => Kind::KeyboardLight,
            _ => return None,
        };
        let percent: u8 = words.next()?.parse().ok()?;
        let muted = words.next()? == "1";
        // what is left is the output's name, for the volume only
        let rest = words.collect::<Vec<_>>().join(" ");
        let output = (kind == Kind::Volume)
            .then(|| output_text(&rest))
            .filter(|t| !t.is_empty());
        // only the output may be above 100 (when "Allow volume above 100%" is on)
        let most = if kind == Kind::Volume { system::BOOSTED } else { 100 };
        (percent <= most).then_some(Self {
            kind,
            percent,
            muted,
            output,
        })
    }
}

/// An output's name made safe for the line and the notice: no control characters, at most `OUTPUT_CHARS`.
fn output_text(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .chars()
        .take(OUTPUT_CHARS)
        .collect()
}

fn change(what: &str) -> Option<Level> {
    let sound = |kind, id| {
        system::volume(id).map(|(percent, muted)| Level {
            kind,
            percent,
            muted,
            output: None,
        })
    };
    if let Some(number) = what.strip_prefix("desktop-") {
        // the compositor has made the change; this only shows it
        return Some(Level {
            kind: Kind::Desktop,
            percent: number.parse().ok().filter(|n| (1..=9).contains(n))?,
            muted: false,
            output: None,
        });
    }
    let done = match what {
        // turning it up is wanting to hear it
        "volume-up" => system::set_muted(SINK, false) && system::step_volume(SINK, true, system::STEP),
        "volume-down" => system::step_volume(SINK, false, system::STEP),
        "volume-up-fine" => system::set_muted(SINK, false) && system::step_volume(SINK, true, system::FINE_STEP),
        "volume-down-fine" => system::step_volume(SINK, false, system::FINE_STEP),
        "volume-mute" => system::toggle_muted(SINK),
        "mic-mute" => system::toggle_muted(SOURCE),
        "kbd-light-up" | "kbd-light-down" | "kbd-light-toggle" => {
            let now = system::keyboard_light_level()?;
            return Some(Level {
                kind: Kind::KeyboardLight,
                percent: system::set_keyboard_light(next_light(now, what))?,
                muted: false,
                output: None,
            });
        }
        "brightness-up" | "brightness-down" | "brightness-up-fine" | "brightness-down-fine" => {
            let up = what.starts_with("brightness-up");
            let fine = what.ends_with("-fine");
            // no backlight to change: the compositor dims the screens in software, and shows the step it made
            if !system::has_backlight() {
                let now = shell_services::control::screen_dim_percent().unwrap_or(100);
                let (word, percent) = if fine {
                    let next = shell_services::control::screen_dim_fine(now, up);
                    (next.to_string(), next)
                } else {
                    let word = if up { "up" } else { "down" };
                    (word.to_string(), shell_services::control::screen_dim_step(now, up))
                };
                return shell_services::control::screen_dim(&word).then_some(Level {
                    kind: Kind::Brightness,
                    percent,
                    muted: false,
                    output: None,
                });
            }
            return Some(Level {
                kind: Kind::Brightness,
                percent: system::step_brightness(up, if fine { system::FINE_STEP } else { system::STEP })?,
                muted: false,
                output: None,
            });
        }
        _ => false,
    };
    if !done {
        return None;
    }
    if what == "mic-mute" {
        sound(Kind::Mic, SOURCE)
    } else {
        // the notice names the output the volume is of
        sound(Kind::Volume, SINK).map(|level| Level {
            output: system::default_output_name(),
            ..level
        })
    }
}

/// The keyboard light after its key: a third up or down, or off and fully on. A light has few steps, so a third always
/// reaches the next one.
fn next_light(now: u8, what: &str) -> u8 {
    match what {
        "kbd-light-up" => now.saturating_add(34).min(100),
        "kbd-light-down" => now.saturating_sub(34),
        _ if now == 0 => 100,
        _ => 0,
    }
}

/// The most of a track's title and artist a card shows, in characters.
const TITLE_CHARS: usize = 80;
/// How long a player is given to act on a key before it is asked what plays now.
const PLAYER_PAUSE: std::time::Duration = std::time::Duration::from_millis(350);

fn media_control(what: &str) -> Option<media::Control> {
    Some(match what {
        "media-play-pause" => media::Control::PlayPause,
        "media-pause" => media::Control::Pause,
        "media-next" => media::Control::Next,
        "media-previous" => media::Control::Previous,
        "media-stop" => media::Control::Stop,
        _ => return None,
    })
}

/// A player's title and artist made one bounded line: they are the player's own text.
fn track_words(title: &str, artist: &str) -> String {
    let both = if artist.is_empty() || title.is_empty() { title.to_owned() } else { format!("{title} - {artist}") };
    clean_text(&both, TITLE_CHARS)
}

/// A media key: the player that plays is told, and then asked what it plays. None when there is no player.
fn play(control: media::Control) -> Option<Notice> {
    let player = media::key_player()?;
    if !media::control(&player, control) {
        return None;
    }
    // the next media key is for this one again, when nothing plays
    media::remember(&player);
    std::thread::sleep(PLAYER_PAUSE);
    Some(match media::track_of(&player) {
        Some(track) => Notice::Media {
            state: if track.playing { MediaState::Playing } else { MediaState::Paused },
            title: track_words(&track.title, &track.artist),
        },
        None => Notice::Media { state: MediaState::Stopped, title: String::new() },
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaState {
    Playing,
    Paused,
    Stopped,
}

impl MediaState {
    fn word(self) -> &'static str {
        match self {
            Self::Playing => "playing",
            Self::Paused => "paused",
            Self::Stopped => "stopped",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        [Self::Playing, Self::Paused, Self::Stopped].into_iter().find(|s| s.word() == word)
    }
}

/// Watches the battery for as long as the shell runs and says when it runs low.
pub fn watch_battery() {
    std::thread::spawn(|| {
        let mut before = None;
        loop {
            if let Some(now) = system::battery() {
                if let Some(text) = system::battery_warning(before, now) {
                    start(&[
                        "notify-send".to_owned(),
                        "--urgency=critical".to_owned(),
                        "--app-name=Zohara".to_owned(),
                        text.to_owned(),
                        format!("{}% left. Plug in the charger.", now.percent),
                    ]);
                }
                before = Some(now);
            }
            std::thread::sleep(battery_pause());
        }
    });
}

/// How often the battery is looked at (`ZOHARA_BATTERY_SECONDS` for tests).
fn battery_pause() -> std::time::Duration {
    let seconds = std::env::var("ZOHARA_BATTERY_SECONDS")
        .ok()
        .and_then(|v| v.parse().ok());
    std::time::Duration::from_secs(seconds.unwrap_or(60).clamp(1, 3600))
}

/// Where the shell of this session listens. One per Wayland display, in the person's private runtime folder.
pub fn socket_path() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    let display = std::env::var("WAYLAND_DISPLAY").ok()?;
    let display = Path::new(&display).file_name()?.to_str()?.to_owned();
    Some(dir.join(format!("zohara-shell-{display}.sock")))
}

/// `zohara-shell --media WHAT [--quiet]`: makes the change and, unless quiet, tells the running shell, if there is one.
pub fn media_key(what: &str, quiet: bool) -> bool {
    let line = match media_control(what) {
        Some(control) => play(control).map(|notice| notice.to_line()),
        None => change(what).map(|level| level.to_line()),
    };
    let Some(line) = line else {
        eprintln!("zohara-shell: could not do {what}");
        return false;
    };
    if quiet {
        return true;
    }
    if let (Some(path), Ok(socket)) = (socket_path(), UnixDatagram::unbound()) {
        // no shell listening means nothing to show; the change itself is made
        let _ = socket.send_to(line.as_bytes(), path);
    }
    true
}

/// What a key asks the running shell to open or close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggle {
    StartMenu,
    QuickSettings,
    Notifications,
    Clipboard,
    Emoji,
    /// The lock has started: the pickers close.
    ClosePickers,
    PowerMenu,
    /// The start menu's Restart, Shut down and Log out: asked about first.
    AskRestart,
    AskShutdown,
    AskLogout,
    /// The on-screen keyboard shown or hidden.
    Keyboard,
    /// The accessibility page of quick settings (Super+Ctrl+A).
    Accessibility,
    /// The keyboard on the bar's programs (Super+T) or on its status end (Super+B).
    TaskbarKeys,
    TrayKeys,
    /// The list of the shortcuts.
    Shortcuts,
}

impl Toggle {
    fn from_word(word: &str) -> Option<Self> {
        Some(match word {
            "start-menu" => Self::StartMenu,
            "quick-settings" => Self::QuickSettings,
            "notifications" => Self::Notifications,
            "clipboard" => Self::Clipboard,
            "emoji" => Self::Emoji,
            "close-pickers" => Self::ClosePickers,
            "power-menu" => Self::PowerMenu,
            "ask-restart" => Self::AskRestart,
            "ask-shutdown" => Self::AskShutdown,
            "ask-logout" => Self::AskLogout,
            "keyboard" => Self::Keyboard,
            "accessibility" => Self::Accessibility,
            "taskbar-keys" => Self::TaskbarKeys,
            "tray-keys" => Self::TrayKeys,
            "shortcuts" => Self::Shortcuts,
            _ => return None,
        })
    }

    pub fn to_line(self) -> String {
        let word = match self {
            Self::StartMenu => "start-menu",
            Self::QuickSettings => "quick-settings",
            Self::Notifications => "notifications",
            Self::Clipboard => "clipboard",
            Self::Emoji => "emoji",
            Self::ClosePickers => "close-pickers",
            Self::PowerMenu => "power-menu",
            Self::AskRestart => "ask-restart",
            Self::AskShutdown => "ask-shutdown",
            Self::AskLogout => "ask-logout",
            Self::Keyboard => "keyboard",
            Self::Accessibility => "accessibility",
            Self::TaskbarKeys => "taskbar-keys",
            Self::TrayKeys => "tray-keys",
            Self::Shortcuts => "shortcuts",
        };
        format!("toggle {word}")
    }

    pub fn from_line(line: &str) -> Option<Self> {
        let mut words = line.split_whitespace();
        if words.next()? != "toggle" {
            return None;
        }
        let toggle = Self::from_word(words.next()?)?;
        words.next().is_none().then_some(toggle)
    }
}

/// `zohara-shell --taskbar N`: tells the running shell to start or show the Nth program of the taskbar (from 1).
pub fn taskbar_key(n: u8) -> bool {
    if let (Some(path), Ok(socket)) = (socket_path(), UnixDatagram::unbound()) {
        let _ = socket.send_to(shell_model::taskbar::line(n).as_bytes(), path);
    }
    true
}

/// `zohara-shell --toggle WHAT`: tells the running shell to open or close that, if there is one.
pub fn toggle_key(what: &str) -> bool {
    let Some(toggle) = Toggle::from_word(what) else {
        eprintln!("zohara-shell: cannot toggle {what}");
        return false;
    };
    if let (Some(path), Ok(socket)) = (socket_path(), UnixDatagram::unbound()) {
        let _ = socket.send_to(toggle.to_line().as_bytes(), path);
    }
    true
}

/// What a key names on the screen: Caps Lock or Num Lock, now on or off, or the keyboard layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Caps(bool),
    NumLock(bool),
    Layout(String),
    /// The desktop now shown, by its name.
    Desktop(String),
    /// The touchpad switched on or off by its key.
    Touchpad(bool),
    /// The touch screen switched on or off for this session.
    Touchscreen(bool),
    /// Off was asked for with no mouse, touchpad or keyboard to use instead: the touch screen stays on.
    TouchscreenRefused,
    /// The screen keeps its turn while the laptop is turned (true), or follows it again.
    RotationLock(bool),
    /// What a media key did: the player's state, and its title (empty when it gives none, and while locked).
    Media { state: MediaState, title: String },
    /// The modifiers sticky keys holds, in the order of `HELD`: for each, None when it does not, else whether it is
    /// locked. All None takes the notice away.
    Held([Option<bool>; 4]),
    /// The battery runs out: the card says what the computer will do and in how many seconds (`None` takes it away).
    /// The words are `sleep`, `hibernate` or `shutdown`.
    Critical(Option<(String, u32)>),
    /// The charger came or went, at this battery level. `cut` is what to take off the light when it went; `quiet`:
    /// no card (`[notices] charger = false`).
    Charger { on: bool, percent: u8, cut: u8, quiet: bool },
    /// The battery fell to the saver level: the light goes to `keep` percent of what it is.
    Saver { keep: u8 },
}

/// The words after `charger` and `saver`: `on|off PERCENT CUT [quiet]`, and `on KEEP`.
fn power_from(words: &[&str]) -> Option<Notice> {
    let number = |word: &str, most: u8| word.parse::<u8>().ok().filter(|n| *n <= most);
    match words {
        ["saver", "on", keep] => Some(Notice::Saver { keep: number(keep, 100).filter(|k| *k >= 30)? }),
        ["charger", state @ ("on" | "off"), percent, cut, rest @ ..] if matches!(rest, [] | ["quiet"]) => {
            Some(Notice::Charger { on: *state == "on", percent: number(percent, 100)?, cut: number(cut, 60)?, quiet: !rest.is_empty() })
        }
        _ => None,
    }
}

/// The words after `critical-battery`: `off`, or the action and its seconds (1 to 3600).
fn critical_from(words: &[&str]) -> Option<Option<(String, u32)>> {
    match words {
        ["off"] => Some(None),
        [action @ ("sleep" | "hibernate" | "shutdown"), secs] => {
            let secs: u32 = secs.parse().ok().filter(|s| (1..=3600).contains(s))?;
            Some(Some(((*action).to_owned(), secs)))
        }
        _ => None,
    }
}

/// The words the compositor uses for the modifiers sticky keys holds, and the names shown.
const HELD: [(&str, &str); 4] = [("shift", "Shift"), ("ctrl", "Ctrl"), ("alt", "Alt"), ("super", "Super")];

/// `shift ctrl-locked`, or `none`. Anything else is not a notice.
fn held_from(words: &[&str]) -> Option<[Option<bool>; 4]> {
    let mut held = [None; 4];
    if words == ["none"] {
        return Some(held);
    }
    if words.is_empty() {
        return None;
    }
    for word in words {
        let (name, locked) = word.strip_suffix("-locked").map_or((*word, false), |name| (name, true));
        held[HELD.iter().position(|(w, _)| *w == name)?] = Some(locked);
    }
    Some(held)
}

/// Whether one of the held modifiers is locked: its card then stays up until it is let go.
pub fn any_locked(held: [Option<bool>; 4]) -> bool {
    held.contains(&Some(true))
}

fn held_words(held: [Option<bool>; 4]) -> String {
    let words: Vec<String> = held
        .iter()
        .zip(HELD)
        .filter_map(|(state, (word, _))| state.map(|locked| format!("{word}{}", if locked { "-locked" } else { "" })))
        .collect();
    if words.is_empty() { "none".to_owned() } else { words.join(" ") }
}

impl Notice {
    /// From the words after `--notice`: `caps on`, `num off`, `layout English (US)`, `desktop Work`,
    /// `held shift ctrl-locked`.
    pub fn from_args(words: &[String]) -> Option<Self> {
        if let Some(kind @ ("layout" | "desktop")) = words.first().map(String::as_str) {
            let name = words[1..].join(" ");
            let name = name.trim().to_owned();
            return (!name.is_empty()).then(|| if kind == "layout" { Self::Layout(name) } else { Self::Desktop(name) });
        }
        if let Some((first, rest)) = words.split_first()
            && first == "held"
        {
            return held_from(&rest.iter().map(String::as_str).collect::<Vec<_>>()).map(Self::Held);
        }
        if words.first().is_some_and(|w| w == "charger" || w == "saver") {
            return power_from(&words.iter().map(String::as_str).collect::<Vec<_>>());
        }
        if let Some((first, rest)) = words.split_first()
            && first == "critical-battery"
        {
            return critical_from(&rest.iter().map(String::as_str).collect::<Vec<_>>()).map(Self::Critical);
        }
        if let [kind, word] = words
            && kind == "touchscreen"
            && word == "refused"
        {
            return Some(Self::TouchscreenRefused);
        }
        let [kind, state] = words else { return None };
        let on = match state.as_str() {
            "on" => true,
            "off" => false,
            _ => return None,
        };
        match kind.as_str() {
            "caps" => Some(Self::Caps(on)),
            "num" => Some(Self::NumLock(on)),
            "touchpad" => Some(Self::Touchpad(on)),
            "touchscreen" => Some(Self::Touchscreen(on)),
            "rotation-lock" => Some(Self::RotationLock(on)),
            _ => None,
        }
    }

    /// The same, without a title: nothing of what plays is said on a locked screen.
    pub fn when_locked(self) -> Self {
        match self {
            Self::Media { state, .. } => Self::Media { state, title: String::new() },
            other => other,
        }
    }

    pub fn to_line(&self) -> String {
        match self {
            Self::Caps(on) => format!("notice caps {}", u8::from(*on)),
            Self::NumLock(on) => format!("notice num {}", u8::from(*on)),
            Self::Layout(name) => format!("notice layout {name}"),
            Self::Desktop(name) => format!("notice desktop {name}"),
            Self::Held(held) => format!("notice held {}", held_words(*held)),
            Self::Touchpad(on) => format!("notice touchpad {}", u8::from(*on)),
            Self::Touchscreen(on) => format!("notice touchscreen {}", u8::from(*on)),
            Self::TouchscreenRefused => "notice touchscreen refused".to_owned(),
            Self::RotationLock(on) => format!("notice rotation-lock {}", u8::from(*on)),
            Self::Media { state, title } => format!("notice media {} {title}", state.word()).trim_end().to_owned(),
            Self::Charger { on, percent, cut, quiet } => {
                let state = if *on { "on" } else { "off" };
                format!("notice charger {state} {percent} {cut}{}", if *quiet { " quiet" } else { "" })
            }
            Self::Saver { keep } => format!("notice saver on {keep}"),
            Self::Critical(None) => "notice critical-battery off".to_owned(),
            Self::Critical(Some((action, secs))) => format!("notice critical-battery {action} {secs}"),
        }
    }

    pub fn from_line(line: &str) -> Option<Self> {
        if line.trim() == "notice touchscreen refused" {
            return Some(Self::TouchscreenRefused);
        }
        if let Some(name) = line.strip_prefix("notice layout ") {
            return (!name.trim().is_empty()).then(|| Self::Layout(name.trim().to_owned()));
        }
        if let Some(name) = line.strip_prefix("notice desktop ") {
            return (!name.trim().is_empty()).then(|| Self::Desktop(name.trim().to_owned()));
        }
        if line.starts_with("notice charger ") || line.starts_with("notice saver ") {
            return power_from(&line.split_whitespace().skip(1).collect::<Vec<_>>());
        }
        if let Some(rest) = line.strip_prefix("notice critical-battery ") {
            return critical_from(&rest.split_whitespace().collect::<Vec<_>>()).map(Self::Critical);
        }
        if let Some(rest) = line.strip_prefix("notice media ") {
            let (word, title) = rest.split_once(' ').unwrap_or((rest, ""));
            // any program may write to this socket: the title is bounded again
            return MediaState::parse(word).map(|state| Self::Media { state, title: clean_text(title, TITLE_CHARS) });
        }
        let mut words = line.split_whitespace();
        if words.next()? != "notice" {
            return None;
        }
        if let Some(rest) = line.strip_prefix("notice held ") {
            return held_from(&rest.split_whitespace().collect::<Vec<_>>()).map(Self::Held);
        }
        let kind = words.next()?;
        let on = match words.next()? {
            "1" => true,
            "0" => false,
            _ => return None,
        };
        if words.next().is_some() {
            return None;
        }
        match kind {
            "caps" => Some(Self::Caps(on)),
            "num" => Some(Self::NumLock(on)),
            "touchpad" => Some(Self::Touchpad(on)),
            "touchscreen" => Some(Self::Touchscreen(on)),
            "rotation-lock" => Some(Self::RotationLock(on)),
            _ => None,
        }
    }

    /// The picture and the words shown for it.
    pub fn icon(&self) -> &'static str {
        match self {
            Self::Desktop(_) => "view-grid-symbolic",
            Self::Touchpad(true) => "input-touchpad-symbolic",
            Self::Touchpad(false) => "touchpad-disabled-symbolic",
            Self::Touchscreen(_) | Self::TouchscreenRefused => "input-touchscreen-symbolic",
            Self::RotationLock(true) => "rotation-locked-symbolic",
            Self::RotationLock(false) => "rotation-allowed-symbolic",
            Self::Media { state: MediaState::Playing, .. } => "media-playback-start-symbolic",
            Self::Media { state: MediaState::Paused, .. } => "media-playback-pause-symbolic",
            Self::Media { state: MediaState::Stopped, .. } => "media-playback-stop-symbolic",
            Self::Critical(_) => "battery-caution-symbolic",
            Self::Charger { on: true, .. } => "battery-good-charging-symbolic",
            Self::Charger { on: false, .. } => "battery-good-symbolic",
            Self::Saver { .. } => "power-profile-power-saver-symbolic",
            _ => "input-keyboard-symbolic",
        }
    }

    pub fn text(&self) -> String {
        let state = |on: bool| if on { "on" } else { "off" };
        match self {
            Self::Caps(on) => format!("Caps Lock {}", state(*on)),
            Self::NumLock(on) => format!("Num Lock {}", state(*on)),
            Self::Layout(name) => format!("Keyboard: {name}"),
            Self::Desktop(name) => name.clone(),
            Self::Touchpad(on) => format!("Touchpad {}", state(*on)),
            Self::Touchscreen(on) => format!("Touch screen {}", state(*on)),
            Self::TouchscreenRefused => "No mouse or keyboard: the touch screen stays on".to_owned(),
            Self::RotationLock(on) => format!("Rotation {}", if *on { "locked" } else { "unlocked" }),
            Self::Media { state, title } => {
                let word = match state {
                    MediaState::Playing => "Playing",
                    MediaState::Paused => "Paused",
                    MediaState::Stopped => "Stopped",
                };
                if title.is_empty() { word.to_owned() } else { format!("{word}: {title}") }
            }
            Self::Held(held) => {
                let names: Vec<String> = held
                    .iter()
                    .zip(HELD)
                    .filter_map(|(state, (_, name))| state.map(|locked| format!("{name}{}", if locked { " (locked)" } else { "" })))
                    .collect();
                format!("Held: {}", names.join(", "))
            }
            Self::Critical(Some((action, secs))) => {
                let verb = if action == "shutdown" { "shut down" } else { action.as_str() };
                // two lines: the card cuts a line longer than 48 characters
                format!("Battery critical: the computer will {verb}\nin {secs} seconds. Plug in the charger.")
            }
            Self::Critical(None) => String::new(),
            Self::Charger { on: true, percent, .. } => format!("Charger connected, {percent}%"),
            Self::Charger { on: false, percent, .. } => format!("On battery, {percent}%"),
            Self::Saver { .. } => "Battery low: saving power".to_owned(),
        }
    }
}

/// `zohara-shell --notice WHAT`: tells the running shell to name the key, if there is one.
pub fn notice_key(words: &[String]) -> bool {
    let Some(notice) = Notice::from_args(words) else {
        eprintln!("zohara-shell: cannot show that notice");
        return false;
    };
    if let (Some(path), Ok(socket)) = (socket_path(), UnixDatagram::unbound()) {
        let _ = socket.send_to(notice.to_line().as_bytes(), path);
    }
    true
}

/// Opens the socket the keys write to. The old one of an earlier shell is replaced.
pub fn listen() -> Option<UnixDatagram> {
    let path = socket_path()?;
    let _ = std::fs::remove_file(&path);
    let socket = UnixDatagram::bind(&path).ok()?;
    socket.set_nonblocking(true).ok()?;
    shell_parts::guard::name_senders(&socket);
    Some(socket)
}

/// The command behind one entry of the power menu. `over` goes ahead although programs block it (`logind` then asks
/// for an administrator's password); `then_hibernate` makes a sleep turn into hibernation later.
fn power_command(action: &str, session: Option<&str>, over: bool, then_hibernate: bool) -> Option<Vec<String>> {
    let words: &[&str] = match action {
        "sleep" if then_hibernate => &["suspend-then-hibernate"],
        "sleep" => &["suspend"],
        "hibernate" => &["hibernate"],
        "restart" => &["reboot"],
        "restart-firmware" => &["reboot", "--firmware-setup"],
        "shutdown" => &["poweroff"],
        "lock" => return Some(vec!["zohara-lock".into()]),
        "logout" => {
            let id = session.filter(|s| !s.is_empty())?;
            return Some(vec![
                "loginctl".into(),
                "terminate-session".into(),
                id.into(),
            ]);
        }
        _ => return None,
    };
    let ignore = over.then_some("--check-inhibitors=no");
    Some(std::iter::once("systemctl").chain(ignore).chain(words.iter().copied()).map(str::to_owned).collect())
}

/// Runs one entry of the power menu now (sign_out calls it once the programs have closed, or at once).
pub fn run_power(action: &str, over: bool) {
    let zohara = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d == "Zohara");
    if action == "logout" && zohara && shell_services::control::end_session() {
        return;
    }
    if action == "switch-user" {
        return switch_user();
    }
    let session = std::env::var("XDG_SESSION_ID").ok();
    let then_hibernate = action == "sleep" && shell_services::control::sleep_then_hibernates();
    match power_command(action, session.as_deref(), over, then_hibernate) {
        Some(words) => start(&words),
        None => eprintln!("zohara-shell: cannot do '{action}' here"),
    }
}

/// Locks this session and asks the display manager for its sign-in screen. If the lock does not stay up, nothing is
/// switched: the session would be left open behind the other person's.
fn switch_user() {
    let seat = std::env::var("XDG_SEAT_PATH").ok().filter(|s| s.starts_with("/org/freedesktop/DisplayManager/Seat"));
    let seat = seat.unwrap_or_else(|| "/org/freedesktop/DisplayManager/Seat0".to_owned());
    let mut lock = Command::new("zohara-lock");
    lock.stdin(Stdio::null());
    shell_services::child_env::restore(&mut lock);
    let mut lock = match lock.spawn() {
        Ok(lock) => lock,
        Err(e) => return eprintln!("zohara-shell: not switching user, the screen cannot be locked: {e}"),
    };
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(1));
        // still running: it holds the lock, or it is already someone else's job to (a second one ends with an error)
        if !matches!(lock.try_wait(), Ok(None)) {
            return eprintln!("zohara-shell: not switching user, the lock screen did not stay up");
        }
        let words = ["--system", "call", "org.freedesktop.DisplayManager", &seat, "org.freedesktop.DisplayManager.Seat", "SwitchToGreeter"];
        if let Err(e) = Command::new("busctl").args(words).stdin(Stdio::null()).status() {
            eprintln!("zohara-shell: cannot switch user: {e}");
        }
        let _ = lock.wait();
    });
}

fn start(words: &[String]) {
    let Some((program, rest)) = words.split_first() else {
        return;
    };
    let mut command = Command::new(program);
    command.args(rest).stdin(Stdio::null());
    shell_services::child_env::restore(&mut command);
    match command.spawn() {
        // waited for elsewhere, so that no dead entry stays behind
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(e) => eprintln!("zohara-shell: could not start {program}: {e}"),
    }
}

/// Acts on what the start menu reports. Anything else is only of interest to the log.
pub fn menu_event(event: &str) {
    if let Some(action) = event.strip_prefix("power:") {
        let session = std::env::var("XDG_SESSION_ID").ok();
        // all but lock look first for programs that block them; all but the sleeps ask the windows to close (sign_out)
        match shell_model::session_end::Action::from_word(action) {
            Some(kind) if power_command(action, session.as_deref(), false, false).is_some() => crate::sign_out::request(kind),
            _ => run_power(action, false),
        }
    } else if event == "settings:open" {
        start(&["zohara-settings".to_owned()]);
    } else if let Some(page) = event.strip_prefix("settings:page:") {
        // only the pages the shell itself offers
        if shell_model::settings_pages::is_page(page) {
            start(&["zohara-settings".to_owned(), "--page".to_owned(), page.to_owned()]);
        }
    } else if let Some(url) = event.strip_prefix("url:") {
        // the menu makes web addresses only; anything else is not handed on
        if url.starts_with("https://") || url.starts_with("http://") {
            start(&["xdg-open".to_owned(), url.to_owned()]);
        }
    } else if let Some(name) = event.strip_prefix("end:") {
        // only this user's programs, never the session's own, are found by that name
        if let Err(err) = shell_services::running::end(name) {
            eprintln!("zohara-shell: {name} was not ended: {err}");
        }
    } else if event == "terminal:open" {
        // the same choice as the other terminal entries: ZOHARA_TERMINAL, else the first one installed
        let path = std::env::var_os("PATH");
        let zohara = std::env::var("ZOHARA_TERMINAL").ok();
        match shell_services::apps::find_terminal(zohara.as_deref(), path.as_deref()) {
            Ok(terminal) => start(&[terminal]),
            Err(e) => eprintln!("zohara-shell: no terminal: {e}"),
        }
    } else if event == "files:open" {
        if let Ok(home) = std::env::var("HOME") {
            start(&["xdg-open".to_owned(), home]);
        }
    } else if let Some(action @ ("restart" | "shutdown" | "logout")) = event.strip_prefix("power-ask:") {
        toggle_key(&format!("ask-{action}"));
    } else if event == "power-menu:open" {
        // the Start button's right click: as Super+X
        toggle_key("power-menu");
    } else if event == "run:open" {
        start(&["zohara-shell".to_owned(), "--run".to_owned()]);
    } else if event == "tasks:open" {
        if let Some(task_manager) = shell_surface::power::task_manager() {
            start(&[task_manager.to_owned()]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_survives_the_socket() {
        let level = Level {
            kind: Kind::Mic,
            percent: 30,
            muted: true,
            output: None,
        };
        assert_eq!(Level::from_line(&level.to_line()), Some(level));
        assert_eq!(Level::from_line("osd volume 200 0"), None);
        assert_eq!(Level::from_line("osd volume 151 0"), None);
        assert!(Level::from_line("osd volume 130 0").is_some());
        assert_eq!(Level::from_line("osd brightness 130 0"), None);
        assert_eq!(Level::from_line("quit"), None);
    }

    #[test]
    fn a_volume_notice_names_its_output_and_a_hostile_name_is_cut() {
        let speakers = Level {
            kind: Kind::Volume,
            percent: 40,
            muted: false,
            output: Some("Built-in Audio, Speakers".to_owned()),
        };
        assert_eq!(speakers.to_line(), "osd volume 40 0 Built-in Audio, Speakers");
        assert_eq!(Level::from_line(&speakers.to_line()), Some(speakers));
        let long = format!("osd volume 10 1 {}\u{7}", "n".repeat(300));
        let cut = Level::from_line(&long).expect("a level");
        assert_eq!(cut.output.as_ref().map(|s| s.chars().count()), Some(OUTPUT_CHARS));
        let mic = Level::from_line("osd mic 10 0 Some Mic").expect("a level");
        assert!(mic.output.is_none(), "only the volume has a name");
    }

    #[test]
    fn a_media_notice_keeps_its_title_only_while_unlocked() {
        let playing = Notice::Media { state: MediaState::Playing, title: "Night Drive - Someone".to_owned() };
        assert_eq!(Notice::from_line(&playing.to_line()), Some(playing.clone()));
        assert_eq!(playing.text(), "Playing: Night Drive - Someone");
        assert_eq!(playing.when_locked().text(), "Playing");
        let stopped = Notice::Media { state: MediaState::Stopped, title: String::new() };
        assert_eq!(stopped.to_line(), "notice media stopped");
        assert_eq!(Notice::from_line(&stopped.to_line()), Some(stopped));
        assert_eq!(Notice::from_line("notice media loud x"), None);
        let long = format!("notice media paused {}", "n".repeat(500));
        assert!(Notice::from_line(&long).is_some_and(|n| n.text().chars().count() <= TITLE_CHARS + 8));
        assert_eq!(track_words("a\nb", "c\u{202e}"), "a b - c");
        assert_eq!(track_words("", "c"), "");
        assert_eq!(media_control("media-next"), Some(media::Control::Next));
        assert_eq!(media_control("volume-up"), None);
    }

    #[test]
    fn the_charger_and_saver_notices_round_trip_and_junk_is_refused() {
        let words = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<String>>();
        for (args, text) in [("charger on 57 0", "Charger connected, 57%"), ("charger off 57 30 quiet", "On battery, 57%"), ("saver on 70", "Battery low: saving power")] {
            let notice = Notice::from_args(&words(args)).expect(args);
            assert_eq!(notice.text(), text);
            assert_eq!(notice.to_line(), format!("notice {args}"));
            assert_eq!(Notice::from_line(&notice.to_line()), Some(notice));
        }
        for bad in ["charger on 101 0", "charger off 5 61", "charger maybe 5 0", "charger on 5", "charger on 5 0 loud", "saver on 29", "saver on 101", "saver off", "saver on x"] {
            assert_eq!(Notice::from_args(&words(bad)), None, "{bad}");
            assert_eq!(Notice::from_line(&format!("notice {bad}")), None, "{bad}");
        }
    }

    #[test]
    fn the_keyboard_light_steps_and_the_touchpad_is_named() {
        assert_eq!((next_light(0, "kbd-light-up"), next_light(68, "kbd-light-up"), next_light(100, "kbd-light-down")), (34, 100, 66));
        assert_eq!((next_light(0, "kbd-light-toggle"), next_light(50, "kbd-light-toggle")), (100, 0));
        let level = Level { kind: Kind::KeyboardLight, percent: 66, muted: false, output: None };
        assert_eq!(Level::from_line(&level.to_line()), Some(level));
        let words = vec!["touchpad".to_owned(), "off".to_owned()];
        assert_eq!(Notice::from_args(&words), Some(Notice::Touchpad(false)));
        assert_eq!(Notice::from_line(&Notice::Touchpad(true).to_line()), Some(Notice::Touchpad(true)));
        assert_eq!(Notice::Touchpad(false).text(), "Touchpad off");
    }

    #[test]
    fn the_rotation_lock_cards_are_read_written_and_named() {
        let words = ["rotation-lock".to_owned(), "on".to_owned()];
        assert_eq!(Notice::from_args(&words), Some(Notice::RotationLock(true)));
        for on in [true, false] {
            assert_eq!(Notice::from_line(&Notice::RotationLock(on).to_line()), Some(Notice::RotationLock(on)));
        }
        assert_eq!(Notice::RotationLock(true).text(), "Rotation locked");
        assert_eq!(Notice::RotationLock(false).text(), "Rotation unlocked");
    }

    #[test]
    fn the_touch_screen_cards_are_read_written_and_named() {
        let words = |w: &[&str]| w.iter().map(|s| (*s).to_owned()).collect::<Vec<String>>();
        assert_eq!(Notice::from_args(&words(&["touchscreen", "off"])), Some(Notice::Touchscreen(false)));
        assert_eq!(Notice::from_args(&words(&["touchscreen", "refused"])), Some(Notice::TouchscreenRefused));
        assert_eq!(Notice::from_args(&words(&["touchscreen", "maybe"])), None);
        assert_eq!(Notice::from_line(&Notice::Touchscreen(true).to_line()), Some(Notice::Touchscreen(true)));
        assert_eq!(Notice::from_line(&Notice::TouchscreenRefused.to_line()), Some(Notice::TouchscreenRefused));
        assert_eq!(Notice::from_line("notice touchscreen 2"), None);
        assert_eq!(Notice::Touchscreen(false).text(), "Touch screen off");
        assert_eq!(Notice::Touchscreen(true).text(), "Touch screen on");
        assert_eq!(Notice::TouchscreenRefused.text(), "No mouse or keyboard: the touch screen stays on");
    }

    #[test]
    fn power_entries_have_their_commands() {
        let of = |action, over, later| power_command(action, Some("3"), over, later).map(|w| w.join(" "));
        for (action, plain, over) in [
            ("sleep", "systemctl suspend", "systemctl --check-inhibitors=no suspend"),
            ("hibernate", "systemctl hibernate", "systemctl --check-inhibitors=no hibernate"),
            ("restart", "systemctl reboot", "systemctl --check-inhibitors=no reboot"),
            ("restart-firmware", "systemctl reboot --firmware-setup", "systemctl --check-inhibitors=no reboot --firmware-setup"),
            ("shutdown", "systemctl poweroff", "systemctl --check-inhibitors=no poweroff"),
            ("lock", "zohara-lock", "zohara-lock"),
            ("logout", "loginctl terminate-session 3", "loginctl terminate-session 3"),
        ] {
            assert_eq!(of(action, false, false).as_deref(), Some(plain));
            assert_eq!(of(action, true, false).as_deref(), Some(over));
        }
        assert_eq!(of("sleep", false, true).as_deref(), Some("systemctl suspend-then-hibernate"));
        assert_eq!(of("hibernate", false, true).as_deref(), Some("systemctl hibernate"));
        assert_eq!(power_command("logout", None, false, false), None);
        assert_eq!(of("format-disk", false, false), None);
    }

    #[test]
    fn a_toggle_survives_the_socket() {
        for toggle in [
            Toggle::StartMenu,
            Toggle::QuickSettings,
            Toggle::Notifications,
            Toggle::Clipboard,
            Toggle::Emoji,
            Toggle::ClosePickers,
            Toggle::PowerMenu,
            Toggle::AskRestart,
            Toggle::AskShutdown,
            Toggle::AskLogout,
            Toggle::Keyboard,
            Toggle::Accessibility,
            Toggle::TaskbarKeys,
            Toggle::TrayKeys,
            Toggle::Shortcuts,
        ] {
            assert_eq!(Toggle::from_line(&toggle.to_line()), Some(toggle));
        }
        assert_eq!(Toggle::from_line("toggle start-menu now"), None);
        assert_eq!(Toggle::from_line("toggle format-disk"), None);
        assert_eq!(Toggle::from_line("toggle"), None);
        assert_eq!(Toggle::from_line("osd volume 40 0"), None);
        assert_eq!(Level::from_line("toggle start-menu"), None);
    }

    #[test]
    fn a_notice_comes_from_the_command_and_survives_the_socket() {
        let words = |text: &str| text.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(Notice::from_args(&words("caps on")), Some(Notice::Caps(true)));
        assert_eq!(Notice::from_args(&words("num off")), Some(Notice::NumLock(false)));
        assert_eq!(Notice::from_args(&words("caps")), None);
        assert_eq!(Notice::from_args(&words("caps on now")), None);
        assert_eq!(Notice::from_args(&words("scroll on")), None);
        assert_eq!(Notice::from_args(&words("caps maybe")), None);
        for notice in [Notice::Caps(true), Notice::NumLock(false), Notice::Layout("English (US)".to_owned())] {
            assert_eq!(Notice::from_line(&notice.to_line()), Some(notice));
        }
        assert_eq!(Notice::from_args(&words("layout English (US)")), Some(Notice::Layout("English (US)".to_owned())));
        assert_eq!(Notice::from_args(&words("layout")), None);
        assert_eq!(Notice::from_line("notice layout "), None);
        assert_eq!(Notice::Layout("Urdu (Pakistan)".to_owned()).text(), "Keyboard: Urdu (Pakistan)");
        assert_eq!(Notice::from_line("notice caps 2"), None);
        assert_eq!(Notice::from_line("notice scroll 1"), None);
        assert_eq!(Notice::Caps(true).text(), "Caps Lock on");
        assert_eq!(Notice::NumLock(false).text(), "Num Lock off");
        assert_eq!(Toggle::from_line("notice caps 1"), None);
    }

    #[test]
    fn a_desktop_is_named_by_its_name() {
        let words = |text: &str| text.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        let work = Notice::Desktop("Work".to_owned());
        assert_eq!(Notice::from_args(&words("desktop Work")), Some(work.clone()));
        assert_eq!(Notice::from_args(&words("desktop Desktop 2")), Some(Notice::Desktop("Desktop 2".to_owned())));
        assert_eq!(Notice::from_args(&words("desktop")), None);
        assert_eq!(Notice::from_line(&work.to_line()), Some(work.clone()));
        assert_eq!(Notice::from_line("notice desktop "), None);
        let held = Notice::Held([Some(false), Some(true), None, None]);
        assert_eq!(Notice::from_args(&words("held shift ctrl-locked")), Some(held.clone()));
        assert_eq!(Notice::from_line(&held.to_line()), Some(held.clone()));
        assert_eq!(held.text(), "Held: Shift, Ctrl (locked)");
        assert!(any_locked([Some(false), Some(true), None, None]));
        assert!(!any_locked([Some(false), None, None, None]), "a held key alone is not locked");
        assert!(!any_locked([None; 4]));
        assert_eq!(Notice::from_line("notice held none"), Some(Notice::Held([None; 4])));
        assert_eq!(Notice::from_args(&words("held")), None);
        assert_eq!(Notice::from_args(&words("held shift password")), None);
        assert_eq!(work.text(), "Work");
        assert_eq!(work.icon(), "view-grid-symbolic");
    }

    #[test]
    fn a_critical_battery_card_survives_the_socket_and_goes_away() {
        let words = |text: &str| text.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        let card = Notice::Critical(Some(("sleep".to_owned(), 30)));
        assert_eq!(card.to_line(), "notice critical-battery sleep 30");
        assert_eq!(Notice::from_line(&card.to_line()), Some(card.clone()));
        assert_eq!(Notice::from_args(&words("critical-battery sleep 30")), Some(card.clone()));
        assert_eq!(card.text(), "Battery critical: the computer will sleep\nin 30 seconds. Plug in the charger.");
        assert!(card.text().lines().all(|line| line.chars().count() <= 48), "nothing is cut off the card");
        assert_eq!(Notice::Critical(Some(("shutdown".to_owned(), 30))).text(), "Battery critical: the computer will shut down\nin 30 seconds. Plug in the charger.");
        assert_eq!(card.icon(), "battery-caution-symbolic");
        let off = Notice::Critical(None);
        assert_eq!(off.to_line(), "notice critical-battery off");
        assert_eq!(Notice::from_line("notice critical-battery off"), Some(off.clone()));
        assert_eq!(Notice::from_args(&words("critical-battery off")), Some(off));
        for bad in ["notice critical-battery nothing 30", "notice critical-battery sleep 0", "notice critical-battery sleep 3601", "notice critical-battery sleep x", "notice critical-battery sleep 30 extra", "notice critical-battery"] {
            assert_eq!(Notice::from_line(bad), None, "{bad}");
        }
        assert_eq!(Notice::from_args(&words("critical-battery hibernate")), None);
    }
}
