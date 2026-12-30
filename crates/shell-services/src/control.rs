//! The shell's way to the compositor. Requests are one line each, a datagram to `$XDG_RUNTIME_DIR/zohara-control-$WAYLAND_DISPLAY`;
//! the compositor writes the night light state to `$XDG_RUNTIME_DIR/zohara-night-light-$WAYLAND_DISPLAY` and whether the screen is
//! locked to `zohara-locked-$WAYLAND_DISPLAY` (`on` or `off`), and the keyboard layouts to `zohara-layout-$WAYLAND_DISPLAY`
//! (three lines: the number of layouts, the two-letter mark, the full name), and the text size to `zohara-text-size-$WAYLAND_DISPLAY`
//! (the factor, then `set` or `default`), and what the lock screen may say of notifications to `zohara-lock-notifications-$WAYLAND_DISPLAY`
//! (`count`, `programs` or `off`). The words here match the compositor's `session/control.rs`.

use std::{
    fs,
    os::{fd::OwnedFd, unix::net::UnixDatagram},
    path::{Path, PathBuf},
    sync::Mutex,
};

use shell_model::marks::{MOST_ATTENTION, MOST_ELSEWHERE, MOST_NAME, shown_title};

/// `NAME-DISPLAY` in the runtime directory `dir`, for the compositor this shell runs in.
fn named(dir: &Path, name: &str, display: &str) -> Option<PathBuf> {
    let display = Path::new(display).file_name()?.to_str()?;
    Some(dir.join(format!("{name}-{display}")))
}

pub(crate) fn runtime_file(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")?;
    named(Path::new(&dir), name, &std::env::var("WAYLAND_DISPLAY").ok()?)
}

/// The programs reading the screen, one name a line, as the compositor last wrote them. None when there is no compositor
/// to say so.
pub fn screen_readers() -> Option<String> {
    std::fs::read_to_string(runtime_file("zohara-screen-readers")?).ok()
}

/// The private line to the compositor that started this shell (`compositor/src/session/shell_proc.rs`): what is shared
/// and recorded comes on it, and what this shell asks for goes on it.
struct Link {
    socket: UnixDatagram,
    sharing: String,
    recording: String,
    /// Another program's surface lies over a bar.
    covered: bool,
}

impl Link {
    /// Takes in all that has come.
    fn hear(&mut self) {
        let mut buffer = [0u8; 4096];
        while let Ok(n) = self.socket.recv(&mut buffer) {
            if n == 0 {
                break;
            }
            let Ok(text) = std::str::from_utf8(&buffer[..n]) else { continue };
            match text.split_once('\n') {
                Some(("sharing", rest)) => rest.clone_into(&mut self.sharing),
                Some(("recording", rest)) => rest.clone_into(&mut self.recording),
                Some(("covered", rest)) => self.covered = rest.trim() == "yes",
                _ => {}
            }
        }
    }
}

static LINK: Mutex<Option<Link>> = Mutex::new(None);

/// Takes the shell's end of the private line (`shell-parts/src/guard.rs`, at the shell's start).
pub fn adopt_link(socket: OwnedFd) {
    let socket = UnixDatagram::from(socket);
    if socket.set_nonblocking(true).is_ok() {
        *LINK.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Link { socket, sharing: String::new(), recording: String::new(), covered: false });
    }
}

/// `read` of the line, after what has come is taken in. None without one: a shell the compositor did not start.
fn heard<T>(read: impl FnOnce(&Link) -> T) -> Option<T> {
    let mut link = LINK.lock().unwrap_or_else(|e| e.into_inner());
    let link = link.as_mut()?;
    link.hear();
    Some(read(link))
}

/// What the compositor says of `name`: on the line when there is one, and then from nothing else. A shell started by
/// hand has only the file.
fn said(name: &str, on_line: impl FnOnce(&Link) -> String) -> String {
    heard(on_line).unwrap_or_else(|| runtime_file(name).and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default())
}

/// What is shared now (a call, a recording), as the compositor last said. Nothing when there is no compositor.
pub fn sharing() -> shell_model::share::Sharing {
    shell_model::share::Sharing::parse(&said("zohara-sharing", |l| l.sharing.clone()))
}

/// Whether another program has a surface over one of the bars, so that a sign on it may not be seen.
pub fn bars_covered() -> bool {
    heard(|l| l.covered).unwrap_or(false)
}

/// Asks the compositor to end every share now. It takes this from the shell it started and from nothing else.
pub fn share_stop() -> bool {
    send("share-stop")
}

/// Signs out of Zohara: the compositor ends the session itself. False when there is no compositor of ours to ask. Ending
/// the login session from outside (`loginctl terminate-session`) also kills the sign-in program's helper, and no sign-in
/// screen comes back.
pub fn end_session() -> bool {
    send("session-end")
}

/// What is recorded now, as the compositor last said. Nothing when there is no compositor.
pub fn recording() -> shell_model::record::Recording {
    shell_model::record::Recording::parse(&said("zohara-recording", |l| l.recording.clone()))
}

/// Opens the toolbar to choose a recording (what Super+Shift+R does). The compositor takes this and the three below
/// from the shell it started and from nothing else. False when it cannot be told.
pub fn record_pick() -> bool {
    send("record-pick")
}

/// Stops the recording.
pub fn record_stop() -> bool {
    send("record-stop")
}

/// Saves the last seconds of the instant replay.
pub fn replay_save() -> bool {
    send("replay-save")
}

/// Instant replay on or off for this session.
pub fn replay(on: bool) -> bool {
    send(if on { "replay on" } else { "replay off" })
}

/// Whether the night light is on, as the compositor last wrote it. None when there is no compositor to say so.
pub fn night_light() -> Option<bool> {
    parse_on_off(&std::fs::read_to_string(runtime_file("zohara-night-light")?).ok()?)
}

/// Whether the screens are held on from quick settings, as the compositor last wrote it. None when there is no
/// compositor to say so.
pub fn stay_awake() -> Option<bool> {
    parse_on_off(&std::fs::read_to_string(runtime_file("zohara-stay-awake")?).ok()?)
}

/// Asks the compositor to keep the screens on while this shell runs, or to stop. False when it cannot be told.
pub fn set_stay_awake(on: bool) -> bool {
    send(if on { "stay-awake on" } else { "stay-awake off" })
}

/// Tablet mode and whether there is a touchscreen, as the compositor last wrote them. None when there is no compositor
/// to say so.
pub fn tablet() -> Option<Tablet> {
    Some(parse_tablet(&std::fs::read_to_string(runtime_file("zohara-tablet")?).ok()?))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tablet {
    pub on: bool,
    pub touch: bool,
}

/// The file's lines: `tablet on` and `touch yes`. Anything else is off and no.
pub fn parse_tablet(text: &str) -> Tablet {
    let says = |line: &str| text.lines().any(|l| l.trim() == line);
    Tablet { on: says("tablet on"), touch: says("touch yes") }
}

/// Asks the compositor to enter or leave tablet mode. False when it cannot be told.
pub fn set_tablet(on: bool) -> bool {
    send(if on { "tablet on" } else { "tablet off" })
}

/// The rotation lock, and whether a sensor turns the screen, as the compositor last wrote them. None when there is no
/// compositor to say so.
pub fn rotation() -> Option<Rotation> {
    Some(parse_rotation(&std::fs::read_to_string(runtime_file("zohara-rotation")?).ok()?))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rotation {
    pub locked: bool,
    pub sensor: bool,
}

/// The file's lines: `locked yes` and `sensor yes`. Anything else is unlocked and no sensor.
pub fn parse_rotation(text: &str) -> Rotation {
    let says = |line: &str| text.lines().any(|l| l.trim() == line);
    Rotation { locked: says("locked yes"), sensor: says("sensor yes") }
}

/// Asks the compositor to keep the screen's turn while the laptop turns, or to follow it again. False when it cannot be told.
pub fn set_rotation_lock(on: bool) -> bool {
    send(if on { "rotation-lock on" } else { "rotation-lock off" })
}

/// The touch screen, as the compositor last wrote it: on or off for the session, and whether there is one. None when
/// there is no compositor to say so.
pub fn touchscreen() -> Option<TouchScreen> {
    Some(parse_touchscreen(&std::fs::read_to_string(runtime_file("zohara-touchscreen")?).ok()?))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TouchScreen {
    pub on: bool,
    pub present: bool,
}

/// The file's lines: `on yes` and `present yes`. Anything else is off and no touch screen.
pub fn parse_touchscreen(text: &str) -> TouchScreen {
    let says = |line: &str| text.lines().any(|l| l.trim() == line);
    TouchScreen { on: says("on yes"), present: says("present yes") }
}

/// Asks the compositor to turn the touch screen on or off for this session. False when it cannot be told.
pub fn set_touchscreen(on: bool) -> bool {
    send(if on { "touchscreen on" } else { "touchscreen off" })
}

/// The keyboard layout in use, as the compositor last wrote it. None when there is no compositor to say so.
pub fn keyboard_layout() -> Option<KeyboardLayout> {
    parse_layout(&std::fs::read_to_string(runtime_file("zohara-layout")?).ok()?)
}

/// What the compositor last wrote for the on-screen keyboard to come by itself: the text field in focus and the last
/// input (`shell_model::osk_auto`). Nothing is known where no compositor says so.
pub fn text_input() -> shell_model::osk_auto::Facts {
    runtime_file("zohara-text-input")
        .and_then(|file| std::fs::read_to_string(file).ok())
        .map(|text| shell_model::osk_auto::parse_facts(&text))
        .unwrap_or_default()
}

/// The layout in use as xkb names it: its code ("us", "pk") and variant ("dvorak", or empty), for the on-screen
/// keyboard's labels. None where no compositor says so, or the layout has no code of its own (the system's default).
pub fn keyboard_code() -> Option<(String, String)> {
    parse_code(&std::fs::read_to_string(runtime_file("zohara-layout-code")?).ok()?)
}

/// The code file's text: the code, then the variant when there is one. Each is a plain word (letters, digits, `-` or `_`)
/// of up to 16 and 32 characters; anything else is no code.
pub fn parse_code(text: &str) -> Option<(String, String)> {
    let plain = |word: &str, most: usize| {
        word.len() <= most && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    let mut words = text.split_whitespace();
    let (code, variant, more) = (words.next()?, words.next().unwrap_or_default(), words.next());
    (more.is_none() && plain(code, 16) && plain(variant, 32)).then(|| (code.to_owned(), variant.to_owned()))
}

#[cfg(test)]
mod tablet_tests {
    use super::{Rotation, Tablet, parse_rotation, parse_tablet};

    #[test]
    fn the_two_facts_are_read() {
        assert_eq!(parse_tablet("tablet on\ntouch no\n"), Tablet { on: true, touch: false });
        assert_eq!(parse_tablet("tablet off\ntouch yes\n"), Tablet { on: false, touch: true });
        assert_eq!(parse_tablet("tablet onwards\n"), Tablet::default());
        assert_eq!(parse_rotation("locked yes\nsensor yes\n"), Rotation { locked: true, sensor: true });
        assert_eq!(parse_rotation("locked yes please\n"), Rotation::default());
    }
}

#[cfg(test)]
mod keyboard_code_tests {
    use super::parse_code;

    #[test]
    fn the_code_is_a_plain_word_with_perhaps_a_variant() {
        let of = |code: &str, variant: &str| Some((code.to_owned(), variant.to_owned()));
        assert_eq!(parse_code("us\n"), of("us", ""));
        assert_eq!(parse_code("pk"), of("pk", ""));
        assert_eq!(parse_code("us dvorak"), of("us", "dvorak"));
        assert_eq!(parse_code(""), None);
        assert_eq!(parse_code("us,pk"), None);
        assert_eq!(parse_code("../etc"), None);
        assert_eq!(parse_code("a very long layout name"), None);
        assert_eq!(parse_code("abcdefghijklmnopq"), None);
        assert_eq!(parse_code("us ../x"), None);
    }
}

/// What the lock screen may say of notifications, as the compositor last wrote it. `count` where nothing says so.
pub fn lock_notifications_mode() -> shell_model::lock_notes::Mode {
    runtime_file("zohara-lock-notifications")
        .and_then(|file| std::fs::read_to_string(file).ok())
        .and_then(|text| shell_model::lock_notes::Mode::parse(&text))
        .unwrap_or(shell_model::lock_notes::Mode::Count)
}

/// Puts the notes for the lock program in place (`zohara-lock-notes-$WAYLAND_DISPLAY` in the runtime directory): whole,
/// and readable by this user only. False when the file cannot be written.
pub fn write_lock_notes(text: &str) -> bool {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let Some(path) = runtime_file("zohara-lock-notes") else {
        return false;
    };
    let temporary = path.with_extension("new");
    // a left-over file keeps its old permissions when it is opened again, so it goes first
    let _ = fs::remove_file(&temporary);
    let written = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)
        .and_then(|mut file| file.write_all(text.as_bytes()));
    written.is_ok() && fs::rename(&temporary, &path).is_ok()
}

/// Whether the screen is locked, as the compositor last wrote it. False where no compositor says so.
pub fn locked() -> bool {
    runtime_file("zohara-locked")
        .and_then(|file| std::fs::read_to_string(file).ok())
        .and_then(|text| parse_on_off(&text))
        == Some(true)
}

/// The file's text: `on` or `off`.
pub fn parse_on_off(text: &str) -> Option<bool> {
    match text.trim() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

/// What a chosen Sleep should be: true when the compositor says "suspend-then-hibernate" (set, and the machine can).
pub fn sleep_then_hibernates() -> bool {
    runtime_file("zohara-sleep-mode")
        .and_then(|file| std::fs::read_to_string(file).ok())
        .is_some_and(|text| text.trim() == "suspend-then-hibernate")
}

/// The light set in software where there is no backlight, as the compositor last wrote it (20 to 100 percent). None when
/// there is no compositor to say so.
pub fn screen_dim_percent() -> Option<u8> {
    parse_screen_dim(&std::fs::read_to_string(runtime_file("zohara-screen-dim")?).ok()?)
}

/// The file's text: a number from 20 to 100.
pub fn parse_screen_dim(text: &str) -> Option<u8> {
    text.trim().parse::<u8>().ok().filter(|n| (20..=100).contains(n))
}

/// Asks the compositor for the light in software: `up`, `down`, or a percent from 20 to 100. False when it cannot be told.
pub fn screen_dim(word: &str) -> bool {
    send(&format!("screen-dim {word}"))
}

/// The light after one brightness key, as the compositor makes it (`dim::next`): a step of 10, from 20 to 100.
pub fn screen_dim_step(now: u8, up: bool) -> u8 {
    if up { now.saturating_add(10).min(100) } else { now.saturating_sub(10).max(20) }
}

/// The light after a Shift and brightness key: a step of 1, from 20 to 100.
pub fn screen_dim_fine(now: u8, up: bool) -> u8 {
    if up { now.saturating_add(1) } else { now.saturating_sub(1) }.clamp(20, 100)
}

/// The double-click time the person chose, in milliseconds. None when none is chosen or there is no compositor.
pub fn double_click() -> Option<u32> {
    parse_double_click(&std::fs::read_to_string(runtime_file("zohara-double-click")?).ok()?)
}

fn parse_double_click(text: &str) -> Option<u32> {
    text.trim().parse().ok().filter(|ms| (100..=2000).contains(ms))
}

/// Asks the compositor to set the night light (`Some`), or to toggle it (`None`). False when it cannot be told.
pub fn set_night_light(on: Option<bool>) -> bool {
    let word = match on {
        Some(true) => "on",
        Some(false) => "off",
        None => "toggle",
    };
    send(&format!("night-light {word}"))
}

/// Where the compositor lists the windows that asked for attention, to be watched for changes.
pub fn attention_file() -> Option<std::path::PathBuf> {
    runtime_file("zohara-attention")
}

/// The windows that asked for attention and have not been shown, as the compositor lists them: program id and title.
pub fn attention() -> Vec<(String, String)> {
    attention_file()
        .and_then(|path| fs::read_to_string(path).ok())
        .map(|text| parse_attention(&text))
        .unwrap_or_default()
}

/// The compositor's list: a line each, the program id, a tab, the title. Lines without a tab, or without a program id,
/// are left out; the list is cut at `MOST_ATTENTION`.
pub fn parse_attention(text: &str) -> Vec<(String, String)> {
    parse_windows(text, MOST_ATTENTION, false)
}

/// Where the compositor lists the windows of other desktops, to be watched for changes.
pub fn elsewhere_file() -> Option<std::path::PathBuf> {
    runtime_file("zohara-elsewhere")
}

/// The windows of other desktops, which the task list leaves out: none unless `[windows] taskbar_this_desktop`.
pub fn elsewhere() -> Vec<(String, String)> {
    elsewhere_file()
        .and_then(|path| fs::read_to_string(path).ok())
        .map(|text| parse_elsewhere(&text))
        .unwrap_or_default()
}

/// As [`parse_attention`], with a cap of its own, and a window with no program id is kept: it has a button too.
pub fn parse_elsewhere(text: &str) -> Vec<(String, String)> {
    parse_windows(text, MOST_ELSEWHERE, true)
}

fn parse_windows(text: &str, most: usize, unnamed: bool) -> Vec<(String, String)> {
    text.lines()
        .take(most)
        .filter_map(|line| {
            let (app, title) = line.split_once('\t')?;
            let app = bounded(app, MOST_NAME);
            (unnamed || !app.is_empty()).then(|| (app, shown_title(title)))
        })
        .collect()
}

/// Asks the compositor to take the next keyboard layout, as Super+Space does. False when it cannot be told.
pub fn next_keyboard_layout() -> bool {
    send("layout next")
}

/// Asks the compositor to start the area pick of Super+Shift+S: the screenshot button. False when it cannot be told.
pub fn screenshot_area() -> bool {
    send("screenshot-area")
}

/// Asks the compositor to open the colour picker (`zohara-shell --pick-colour`). False when it cannot be told.
pub fn pick_colour() -> bool {
    send("pick-colour")
}

/// Asks the compositor for a picture of the screen after this many seconds (0, 3 or 10). It takes this from the shell it
/// started and from nothing else. False when it cannot be told.
pub fn screenshot_after(seconds: u8) -> bool {
    send(&format!("screenshot {seconds}"))
}

/// Answers the compositor's picker for screen sharing (`shell_model::share::answer_line`). It takes this from the shell it
/// started and from nothing else. False when it cannot be told.
pub fn share_answer(serial: u64, chosen: Option<&shell_model::share::Source>) -> bool {
    send(&shell_model::share::answer_line(serial, chosen))
}

/// Asks the compositor to minimise every window, or to bring them back (what Super+D does). False when it cannot be told.
pub fn show_desktop() -> bool {
    send("show-desktop toggle")
}

/// Opens or closes the window overview, as Super+W does (the taskbar's Task View button). False when it cannot be told.
pub fn overview_toggle() -> bool {
    send("overview toggle")
}

/// The longest program id and title an end-task request carries: the compositor reads 256 bytes and refuses more.
const MOST_TASK_APP: usize = 90;
const MOST_TASK_TITLE: usize = 150;

/// `end-task APP [TITLE]`. None for an id that cannot be said, and for a title with nothing left of it: without one the
/// request would mean every window of the program.
fn end_task_line(app_id: &str, title: Option<&str>) -> Option<String> {
    if app_id.is_empty() || app_id.len() > MOST_TASK_APP || app_id.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let Some(title) = title else {
        return Some(format!("end-task {app_id}"));
    };
    let mut title: String = title.chars().map(|c| if c.is_control() || c == '\u{2028}' || c == '\u{2029}' { ' ' } else { c }).collect();
    title = title.trim().to_owned();
    while title.len() > MOST_TASK_TITLE {
        title.pop();
    }
    let title = title.trim_end();
    (!title.is_empty()).then(|| format!("end-task {app_id} {title}"))
}

/// Whether there is a compositor of ours to ask for a program to be ended.
pub fn can_end_task() -> bool {
    runtime_file("zohara-control").is_some_and(|path| path.exists())
}

/// Asks the compositor to end the program of the windows with this id, or of the one with this title too. False when
/// that cannot be asked.
pub fn end_task(app_id: &str, title: Option<&str>) -> bool {
    end_task_line(app_id, title).is_some_and(|line| send(&line))
}

/// Peeks at the window with this capture identifier (the others are seen through), or stops with `None`: the taskbar's
/// thumbnails. False when it cannot be told.
pub fn peek(identifier: Option<&str>) -> bool {
    send(&shell_model::thumbs::peek_line(identifier))
}

/// The size of all text, as the compositor last wrote it (`zohara-text-size`). `set` is whether a person chose it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextSize {
    pub factor: f64,
    pub set: bool,
}

/// The text size in use, as the compositor last wrote it. None when there is no compositor to say so.
pub fn text_size() -> Option<TextSize> {
    parse_text_size(&std::fs::read_to_string(runtime_file("zohara-text-size")?).ok()?)
}

/// The state file's text: the size (a factor, then the word `set` or `default`), a line each.
pub fn parse_text_size(text: &str) -> Option<TextSize> {
    let mut lines = text.lines();
    let factor: f64 = lines.next()?.trim().parse().ok()?;
    let set = match lines.next()?.trim() {
        "set" => true,
        "default" => false,
        _ => return None,
    };
    // the compositor's own range: anything outside it is not a size
    ((0.8..=2.0).contains(&factor)).then_some(TextSize { factor, set })
}

/// Asks the compositor to use this size of all text (a factor from 0.8 to 2). False when it cannot be told.
pub fn set_text_size(factor: f64) -> bool {
    send(&format!("text-scale {factor:.2}"))
}

/// The control-socket names of the accessibility switches (`access.rs` in the compositor).
pub const SWITCHES: [&str; 6] = ["sticky-keys", "slow-keys", "bounce-keys", "mouse-keys", "locate-pointer", "shake-pointer"];
/// The colour filters by the names the compositor takes (`colour.rs`), `off` first.
pub const FILTERS: [&str; 6] = ["off", "invert", "grey", "protanopia", "deuteranopia", "tritanopia"];
/// The most magnifier steps (`magnify::STEPS` in the compositor).
pub const MAGNIFIER_STEPS: u8 = 8;

/// The accessibility choices as the compositor last wrote them (`zohara-access`). None when there is no compositor to
/// say so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Access {
    /// The switches, by `SWITCHES`' order.
    pub switches: [bool; 6],
    pub animations: bool,
    /// The magnifier's step: 0 is off.
    pub magnifier: u8,
    /// The colour filter's name, one of `FILTERS`.
    pub colour_filter: String,
}

impl Access {
    /// Whether one of the options that help is on: a switch, the magnifier, or a colour filter. Animations and the text
    /// size are not counted.
    pub fn any_on(&self) -> bool {
        self.switches.iter().any(|on| *on) || self.magnifier > 0 || self.colour_filter != "off"
    }
}

/// The accessibility choices in use, as the compositor last wrote them.
pub fn access() -> Option<Access> {
    parse_access(&std::fs::read_to_string(runtime_file("zohara-access")?).ok()?)
}

/// The state file's text: a line for each switch (`sticky-keys on`), then `magnifier N`, `colour-filter NAME` and
/// `animations on|off`. A file without every switch, or with a value out of range, is no answer.
pub fn parse_access(text: &str) -> Option<Access> {
    let mut switches = [None; 6];
    let mut animations = None;
    let mut magnifier = None;
    let mut colour_filter = None;
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let (Some(name), Some(value), None) = (words.next(), words.next(), words.next()) else {
            continue;
        };
        if let Some(i) = SWITCHES.iter().position(|s| *s == name) {
            switches[i] = parse_on_off(value);
        } else if name == "animations" {
            animations = parse_on_off(value);
        } else if name == "magnifier" {
            magnifier = value.parse::<u8>().ok().filter(|n| *n <= MAGNIFIER_STEPS);
        } else if name == "colour-filter" {
            colour_filter = FILTERS.iter().find(|f| **f == value).map(|f| (*f).to_owned());
        }
    }
    let mut on = [false; 6];
    for (slot, found) in on.iter_mut().zip(switches) {
        *slot = found?;
    }
    Some(Access { switches: on, animations: animations?, magnifier: magnifier?, colour_filter: colour_filter? })
}

/// Turns one of the switches on or off, by its socket name (`SWITCHES`). False when it cannot be told, or the name is none.
pub fn set_switch(name: &str, on: bool) -> bool {
    SWITCHES.contains(&name) && send(&format!("{name} {}", if on { "on" } else { "off" }))
}

/// One magnifier step more, one less, or off (`in`, `out`, `off`). False when it cannot be told.
pub fn set_magnifier(word: &str) -> bool {
    matches!(word, "in" | "out" | "off") && send(&format!("magnifier {word}"))
}

/// Chooses a colour filter by its name (`FILTERS`). False when it cannot be told, or the name is none.
pub fn set_colour_filter(name: &str) -> bool {
    FILTERS.contains(&name) && send(&format!("colour-filter {name}"))
}

/// Animations on or off, kept by the compositor for the next start. False when it cannot be told.
pub fn set_animations(on: bool) -> bool {
    send(if on { "animations on" } else { "animations off" })
}

/// What the compositor says about its settings file; empty while all of it is used
/// (`shell_model::settings_notice::parse` reads it). None when there is no compositor to say so.
pub fn settings_notice() -> Option<String> {
    fs::read_to_string(runtime_file("zohara-settings-notice")?).ok()
}

/// The shortcuts in use, as the compositor lists them (`shell_model::shortcuts::parse` reads it).
pub fn shortcuts() -> Option<String> {
    fs::read_to_string(runtime_file("zohara-shortcuts")?).ok()
}

/// The ways a wallpaper can lie on the screen: the compositor's word, and what the wallpaper window says.
pub const WALLPAPER_FITS: [(&str, &str); 5] = [
    ("fill", "Fill the screen"),
    ("fit", "Fit inside the screen"),
    ("stretch", "Stretch"),
    ("center", "Center"),
    ("tile", "Tile"),
];

/// What one screen shows now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wallpaper {
    /// Its connector.
    pub screen: String,
    /// The place of its way to lie in `WALLPAPER_FITS`.
    pub fit: usize,
    pub picture: String,
}

/// What the screens show, as the compositor last wrote it. Empty when there is no wallpaper, or no compositor.
pub fn wallpapers() -> Vec<Wallpaper> {
    runtime_file("zohara-wallpaper").and_then(|file| fs::read_to_string(file).ok()).map(|text| parse_wallpapers(&text)).unwrap_or_default()
}

/// The file's text: a line a screen, its connector, the word for how it lies and the picture, with a tab between.
fn parse_wallpapers(text: &str) -> Vec<Wallpaper> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let (screen, fit, picture) = (parts.next()?, parts.next()?, parts.next()?);
            let fit = WALLPAPER_FITS.iter().position(|(word, _)| *word == fit)?;
            (!screen.is_empty() && !picture.is_empty()).then(|| Wallpaper { screen: screen.to_owned(), fit, picture: picture.to_owned() })
        })
        .collect()
}

/// Asks the compositor for another wallpaper on one screen (its connector) or on every one (`None`). What is left out
/// stays as it is. False when it cannot be told.
pub fn set_wallpaper(screen: Option<&str>, fit: Option<&str>, picture: Option<&Path>) -> bool {
    wallpaper_line(screen, fit, picture).is_some_and(|line| send(&line))
}

/// Takes the wallpaper of the settings file again. False when it cannot be told.
pub fn reset_wallpaper() -> bool {
    send("wallpaper reset")
}

/// `wallpaper SCREEN FIT PATH`, as the compositor's `wallpaper_choice::Ask` reads it. None for what cannot be said in
/// one line.
fn wallpaper_line(screen: Option<&str>, fit: Option<&str>, picture: Option<&Path>) -> Option<String> {
    let screen = screen.unwrap_or("*");
    let fit = fit.unwrap_or("-");
    let picture = match picture {
        Some(path) => path.to_str()?,
        None => "",
    };
    let odd = |text: &str| text.chars().any(char::is_control);
    let known = fit == "-" || WALLPAPER_FITS.iter().any(|(word, _)| *word == fit);
    let bad = screen.is_empty() || screen.contains(' ') || odd(screen) || odd(picture) || !(picture.is_empty() || picture.starts_with('/'));
    (known && !bad).then(|| format!("wallpaper {screen} {fit} {picture}"))
}

/// The keyboard layouts in use: how many there are, the mark for the one in use (two letters) and its full name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyboardLayout {
    pub count: usize,
    pub mark: String,
    pub name: String,
}

/// The layout file's text: the number of layouts, the mark and the name, one a line. Whatever is longer than the
/// bar can show is cut, and control characters are dropped: the name is text a program does not choose for us.
pub fn parse_layout(text: &str) -> Option<KeyboardLayout> {
    let mut lines = text.lines();
    let count: usize = lines.next()?.trim().parse().ok()?;
    let mark = bounded(lines.next()?, MARK_CHARS);
    let name = bounded(lines.next()?, NAME_CHARS);
    (count > 0 && !mark.is_empty() && !name.is_empty()).then_some(KeyboardLayout { count, mark, name })
}

const MARK_CHARS: usize = 4;
const NAME_CHARS: usize = 64;

fn bounded(text: &str, most: usize) -> String {
    text.trim().chars().filter(|c| !c.is_control()).take(most).collect()
}

fn send(line: &str) -> bool {
    // the compositor's own shell asks on its private line, which no other program can take the place of
    if let Some(sent) = heard(|link| link.socket.send(line.as_bytes()).is_ok()) {
        return sent;
    }
    let (Some(path), Ok(socket)) = (runtime_file("zohara-control"), UnixDatagram::unbound()) else {
        return false;
    };
    socket.send_to(line.as_bytes(), path).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one test of the line, which is the process's own.
    #[test]
    fn the_private_line_is_heard_and_asked_on() {
        let (compositor, shell) = UnixDatagram::pair().unwrap();
        adopt_link(shell.into());
        assert!(!sharing().any() && !recording().any() && !bars_covered());
        for line in ["sharing\nscreen\n", "recording\nrecord on 5 mic\n", "covered\nyes", "nonsense"] {
            compositor.send(line.as_bytes()).unwrap();
        }
        assert!(sharing().screen && recording().mic() && bars_covered());
        compositor.send(b"sharing\n").unwrap();
        assert!(!sharing().any() && recording().any(), "what is said of one leaves the other");
        assert!(share_stop());
        let mut buffer = [0u8; 64];
        let n = compositor.recv(&mut buffer).unwrap();
        assert_eq!(&buffer[..n], b"share-stop");
        *LINK.lock().unwrap() = None;
    }

    #[test]
    fn an_end_task_request_fits_and_never_widens() {
        assert_eq!(end_task_line("foot", None).as_deref(), Some("end-task foot"));
        assert_eq!(end_task_line("foot", Some(" a\nb title ")).as_deref(), Some("end-task foot a b title"));
        let long = end_task_line(&"a".repeat(90), Some(&"é".repeat(400))).unwrap();
        assert!(long.len() <= 255, "{}", long.len());
        for (app, title) in [("", None), ("two words", None), ("foot", Some("")), ("foot", Some(" \t "))] {
            assert_eq!(end_task_line(app, title), None, "{app:?} {title:?}");
        }
        assert_eq!(end_task_line(&"a".repeat(91), None), None);
    }

    #[test]
    fn the_files_are_those_of_this_compositor() {
        let dir = Path::new("/run/user/1000");
        let want = Some(PathBuf::from("/run/user/1000/zohara-control-wayland-1"));
        assert_eq!(named(dir, "zohara-control", "wayland-1"), want);
        assert_eq!(named(dir, "zohara-control", "/run/user/1000/wayland-1"), want);
        assert_eq!(named(dir, "zohara-control", ""), None);
    }

    #[test]
    fn what_the_screens_show_is_read() {
        let got = parse_wallpapers("DP-1\ttile\t/a b.png\nbad line\nDP-2\tsideways\t/a.png\n");
        assert_eq!(got, [Wallpaper { screen: "DP-1".into(), fit: 4, picture: "/a b.png".into() }]);
    }

    #[test]
    fn a_wallpaper_is_asked_for_in_one_line() {
        let sea = Path::new("/home/a/My Pictures/sea.jpg");
        assert_eq!(wallpaper_line(None, None, Some(sea)).as_deref(), Some("wallpaper * - /home/a/My Pictures/sea.jpg"));
        assert_eq!(wallpaper_line(Some("DP-1"), Some("tile"), None).as_deref(), Some("wallpaper DP-1 tile "));
        assert_eq!(wallpaper_line(Some("D P"), None, Some(sea)), None);
        assert_eq!(wallpaper_line(None, Some("sideways"), None), None);
        assert_eq!(wallpaper_line(None, None, Some(Path::new("sea.jpg"))), None);
        assert_eq!(wallpaper_line(None, None, Some(Path::new("/a\nb.jpg"))), None);
    }

    #[test]
    fn the_layout_file_is_read() {
        assert_eq!(
            parse_layout("2\nEN\nEnglish (US)\n"),
            Some(KeyboardLayout { count: 2, mark: "EN".into(), name: "English (US)".into() })
        );
        assert_eq!(parse_layout("0\nEN\nEnglish (US)\n"), None, "no layout is no answer");
        assert_eq!(parse_layout("two\nEN\nEnglish\n"), None);
        assert_eq!(parse_layout("2\nEN\n"), None, "a missing name is refused");
        assert_eq!(parse_layout(""), None);
    }

    #[test]
    fn a_long_or_odd_layout_name_is_cut() {
        let long = format!("2\nUR\n{}\n", "x".repeat(200));
        assert_eq!(parse_layout(&long).unwrap().name.chars().count(), NAME_CHARS);
        let marked = parse_layout("2\nE\u{1b}NGLISH\nUrdu\u{7}\n").unwrap();
        assert_eq!(marked.mark, "ENGL", "at most four characters, no control characters");
        assert_eq!(marked.name, "Urdu");
    }

    #[test]
    fn the_text_size_file_is_read_within_the_range() {
        assert_eq!(parse_text_size("1.25\nset\n"), Some(TextSize { factor: 1.25, set: true }));
        assert_eq!(parse_text_size("1.00\ndefault\n"), Some(TextSize { factor: 1.0, set: false }));
        assert_eq!(parse_text_size("3.0\nset\n"), None, "above the largest");
        assert_eq!(parse_text_size("nan\nset\n"), None);
        assert_eq!(parse_text_size("1.25\nperhaps\n"), None);
        assert_eq!(parse_text_size("1.25\n"), None, "the word is missing");
        assert_eq!(parse_text_size(""), None);
    }

    #[test]
    fn the_accessibility_file_is_read_whole_or_not_at_all() {
        let text = "sticky-keys on\nslow-keys off\nbounce-keys off\nmouse-keys off\nlocate-pointer on\nshake-pointer off\nmagnifier 3\ncolour-filter grey\nanimations off\n";
        assert_eq!(
            parse_access(text),
            Some(Access {
                switches: [true, false, false, false, true, false],
                animations: false,
                magnifier: 3,
                colour_filter: "grey".into(),
            })
        );
        assert!(parse_access(text).is_some_and(|a| a.any_on()));
        let missing = text.replace("mouse-keys off\n", "");
        assert_eq!(parse_access(&missing), None, "a switch that is not named is no answer");
        assert_eq!(parse_access(&text.replace("magnifier 3", "magnifier 9")), None, "a step above the most");
        assert_eq!(parse_access(&text.replace("grey", "sepia")), None, "an unknown filter");
        assert_eq!(parse_access(&text.replace("animations off", "animations sometimes")), None);
        assert_eq!(parse_access(""), None);
    }

    #[test]
    fn the_options_that_help_are_on_when_one_is() {
        let mut a = parse_access("sticky-keys off\nslow-keys off\nbounce-keys off\nmouse-keys off\nlocate-pointer off\nshake-pointer off\nmagnifier 0\ncolour-filter off\nanimations on\n").unwrap();
        assert!(!a.any_on());
        a.animations = false;
        assert!(!a.any_on(), "animations are not an option that helps the panel show itself");
        a.colour_filter = "invert".into();
        assert!(a.any_on());
        a.colour_filter = "off".into();
        a.magnifier = 1;
        assert!(a.any_on());
    }

    #[test]
    fn only_known_names_and_words_are_sent() {
        // these return false without sending anything when the name is not one of ours
        assert!(!set_switch("sticky-keys; rm -rf", true));
        assert!(!set_switch("magnifier", true));
        assert!(!set_magnifier("bigger"));
        assert!(!set_colour_filter("sepia"));
    }

    #[test]
    fn the_night_light_file_is_read() {
        assert_eq!(parse_on_off("on\n"), Some(true));
        assert_eq!(parse_on_off("off"), Some(false));
        assert_eq!(parse_on_off(""), None);
        assert_eq!(parse_on_off("maybe"), None);
    }

    #[test]
    fn the_attention_list_is_read_by_program_and_title() {
        let text = "firefox\tMail\norg.example.Odd\tA title\n\tno program\nno tab here\nfirefox\t Spaced \n";
        assert_eq!(
            parse_attention(text),
            vec![
                ("firefox".to_owned(), "Mail".to_owned()),
                ("org.example.Odd".to_owned(), "A title".to_owned()),
                ("firefox".to_owned(), " Spaced ".to_owned()),
            ]
        );
    }

    #[test]
    fn the_attention_list_is_cut_and_its_text_is_bounded() {
        let many: String = (0..MOST_ATTENTION + 5).map(|n| format!("app{n}\tt\n")).collect();
        assert_eq!(parse_attention(&many).len(), MOST_ATTENTION);
        let long = format!("a\t{}\n", "x".repeat(MOST_NAME * 2));
        assert_eq!(parse_attention(&long)[0].1.chars().count(), MOST_NAME);
    }
}

#[cfg(test)]
mod screen_dim_tests {
    use super::{parse_double_click, parse_screen_dim, screen_dim_fine, screen_dim_step};

    #[test]
    fn the_double_click_file_is_a_time_or_nothing() {
        assert_eq!(parse_double_click("1200\n"), Some(1200));
        for bad in ["unset\n", "99", "2001", "", "-5"] {
            assert_eq!(parse_double_click(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_software_light_file_says_a_percent_from_20_to_100() {
        assert_eq!(parse_screen_dim("55\n"), Some(55));
        assert_eq!(parse_screen_dim("100"), Some(100));
        assert_eq!(parse_screen_dim("20"), Some(20));
        assert_eq!(parse_screen_dim("19"), None);
        assert_eq!(parse_screen_dim("101"), None);
        assert_eq!(parse_screen_dim("dark"), None);
    }

    #[test]
    fn a_brightness_key_moves_the_predicted_light_by_ten_within_the_range() {
        assert_eq!(screen_dim_step(100, true), 100);
        assert_eq!(screen_dim_step(100, false), 90);
        assert_eq!(screen_dim_step(25, false), 20);
        assert_eq!(screen_dim_step(95, true), 100);
        assert_eq!(screen_dim_fine(50, false), 49);
        assert_eq!(screen_dim_fine(50, true), 51);
        assert_eq!(screen_dim_fine(20, false), 20);
        assert_eq!(screen_dim_fine(100, true), 100);
    }
}

#[cfg(test)]
mod touchscreen_tests {
    use super::{TouchScreen, parse_touchscreen};

    #[test]
    fn the_touch_screen_facts_are_read() {
        assert_eq!(parse_touchscreen("on yes\npresent yes\n"), TouchScreen { on: true, present: true });
        assert_eq!(parse_touchscreen("on no\npresent yes\n"), TouchScreen { on: false, present: true });
        assert_eq!(parse_touchscreen("on yes please\n"), TouchScreen::default());
        assert_eq!(parse_touchscreen(""), TouchScreen::default());
    }
}

#[cfg(test)]
mod elsewhere_tests {
    use super::*;

    #[test]
    fn the_windows_of_other_desktops_are_read_with_their_own_cap() {
        assert_eq!(parse_elsewhere("a\tOne\n\tNameless\nbroken line\n"), vec![("a".into(), "One".into()), (String::new(), "Nameless".into())]);
        let many: String = (0..MOST_ELSEWHERE + 9).map(|n| format!("a{n}\tt\n")).collect();
        assert_eq!(parse_elsewhere(&many).len(), MOST_ELSEWHERE);
        assert!(parse_elsewhere("").is_empty());
    }
}
