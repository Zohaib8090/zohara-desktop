//! Sound, screen light, battery, Wi-Fi, Bluetooth and power mode, asked of the programs that manage them
//! (`wpctl`, `nmcli`, `bluetoothctl`, `powerprofilesctl`, `logind`, `/sys`). Every call may take a while: make it
//! off the thread that draws.

use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use crate::network;

pub const SINK: &str = "@DEFAULT_AUDIO_SINK@";
pub const SOURCE: &str = "@DEFAULT_AUDIO_SOURCE@";
/// One step of a key, in percent.
pub const STEP: u32 = 5;
/// The step with Shift, in percent.
pub const FINE_STEP: u32 = 1;
/// The longest a program of the settings may run (nmcli's own wait is 20 seconds): a stuck one must not hold the panel.
pub(crate) const LIMIT: Duration = Duration::from_secs(30);

/// What a program printed, if it ran, succeeded and did so within `LIMIT`.
pub(crate) fn output(program: &str, args: &[&str]) -> Option<String> {
    output_within(program, args, LIMIT)
}

/// What a program printed, if it ran, succeeded and finished within `limit`; it is stopped when it does not. Its
/// output is read while it runs, so a long listing cannot fill the pipe and stall it.
pub(crate) fn output_within(program: &str, args: &[&str], limit: Duration) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut pipe = child.stdout.take()?;
    let reader = thread::spawn(move || {
        let mut text = Vec::new();
        let _ = pipe.read_to_end(&mut text);
        text
    });
    let ok = wait_within(&mut child, limit);
    let text = reader.join().unwrap_or_default();
    ok.then(|| String::from_utf8_lossy(&text).into_owned())
}

/// Waits for a child to exit successfully within `limit`. A child still running after that is killed.
pub(crate) fn wait_within(child: &mut Child, limit: Duration) -> bool {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if started.elapsed() < limit => thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

/// Held by a test while it starts a program: a test that counts this process's child processes then sees only its own.
#[cfg(test)]
pub(crate) static PROGRAM_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) fn done(program: &str, args: &[&str]) -> bool {
    output(program, args).is_some()
}

#[cfg(test)]
mod limit_tests {
    use super::*;

    #[test]
    fn a_program_that_runs_too_long_is_stopped() {
        let _program = crate::system::PROGRAM_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let started = Instant::now();
        assert_eq!(output_within("/bin/sh", &["-c", "sleep 5"], Duration::from_millis(200)), None);
        assert!(started.elapsed() < Duration::from_secs(4), "stopped at the limit, not after the sleep");
    }

    #[test]
    fn a_program_in_time_gives_its_output_and_a_failure_gives_none() {
        let _program = crate::system::PROGRAM_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(output_within("/bin/sh", &["-c", "echo hi"], LIMIT).as_deref(), Some("hi\n"));
        assert_eq!(output_within("/bin/sh", &["-c", "echo no; exit 3"], LIMIT), None);
        assert_eq!(output_within("/no/such/program", &[], LIMIT), None);
    }

    #[test]
    fn a_long_output_is_read_while_the_program_runs() {
        let _program = crate::system::PROGRAM_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let text = output_within("/bin/sh", &["-c", "head -c 300000 /dev/zero"], LIMIT);
        assert_eq!(text.map(|t| t.len()), Some(300_000));
    }
}

// ---------------------------------------------------------------------------
// Sound
// ---------------------------------------------------------------------------

/// `wpctl get-volume` prints `Volume: 0.40` or `Volume: 0.40 [MUTED]`.
fn parse_volume(text: &str) -> Option<(u8, bool)> {
    let value: f64 = text
        .strip_prefix("Volume:")?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let percent = (value * 100.0).round().clamp(0.0, f64::from(BOOSTED)) as u8;
    Some((percent, text.contains("[MUTED]")))
}

/// The level and whether it is muted.
pub fn volume(id: &str) -> Option<(u8, bool)> {
    volume_of(id, &output("wpctl", &["get-volume", id])?)
}

/// Only the output is read above 100: a microphone with more gain than that shows as full, as it always did.
fn volume_of(id: &str, text: &str) -> Option<(u8, bool)> {
    let (percent, muted) = parse_volume(text)?;
    Some((percent.min(volume_cap(id, true)), muted))
}

pub fn set_volume(id: &str, percent: u8) -> bool {
    done("wpctl", &["set-volume", id, &format!("{}%", percent.min(volume_cap(id, volume_boost())))])
}

pub fn step_volume(id: &str, up: bool, step: u32) -> bool {
    let args = step_args(id, up, step, volume_boost());
    done("wpctl", &args.iter().map(String::as_str).collect::<Vec<_>>())
}

fn step_args(id: &str, up: bool, step: u32, boost: bool) -> [String; 5] {
    let by = format!("{step}%{}", if up { '+' } else { '-' });
    let limit = format!("{:.1}", f64::from(volume_cap(id, boost)) / 100.0);
    ["set-volume".into(), "-l".into(), limit, id.into(), by]
}

/// The most the output's volume goes to with "Allow volume above 100%" on.
pub const BOOSTED: u8 = 150;

/// The most a level may be set to. Only the output can be boosted, never a microphone.
fn volume_cap(id: &str, boost: bool) -> u8 {
    if boost && id == SINK { BOOSTED } else { 100 }
}

/// Its being there allows the output above 100%. It outlasts a restart.
fn boost_file() -> Option<PathBuf> {
    Some(state_home()?.join("zohara/volume-boost"))
}

pub fn volume_boost() -> bool {
    boost_file().is_some_and(|file| file.exists())
}

/// Switching it off brings a level above 100% back to 100%. False when the file could not be changed.
pub fn set_volume_boost(on: bool) -> bool {
    let Some(file) = boost_file() else { return false };
    if on {
        let made = file.parent().map_or(Ok(()), std::fs::create_dir_all);
        return made.and_then(|()| std::fs::write(&file, b"")).is_ok();
    }
    if std::fs::remove_file(&file).is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound) {
        return false;
    }
    !volume(SINK).is_some_and(|(percent, _)| percent > 100) || set_volume(SINK, 100)
}

pub fn set_muted(id: &str, muted: bool) -> bool {
    done("wpctl", &["set-mute", id, if muted { "1" } else { "0" }])
}

pub fn toggle_muted(id: &str) -> bool {
    done("wpctl", &["set-mute", id, "toggle"])
}

/// A name from a program or a device, made safe to show: no control characters, at most `max` characters.
pub fn plain(text: &str, max: usize) -> String {
    let clean: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    clean.trim().chars().take(max).collect()
}

/// A name that is passed to `pactl` as an argument: one word, never a flag, not too long.
fn word(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 256
        && !text.starts_with('-')
        && text.chars().all(|c| !c.is_control() && !c.is_whitespace())
}

/// A port's name as an argument. Unlike a device's it may have spaces (`[Out] Speaker`, as ALSA's use-case profiles
/// name them); it is one argument all the same, and never a flag.
fn port_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 256
        && !text.starts_with('-')
        && text.chars().all(|c| !c.is_control())
}

/// A port of a device: a headphone jack, the speakers, a front microphone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Port {
    /// What `pactl` calls it (`analog-output-speaker`): what the calls name.
    pub id: String,
    /// What a person calls it.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// What `pactl` calls it.
    pub id: String,
    /// What a person calls it.
    pub name: String,
    pub in_use: bool,
    /// The device's number (`Sink #3`): what a program's stream is moved to.
    pub index: u32,
    pub ports: Vec<Port>,
    /// The port in use, if pactl says.
    pub port: Option<String>,
}

/// `analog-output-speaker: Speakers (type: Speaker, priority: 10000, availability unknown)`, one port of a device.
fn parse_port(line: &str) -> Option<Port> {
    let (id, rest) = line.split_once(": ")?;
    if !port_id(id) {
        return None;
    }
    let name = plain(rest.split(" (type:").next().unwrap_or(rest), 80);
    Some(Port {
        id: id.to_owned(),
        name: if name.is_empty() { id.to_owned() } else { name },
    })
}

/// Keeps a device that has a name pactl can use, and says whether it is the one in use.
fn finish_device(found: &mut Vec<Output>, device: Option<Output>, current: &str) {
    if let Some(mut device) = device.filter(|d| word(&d.id)) {
        device.in_use = device.id == current.trim();
        if device.name.is_empty() {
            device.name = device.id.clone();
        }
        found.push(device);
    }
}

/// From `pactl list sinks` or `pactl list sources` (in English): each device's number, `Name:`, `Description:`,
/// its ports and the one in use. A device's ports are the lines indented under its `Ports:` line.
fn parse_outputs(list: &str, current: &str) -> Vec<Output> {
    let mut found = Vec::new();
    let mut device: Option<Output> = None;
    // the indentation of `Ports:` while its list goes on
    let mut ports_at: Option<usize> = None;
    for raw in list.lines() {
        let line = raw.trim();
        let indent = raw.len() - raw.trim_start().len();
        if let Some(at) = ports_at {
            if indent > at && !line.is_empty() {
                if let (Some(device), Some(port)) = (device.as_mut(), parse_port(line)) {
                    device.ports.push(port);
                }
                continue;
            }
            ports_at = None;
        }
        if line.starts_with("Sink #") || line.starts_with("Source #") {
            finish_device(&mut found, device.take(), current);
            let number = line.rsplit('#').next().and_then(|n| n.trim().parse().ok());
            device = number.map(|index| Output {
                id: String::new(),
                name: String::new(),
                in_use: false,
                index,
                ports: Vec::new(),
                port: None,
            });
        } else if let Some(name) = line.strip_prefix("Name: ") {
            if let Some(device) = device.as_mut() {
                device.id = name.trim().to_owned();
            }
        } else if let Some(text) = line.strip_prefix("Description: ") {
            if let Some(device) = device.as_mut() {
                device.name = plain(text, 120);
            }
        } else if line == "Ports:" {
            ports_at = Some(indent);
        } else if let Some(port) = line.strip_prefix("Active Port: ") {
            if let Some(device) = device.as_mut() {
                device.port = Some(port.trim().to_owned()).filter(|p| port_id(p));
            }
        }
    }
    finish_device(&mut found, device.take(), current);
    found
}

/// Where sound can go: speakers, headphones, a screen's speakers.
pub fn outputs() -> Vec<Output> {
    let current = output("pactl", &["get-default-sink"]).unwrap_or_default();
    output("pactl", &["list", "sinks"])
        .map(|list| parse_outputs(&list, &current))
        .unwrap_or_default()
}

/// The name of the output that sound plays on now: the notice of a volume key says which one is meant.
pub fn default_output_name() -> Option<String> {
    outputs().into_iter().find(|o| o.in_use).map(|o| o.name)
}

pub fn use_output(id: &str) -> bool {
    word(id) && done("pactl", &["set-default-sink", id])
}

/// Sets the port of an output or a microphone (`set-sink-port` or `set-source-port`).
fn use_port(command: &str, device: &str, port: &str) -> bool {
    word(device) && port_id(port) && done("pactl", &[command, device, port])
}

pub fn use_output_port(device: &str, port: &str) -> bool {
    use_port("set-sink-port", device, port)
}

pub fn use_source_port(device: &str, port: &str) -> bool {
    use_port("set-source-port", device, port)
}

/// Where sound comes from: the microphones. A sink's monitor (what a program hears back) is not one.
fn parse_sources(list: &str, current: &str) -> Vec<Output> {
    parse_outputs(list, current)
        .into_iter()
        .filter(|o| !o.id.ends_with(".monitor"))
        .collect()
}

pub fn sources() -> Vec<Output> {
    let current = output("pactl", &["get-default-source"]).unwrap_or_default();
    output("pactl", &["list", "sources"])
        .map(|list| parse_sources(&list, &current))
        .unwrap_or_default()
}

pub fn use_source(id: &str) -> bool {
    word(id) && done("pactl", &["set-default-source", id])
}

/// A program that plays sound: one stream (`pactl list sink-inputs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// pactl's number for the stream: what the calls name.
    pub index: u32,
    /// What the program calls itself, or its track.
    pub name: String,
    /// The icon's name in the icon theme, when the program gave one that is safe to look up.
    pub icon: Option<String>,
    pub volume: u8,
    pub muted: bool,
    /// The number of the output it plays on.
    pub sink: Option<u32>,
}

/// How many programs are listed at most: a long list is cut, not drawn.
const MAX_PROGRAMS: usize = 64;

/// The first channel's level in `Volume:` text: `front-left: 65536 / 40% / -20.00 dB, ...`.
fn percent_in(text: &str) -> Option<u8> {
    let value: u32 = text
        .split('/')
        .map(str::trim)
        .find_map(|part| part.strip_suffix('%'))?
        .trim()
        .parse()
        .ok()?;
    Some(value.min(100) as u8)
}

/// An icon name is letters, digits, `-`, `_` and `.`: anything else is not looked up.
fn icon_name(text: &str) -> Option<String> {
    let ok = (1..=64).contains(&text.len())
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    ok.then(|| text.to_owned())
}

/// A property's value in `pactl` output: `application.name = "VLC"`.
fn property(line: &str, key: &str) -> Option<String> {
    let value = line.strip_prefix(key)?.strip_prefix(" = ")?;
    Some(value.trim().trim_matches('"').to_owned())
}

type Stream = (Program, Option<String>, Option<String>);

fn finish_stream(found: &mut Vec<Program>, stream: Option<Stream>) {
    let Some((mut program, app, track)) = stream else {
        return;
    };
    if found.len() >= MAX_PROGRAMS {
        return;
    }
    let name = plain(&app.or(track).unwrap_or_default(), 80);
    program.name = if name.is_empty() {
        "Program".to_owned()
    } else {
        name
    };
    found.push(program);
}

/// The streams in `pactl list sink-inputs`: each one's number, its output, level, mute and the program's name and icon.
fn parse_programs(list: &str) -> Vec<Program> {
    let mut found = Vec::new();
    let mut now: Option<Stream> = None;
    for raw in list.lines() {
        let line = raw.trim();
        if let Some(number) = line.strip_prefix("Sink Input #") {
            finish_stream(&mut found, now.take());
            now = number.trim().parse().ok().map(|index| {
                let program = Program {
                    index,
                    name: String::new(),
                    icon: None,
                    volume: 0,
                    muted: false,
                    sink: None,
                };
                (program, None, None)
            });
            continue;
        }
        let Some((program, app, track)) = now.as_mut() else {
            continue;
        };
        if let Some(sink) = line.strip_prefix("Sink: ") {
            program.sink = sink.trim().parse().ok();
        } else if let Some(value) = line.strip_prefix("Mute: ") {
            program.muted = value.trim() == "yes";
        } else if let Some(text) = line.strip_prefix("Volume: ") {
            program.volume = percent_in(text).unwrap_or(program.volume);
        } else if let Some(value) = property(line, "application.name") {
            *app = Some(value);
        } else if let Some(value) = property(line, "media.name") {
            *track = Some(value);
        } else if let Some(value) = property(line, "application.icon_name") {
            program.icon = icon_name(&value);
        }
    }
    finish_stream(&mut found, now.take());
    found
}

/// The programs that play sound now, in the order pactl lists them.
pub fn programs() -> Vec<Program> {
    output("pactl", &["list", "sink-inputs"])
        .map(|list| parse_programs(&list))
        .unwrap_or_default()
}

/// Sets one program's level. Only a number is passed: a name from a program never reaches a command.
pub fn set_program_volume(index: u32, percent: u8) -> bool {
    done(
        "pactl",
        &[
            "set-sink-input-volume",
            &index.to_string(),
            &format!("{}%", percent.min(100)),
        ],
    )
}

pub fn set_program_muted(index: u32, muted: bool) -> bool {
    done(
        "pactl",
        &[
            "set-sink-input-mute",
            &index.to_string(),
            if muted { "1" } else { "0" },
        ],
    )
}

/// Moves one program to another output, by the outputs' numbers. PipeWire's server sometimes answers "done" and leaves
/// the program where it was, so where it plays is read afterwards and the move is asked again.
pub fn move_program(index: u32, sink: u32) -> bool {
    move_until(
        sink,
        || {
            done(
                "pactl",
                &["move-sink-input", &index.to_string(), &sink.to_string()],
            )
        },
        || {
            std::thread::sleep(Duration::from_millis(60));
            programs()
                .into_iter()
                .find(|program| program.index == index)
                .map(|program| program.sink)
        },
    )
}

/// Asks for a move up to three times and looks up to five times after each. `place` gives where the program plays:
/// `None` when it is gone, which leaves nothing to move.
fn move_until(
    sink: u32,
    mut ask: impl FnMut() -> bool,
    mut place: impl FnMut() -> Option<Option<u32>>,
) -> bool {
    for _ in 0..3 {
        if !ask() {
            return false;
        }
        for _ in 0..5 {
            match place() {
                None => return true,
                Some(now) if now == Some(sink) => return true,
                Some(_) => {}
            }
        }
    }
    false
}

#[cfg(test)]
mod move_tests {
    use super::move_until;
    use std::cell::Cell;

    #[test]
    fn a_move_that_the_server_ignored_is_asked_again() {
        let asked = Cell::new(0);
        let ask = || {
            asked.set(asked.get() + 1);
            true
        };
        assert!(move_until(7, ask, || Some(Some(if asked.get() < 2 { 4 } else { 7 }))));
        assert_eq!(asked.get(), 2);
    }

    #[test]
    fn a_move_that_works_is_asked_once() {
        let asked = Cell::new(0);
        let ask = || {
            asked.set(asked.get() + 1);
            true
        };
        assert!(move_until(7, ask, || Some(Some(7))));
        assert_eq!(asked.get(), 1);
    }

    #[test]
    fn a_move_that_never_happens_is_said_to_have_failed() {
        assert!(!move_until(7, || true, || Some(Some(4))));
        assert!(!move_until(7, || false, || Some(Some(7))), "the server refused");
        assert!(move_until(7, || true, || None), "the program is gone");
    }
}

/// One line for each program that is recording (`pactl list short source-outputs`).
fn parse_recording(text: &str) -> bool {
    text.lines().any(|line| !line.trim().is_empty())
}

/// Whether something records now: the microphone slider is shown then.
pub fn recording() -> bool {
    output("pactl", &["list", "short", "source-outputs"]).is_some_and(|text| parse_recording(&text))
}

// ---------------------------------------------------------------------------
// Screen light
// ---------------------------------------------------------------------------

fn read_number(path: &Path) -> Option<u32> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// The first backlight there is. `ZOHARA_BACKLIGHT_DIR` names a stand-in for tests.
fn backlight() -> Option<(PathBuf, bool)> {
    let stand_in = std::env::var_os("ZOHARA_BACKLIGHT_DIR");
    let real = stand_in.is_none();
    let root = stand_in.map_or_else(|| PathBuf::from("/sys/class/backlight"), PathBuf::from);
    let mut found: Vec<_> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    found.sort();
    found.into_iter().next().map(|p| (p, real))
}

fn percent_of(value: u32, max: u32) -> u8 {
    ((u64::from(value) * 100 + u64::from(max) / 2) / u64::from(max)).min(100) as u8
}

/// The level of a light folder (`brightness` out of `max_brightness`) as a percent.
fn level_of(dir: &Path) -> Option<u8> {
    let max = read_number(&dir.join("max_brightness")).filter(|m| *m > 0)?;
    Some(percent_of(read_number(&dir.join("brightness"))?, max))
}

/// The raw level for a percent: an even curve (the square), so that each step looks alike, from `darkest` to `max`.
fn raw_of(percent: u8, max: u32) -> u32 {
    let floor = darkest(max).min(max);
    let square = u64::from(percent.min(100)) * u64::from(percent.min(100));
    floor + ((u64::from(max - floor) * square + 5_000) / 10_000) as u32
}

/// The percent for a raw level: `raw_of` turned round.
fn percent_of_raw(raw: u32, max: u32) -> u8 {
    let floor = darkest(max).min(max);
    if raw >= max {
        return 100;
    }
    (f64::from(raw.saturating_sub(floor)) / f64::from(max - floor)).sqrt().mul_add(100.0, 0.5) as u8
}

/// `None` where the screen's light cannot be changed (a desktop computer).
pub fn brightness() -> Option<u8> {
    let dir = backlight()?.0;
    let max = read_number(&dir.join("max_brightness")).filter(|m| *m > 0)?;
    Some(percent_of_raw(read_number(&dir.join("brightness"))?, max))
}

/// Whether a backlight can be changed here. Without one the light is set in software (`control::screen_dim`).
pub fn has_backlight() -> bool {
    backlight().is_some()
}

/// The next brightness: a step along the curve, at least one raw unit, never fully dark (a black screen looks like a
/// broken one).
fn brightness_step(now: u32, max: u32, up: bool, percent: u32) -> u32 {
    let at = percent_of_raw(now, max);
    let step = percent.min(100) as u8;
    let next = if up {
        raw_of(at.saturating_add(step), max).max(now.saturating_add(1))
    } else {
        raw_of(at.saturating_sub(step), max).min(now.saturating_sub(1))
    };
    next.clamp(darkest(max).min(max), max)
}

fn darkest(max: u32) -> u32 {
    (max / 100).max(1)
}

/// Sets a light folder found by `found` (the folder, and whether it is the real one). `lowest` is the least it may go to.
fn write_level(
    found: Option<(PathBuf, bool)>,
    subsystem: &str,
    change: impl Fn(u32, u32) -> u32,
    lowest: impl Fn(u32) -> u32,
) -> Option<(u32, u32)> {
    let (dir, real) = found?;
    let max = read_number(&dir.join("max_brightness")).filter(|m| *m > 0)?;
    let next = change(read_number(&dir.join("brightness"))?, max).clamp(lowest(max), max);
    if real {
        // logind writes it for the person who is signed in, so no administrator rights are needed
        let name = dir.file_name()?.to_str()?;
        let next = next.to_string();
        let ok = done(
            "busctl",
            &[
                "call",
                "org.freedesktop.login1",
                "/org/freedesktop/login1/session/auto",
                "org.freedesktop.login1.Session",
                "SetBrightness",
                "ssu",
                subsystem,
                name,
                &next,
            ],
        );
        if !ok {
            return None;
        }
    } else {
        std::fs::write(dir.join("brightness"), next.to_string()).ok()?;
    }
    Some((next, max))
}

fn write_brightness(change: impl Fn(u32, u32) -> u32) -> Option<u8> {
    let (next, max) = write_level(backlight(), "backlight", change, darkest)?;
    Some(percent_of_raw(next, max))
}

pub fn step_brightness(up: bool, step: u32) -> Option<u8> {
    write_brightness(|now, max| brightness_step(now, max, up, step))
}

pub fn set_brightness(percent: u8) -> Option<u8> {
    write_brightness(|_, max| raw_of(percent, max))
}

/// A keyboard's backlight folder under `/sys/class/leds`: the names the drivers give them.
fn is_keyboard_light(name: &str) -> bool {
    name.contains("kbd_backlight") || name.contains("kbdlight")
}

/// The first keyboard light there is. `ZOHARA_LEDS_DIR` names a stand-in for tests (its folders must have those names).
fn keyboard_light() -> Option<(PathBuf, bool)> {
    let stand_in = std::env::var_os("ZOHARA_LEDS_DIR");
    let real = stand_in.is_none();
    let root = stand_in.map_or_else(|| PathBuf::from("/sys/class/leds"), PathBuf::from);
    let mut found: Vec<_> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(is_keyboard_light))
        .collect();
    found.sort();
    found.into_iter().next().map(|p| (p, real))
}

/// `None` on a keyboard without a light.
pub fn keyboard_light_level() -> Option<u8> {
    level_of(&keyboard_light()?.0)
}

/// Off is allowed here: a keyboard light is often wanted dark.
pub fn set_keyboard_light(percent: u8) -> Option<u8> {
    let (next, max) = write_level(
        keyboard_light(),
        "leds",
        |_, max| (u64::from(max) * u64::from(percent.min(100)) / 100) as u32,
        |_| 0,
    )?;
    Some(percent_of(next, max))
}

// ---------------------------------------------------------------------------
// Battery
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

fn battery_in(root: &Path) -> Option<Battery> {
    let mut found: Vec<_> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    found.sort();
    found.into_iter().find_map(|dir| {
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
        // the computer's own battery: not a mouse's, and not a charger
        if read("type")?.trim() != "Battery" || read("scope").is_some_and(|s| s.trim() == "Device")
        {
            return None;
        }
        let percent: u32 = read("capacity")?.trim().parse().ok()?;
        let status = read("status").unwrap_or_default();
        Some(Battery {
            percent: percent.min(100) as u8,
            charging: matches!(status.trim(), "Charging" | "Full"),
        })
    })
}

/// `None` on a computer without one. `ZOHARA_POWER_SUPPLY_DIR` names a stand-in for tests.
pub fn battery() -> Option<Battery> {
    let root = std::env::var_os("ZOHARA_POWER_SUPPLY_DIR")
        .map_or_else(|| PathBuf::from("/sys/class/power_supply"), PathBuf::from);
    battery_in(&root)
}

/// What to warn about when the battery went from `before` to `now`: once at each mark, and only while it runs down.
pub fn battery_warning(before: Option<Battery>, now: Battery) -> Option<&'static str> {
    if now.charging {
        return None;
    }
    let was = before.filter(|b| !b.charging).map_or(101, |b| b.percent);
    [(5, "Battery almost empty"), (15, "Battery low")]
        .into_iter()
        .find(|&(mark, _)| now.percent <= mark && was > mark)
        .map(|(_, text)| text)
}

// ---------------------------------------------------------------------------
// Network
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiNetwork {
    pub name: String,
    pub signal: u8,
    pub secured: bool,
    pub in_use: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Network {
    /// A cable carries the connection.
    pub wired: bool,
    /// `None` without a Wi-Fi device.
    pub wifi_on: Option<bool>,
    /// The Wi-Fi network connected to.
    pub wifi: Option<String>,
    /// The strength of that Wi-Fi network, 0 to 100, when it can be read.
    pub signal: Option<u8>,
    /// A VPN or WireGuard connection is up.
    pub vpn: bool,
}

/// One line of `nmcli -t`: fields split at `:`, with `\:` and `\\` standing for themselves.
pub(crate) fn fields(line: &str) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => all.last_mut().expect("never empty").extend(chars.next()),
            ':' => all.push(String::new()),
            c => all.last_mut().expect("never empty").push(c),
        }
    }
    all
}

fn parse_devices(text: &str) -> (bool, bool, Option<String>) {
    let (mut wired, mut has_wifi, mut wifi) = (false, false, None);
    for line in text.lines() {
        let f = fields(line);
        let [kind, state, connection, ..] = f.as_slice() else {
            continue;
        };
        match kind.as_str() {
            "ethernet" if state == "connected" => wired = true,
            "wifi" => {
                has_wifi = true;
                if state == "connected" {
                    wifi = Some(connection.clone());
                }
            }
            _ => {}
        }
    }
    (wired, has_wifi, wifi)
}

pub fn network() -> Network {
    let text =
        output("nmcli", &["-t", "-f", "TYPE,STATE,CONNECTION", "device"]).unwrap_or_default();
    let (wired, has_wifi, wifi) = parse_devices(&text);
    let wifi_on = has_wifi
        .then(|| output("nmcli", &["radio", "wifi"]))
        .flatten()
        .map(|t| t.trim() == "enabled");
    let signal = wifi
        .is_some()
        .then(|| wifi_list().into_iter().find(|n| n.in_use))
        .flatten()
        .map(|n| n.signal);
    let vpn = output(
        "nmcli",
        &["-t", "-f", "TYPE", "connection", "show", "--active"],
    )
    .is_some_and(|t| vpn_active(&t));
    Network {
        wired,
        wifi_on,
        wifi,
        signal,
        vpn,
    }
}

/// Whether a line of `nmcli -t -f TYPE connection show --active` is a VPN (or WireGuard) connection.
pub fn vpn_active(text: &str) -> bool {
    text.lines()
        .any(|l| matches!(l.trim(), "vpn" | "wireguard"))
}

/// What the network page says under the connections in use, ready to show.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Details {
    pub wifi: Vec<String>,
    pub cable: Vec<String>,
}

/// Asked only while the network page is up.
pub fn network_details() -> Details {
    let devices = output("nmcli", &["-t", "-f", "DEVICE,TYPE,STATE", "device"]).unwrap_or_default();
    let mut details = Details::default();
    if let Some(device) = connected_device(&devices, "wifi") {
        let list = output("nmcli", &["-t", "-f", "IN-USE,SIGNAL,FREQ,CHAN,RATE,SECURITY", "device", "wifi", "list", "--rescan", "no"]);
        details.wifi = wifi_lines(&list.unwrap_or_default());
        details.wifi.extend(address_lines(&addresses(&device)));
    }
    if let Some(device) = connected_device(&devices, "ethernet") {
        // in Mbit/s; the file cannot be read, or says -1, where there is no speed to name
        let speed = std::fs::read_to_string(format!("/sys/class/net/{device}/speed")).ok();
        details.cable.extend(speed.and_then(|t| t.trim().parse::<u32>().ok()).map(|n| format!("Link speed {n} Mbit/s")));
        details.cable.extend(address_lines(&addresses(&device)));
    }
    details
}

fn addresses(device: &str) -> String {
    output("nmcli", &["-t", "-f", "IP4.ADDRESS,IP4.GATEWAY", "device", "show", device]).unwrap_or_default()
}

/// The first connected device of a kind, by a name that is safe to pass on and to look up in `/sys`.
fn connected_device(text: &str, kind: &str) -> Option<String> {
    text.lines().map(fields).find_map(|f| match f.as_slice() {
        [device, is, state, ..] if is == kind && state.starts_with("connected") && word(device) && !device.contains(['/', '.']) => {
            Some(device.clone())
        }
        _ => None,
    })
}

/// Signal, band and channel, security and link speed of the network in use (`IN-USE,SIGNAL,FREQ,CHAN,RATE,SECURITY`).
fn wifi_lines(list: &str) -> Vec<String> {
    let Some(f) = list.lines().map(fields).find(|f| f.len() >= 6 && f[0] == "*") else {
        return Vec::new();
    };
    let [signal, freq, channel, rate, security] = [1, 2, 3, 4, 5].map(|i| plain(&f[i], 32));
    let mut lines = Vec::new();
    if !signal.is_empty() {
        lines.push(format!("Signal {signal}%"));
    }
    match (band(&freq), channel.is_empty()) {
        (Some(band), false) => lines.push(format!("{band}, channel {channel}")),
        (Some(band), true) => lines.push(band.to_owned()),
        (None, false) => lines.push(format!("Channel {channel}")),
        (None, true) => {}
    }
    lines.push(format!("Security: {}", if security.is_empty() { "none" } else { &security }));
    if !rate.is_empty() {
        lines.push(format!("Link speed {rate}"));
    }
    lines
}

/// The band of a frequency as `nmcli` writes it (`5785 MHz`).
fn band(freq: &str) -> Option<&'static str> {
    match freq.split_whitespace().next()?.parse::<u32>().ok()? {
        2400..=2500 => Some("2.4 GHz"),
        5150..=5924 => Some("5 GHz"),
        5925..=7125 => Some("6 GHz"),
        _ => None,
    }
}

/// `IP4.ADDRESS[1]:192.168.1.5/24` and `IP4.GATEWAY:192.168.1.1`: the first address and the router.
fn address_lines(text: &str) -> Vec<String> {
    let value = |start: &str| {
        text.lines()
            .map(fields)
            .find(|f| f.len() >= 2 && f[0].starts_with(start))
            .map(|f| plain(&f[1], 48))
            .filter(|v| !v.is_empty())
    };
    let ip = value("IP4.ADDRESS").map(|v| format!("IP address {v}"));
    let router = value("IP4.GATEWAY").map(|v| format!("Router {v}"));
    ip.into_iter().chain(router).collect()
}

/// What to say of `nmcli networking connectivity`; nothing when all is well or unknown.
pub fn connectivity_words(text: &str) -> Option<&'static str> {
    match text.trim() {
        "none" | "limited" => Some("No internet"),
        "portal" => Some("Sign-in page needed"),
        _ => None,
    }
}

/// What NetworkManager last found (no new check is made).
pub fn connectivity() -> Option<&'static str> {
    connectivity_words(&output("nmcli", &["networking", "connectivity"])?)
}

/// Each network once, the one in use first, then by strength.
fn parse_wifi_list(text: &str) -> Vec<WifiNetwork> {
    let mut found: Vec<WifiNetwork> = Vec::new();
    for line in text.lines() {
        let f = fields(line);
        let [used, name, signal, security, ..] = f.as_slice() else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let next = WifiNetwork {
            name: name.clone(),
            signal: signal.parse::<u32>().unwrap_or(0).min(100) as u8,
            secured: !matches!(security.as_str(), "" | "--"),
            in_use: used == "*",
        };
        match found.iter_mut().find(|n| n.name == next.name) {
            Some(old) if next.in_use || (!old.in_use && next.signal > old.signal) => *old = next,
            Some(_) => {}
            None => found.push(next),
        }
    }
    found.sort_by_key(|n| std::cmp::Reverse((n.in_use, n.signal)));
    found
}

/// Looks for networks anew; the next list shows what was found.
pub fn scan_wifi() -> bool {
    done("nmcli", &["device", "wifi", "rescan"])
}

/// The networks as last seen, without waiting for a new scan.
pub fn wifi_list() -> Vec<WifiNetwork> {
    output(
        "nmcli",
        &[
            "-t",
            "-f",
            "IN-USE,SSID,SIGNAL,SECURITY",
            "device",
            "wifi",
            "list",
            "--rescan",
            "no",
        ],
    )
    .map(|t| parse_wifi_list(&t))
    .unwrap_or_default()
}

pub fn set_wifi(on: bool) -> bool {
    if on {
        airplane_over();
    }
    done("nmcli", &["radio", "wifi", if on { "on" } else { "off" }])
}

/// Whether a saved connection joins the network with this name (SSID), so no password is asked for. The connection's
/// own name is not compared: another network's connection may have the same name.
pub fn wifi_is_known(name: &str) -> bool {
    !network::saved_for(name).is_empty()
}

/// Connects. The password goes to `nmcli` on its input, never on the command line, where others could read it.
/// A saved connection of this network (by its SSID) is brought up; otherwise the network is joined as new.
pub fn connect_wifi(name: &str, password: Option<&str>) -> bool {
    // a name starting with a dash would be taken for an option
    if name.starts_with('-') {
        return false;
    }
    let Some(password) = password else {
        let saved = network::saved_for(name);
        return saved.iter().any(|uuid| network::up(uuid))
            || done("nmcli", &["--wait", "20", "device", "wifi", "connect", name]);
    };
    let before = network::all_connections();
    let child = Command::new("nmcli")
        .args(["--ask", "--wait", "20", "device", "wifi", "connect", name])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return false;
    };
    if let Some(mut input) = child.stdin.take() {
        let _ = writeln!(input, "{password}");
    }
    let ok = wait_within(&mut child, LIMIT);
    if !ok {
        // a wrong password must not leave a half-made connection that is then tried without asking; only the one
        // this join made is deleted, never a saved one of the same name
        if let Some(before) = before {
            for uuid in network::made_since(&before, &network::saved_for(name)) {
                network::delete(&uuid);
            }
        }
    }
    ok
}

// ---------------------------------------------------------------------------
// Do not disturb
// ---------------------------------------------------------------------------

/// The state folder (`$XDG_STATE_HOME`, else `~/.local/state`): what outlasts a restart. A relative path is not used.
pub(crate) fn state_home() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state")))
}

/// The file whose being there means: no pop-ups. It outlasts a restart, as the setting should.
fn quiet_file() -> Option<PathBuf> {
    Some(state_home()?.join("zohara/do-not-disturb"))
}

/// The automatic state (schedule, full screen) and a hand's "off" over it, for all of the shell.
static DND: std::sync::Mutex<shell_model::quiet::Dnd> = std::sync::Mutex::new(shell_model::quiet::Dnd::new());

fn dnd() -> std::sync::MutexGuard<'static, shell_model::quiet::Dnd> {
    DND.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the screen is shared and quiet is wanted while it is (`[notifications] quiet_sharing`).
static PRESENTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Said as the share starts and ends. A share that starts is quiet again, whatever was switched off before it.
pub fn set_presenting(on: bool) {
    if !PRESENTING.swap(on, std::sync::atomic::Ordering::Relaxed) && on {
        dnd().begin_again();
    }
}

/// Quiet because others watch the screen: then not even programs with priority pop up.
pub fn presenting() -> bool {
    PRESENTING.load(std::sync::atomic::Ordering::Relaxed) && quiet()
}

/// The person's own "on": the file.
pub fn quiet_by_hand() -> bool {
    quiet_file().is_some_and(|f| f.exists())
}

/// Do not disturb, by the person's hand or by itself.
pub fn quiet() -> bool {
    let hand = quiet_by_hand();
    dnd().on(hand)
}

/// On without the person having asked.
pub fn quiet_by_itself() -> bool {
    let hand = quiet_by_hand();
    dnd().by_itself(hand)
}

/// What the schedule and the windows say now. The person's "on" (the file) is never touched from here.
pub fn set_quiet_automatic(automatic: bool) {
    dnd().update(automatic);
}

/// The person's own "on" only, for the focus timer: the file is written or removed and the automatic state (schedule,
/// full screen) is left as it is, so the state after the timer is the state before it.
pub fn set_quiet_hand(on: bool) -> bool {
    let Some(file) = quiet_file() else {
        return false;
    };
    if on {
        file.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(&file, "").is_ok()
    } else {
        std::fs::remove_file(&file).is_ok() || !file.exists()
    }
}

pub fn set_quiet(on: bool) -> bool {
    let Some(file) = quiet_file() else {
        return false;
    };
    let done = if on {
        file.parent()
            .is_some_and(|d| std::fs::create_dir_all(d).is_ok())
            && std::fs::write(file, "").is_ok()
    } else {
        std::fs::remove_file(&file).is_ok() || !file.exists()
    };
    if done {
        dnd().choose(on);
    }
    done
}

// ---------------------------------------------------------------------------
// Bluetooth and power mode
// ---------------------------------------------------------------------------

/// The first Bluetooth adapter's name (`hci0`).
fn adapter() -> Option<String> {
    let mut found: Vec<String> = std::fs::read_dir("/sys/class/bluetooth")
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        // `hci0:11` and the like are connections, not adapters
        .filter(|n| n.starts_with("hci") && !n.contains(':'))
        .collect();
    found.sort();
    found.into_iter().next()
}

/// `busctl` on the adapter's `Powered`: `bluetoothctl` always takes as long as it is allowed to.
fn bluetooth_property(verb: &str, value: &[&str]) -> Option<String> {
    let path = format!("/org/bluez/{}", adapter()?);
    let mut args = vec![
        "--timeout=3",
        verb,
        "org.bluez",
        &path,
        "org.bluez.Adapter1",
        "Powered",
    ];
    args.extend_from_slice(value);
    output("busctl", &args)
}

/// `None` without a Bluetooth adapter.
pub fn bluetooth() -> Option<bool> {
    Some(bluetooth_property("get-property", &[])?.trim() == "b true")
}

/// Switched by hand: with a radio on again, airplane mode is over.
pub fn set_bluetooth(on: bool) -> bool {
    if on {
        airplane_over();
    }
    switch_bluetooth(on)
}

fn switch_bluetooth(on: bool) -> bool {
    bluetooth_property("set-property", &["b", if on { "true" } else { "false" }]).is_some()
}

/// A paired Bluetooth device, as BlueZ says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// BlueZ's object path (`/org/bluez/hci0/dev_...`): what the calls name.
    pub path: String,
    pub name: String,
    pub connected: bool,
    /// Only from a device that reports its battery.
    pub battery: Option<u8>,
}

/// A device's object path: `/org/bluez/hciN/dev_...` and nothing below it (the rule is `shell_model::bluez`).
fn is_device_path(path: &str) -> bool {
    shell_model::bluez::is_device_path(path)
}

/// The device paths in `busctl tree org.bluez` text: the last word of each line, with the drawing before it.
fn device_paths(tree: &str) -> Vec<String> {
    tree.lines()
        .filter_map(|line| line.split_whitespace().last())
        .filter_map(|word| word.find('/').map(|at| &word[at..]))
        .filter(|path| is_device_path(path))
        .map(str::to_owned)
        .collect()
}

/// The value of a `busctl get-property` answer, without its type letter: `b true` is `true`.
fn bus_value(text: &str) -> &str {
    text.trim().split_once(' ').map_or("", |(_, value)| value.trim())
}

/// A string as busctl prints it: in quotes, with C escapes (`\"`, `\\`, `\n`, and every byte outside ASCII as three
/// octal digits). Reads up to the closing quote. None when the text does not start with a quoted string.
pub(crate) fn unquote(text: &str) -> Option<String> {
    let mut bytes = text.strip_prefix('"')?.bytes();
    let mut out = Vec::new();
    loop {
        match bytes.next()? {
            b'"' => return Some(String::from_utf8_lossy(&out).into_owned()),
            b'\\' => out.push(match bytes.next()? {
                b'a' => 7,
                b'b' => 8,
                b'f' => 12,
                b'n' => b'\n',
                b'r' => b'\r',
                b't' => b'\t',
                b'v' => 11,
                b'x' => {
                    let hex = [bytes.next()?, bytes.next()?];
                    u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?
                }
                first @ b'0'..=b'7' => {
                    let octal = [first, bytes.next()?, bytes.next()?];
                    u8::from_str_radix(std::str::from_utf8(&octal).ok()?, 8).ok()?
                }
                other => other,
            }),
            other => out.push(other),
        }
    }
}

/// A device's address from its path: `dev_AA_BB_CC` is `AA:BB:CC`.
fn address_of(path: &str) -> String {
    path.rsplit('/')
        .next()
        .unwrap_or_default()
        .trim_start_matches("dev_")
        .replace('_', ":")
}

fn device_property(path: &str, interface: &str, name: &str) -> Option<String> {
    output(
        "busctl",
        &["--timeout=3", "get-property", "org.bluez", path, interface, name],
    )
}

/// The paired device at `path`, or None when it is not paired (a device seen nearby is not listed).
fn read_device(path: &str) -> Option<Device> {
    let paired = device_property(path, "org.bluez.Device1", "Paired")?;
    if bus_value(&paired) != "true" {
        return None;
    }
    let connected = device_property(path, "org.bluez.Device1", "Connected")
        .is_some_and(|text| bus_value(&text) == "true");
    let name = device_property(path, "org.bluez.Device1", "Alias")
        .and_then(|text| unquote(bus_value(&text)))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| address_of(path));
    let battery = device_property(path, "org.bluez.Battery1", "Percentage")
        .and_then(|text| bus_value(&text).parse::<u8>().ok())
        .map(|p| p.min(100));
    Some(Device {
        path: path.to_owned(),
        name,
        connected,
        battery,
    })
}

/// The paired devices, by name. Empty without an adapter or with none paired.
pub fn bluetooth_devices() -> Vec<Device> {
    let Some(tree) = output("busctl", &["--no-pager", "tree", "org.bluez"]) else {
        return Vec::new();
    };
    let mut found: Vec<Device> = device_paths(&tree).iter().filter_map(|p| read_device(p)).collect();
    found.sort_by_key(|d| d.name.to_lowercase());
    found
}

/// Connects or disconnects one paired device. BlueZ may take many seconds to connect.
pub fn set_device_connected(path: &str, on: bool) -> bool {
    is_device_path(path)
        && done(
            "busctl",
            &[
                "--timeout=30",
                "call",
                "org.bluez",
                path,
                "org.bluez.Device1",
                if on { "Connect" } else { "Disconnect" },
            ],
        )
}

/// Which radios are on: Wi-Fi and Bluetooth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Radios {
    pub wifi: bool,
    pub bluetooth: bool,
}

/// The radios that come back when airplane mode ends: those that were on when it began. Without a record (the shell
/// started in airplane mode) both come back.
pub fn radios_back(before: Option<Radios>) -> Radios {
    before.unwrap_or(Radios { wifi: true, bluetooth: true })
}

/// What was on when airplane mode began, until it ends.
static BEFORE: std::sync::Mutex<Option<Radios>> = std::sync::Mutex::new(None);

/// The record to keep when airplane mode is switched on and `now` is what is on. With something on, this is a new
/// airplane mode, and an older record (the radios were switched by hand since) is out of date. With nothing on it is a
/// second "on" (a double click), which must not forget what was on before the first; with no record either, nothing comes back.
pub fn record(before: Option<Radios>, now: Radios) -> Option<Radios> {
    if now.wifi || now.bluetooth { Some(now) } else { before.or(Some(now)) }
}

fn airplane_over() {
    BEFORE.lock().unwrap_or_else(|e| e.into_inner()).take();
}

/// Whether airplane mode was switched on here and not ended since.
pub fn airplane_began() -> bool {
    BEFORE.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Airplane mode on: every radio off (Wi-Fi and the rest through `nmcli`, Bluetooth too). Off: what was on comes back.
/// True when that was done.
pub fn set_airplane_mode(on: bool) -> bool {
    let mut before = BEFORE.lock().unwrap_or_else(|e| e.into_inner());
    if on {
        let now = Radios {
            wifi: network().wifi_on == Some(true),
            bluetooth: bluetooth() == Some(true),
        };
        if !done("nmcli", &["radio", "all", "off"]) {
            return false;
        }
        // kept even if Bluetooth stays on, so that Wi-Fi can still be brought back
        *before = record(*before, now);
        !now.bluetooth || switch_bluetooth(false)
    } else {
        let back = radios_back(before.take());
        let wifi = !back.wifi || done("nmcli", &["radio", "wifi", "on"]);
        let bluetooth = !back.bluetooth || switch_bluetooth(true);
        wifi && bluetooth
    }
}

/// `None` where the computer offers no power modes.
pub fn power_mode() -> Option<String> {
    output("powerprofilesctl", &["get"]).map(|t| t.trim().to_owned())
}

/// The mode after `now`, among those this computer has.
fn next_mode<'a>(now: &str, list: &str) -> Option<&'a str> {
    let order = ["power-saver", "balanced", "performance"];
    let has: Vec<&str> = order
        .into_iter()
        .filter(|m| list.contains(&format!("{m}:")))
        .collect();
    let at = has.iter().position(|m| *m == now)?;
    has.get((at + 1) % has.len()).copied()
}

pub fn cycle_power_mode() -> bool {
    let (Some(now), Some(list)) = (power_mode(), output("powerprofilesctl", &["list"])) else {
        return false;
    };
    next_mode(&now, &list).is_some_and(|next| done("powerprofilesctl", &["set", next]))
}

/// Where the power mode from before the automatic saver is kept, for a shell that restarts before the charger comes.
fn saver_mode_file() -> Option<PathBuf> {
    Some(state_home()?.join("zohara/saver-mode"))
}

/// The mode kept by `keep_saver_mode`, if any.
pub fn kept_saver_mode() -> Option<String> {
    let text = std::fs::read_to_string(saver_mode_file()?).ok()?;
    Some(text.trim().to_owned()).filter(|mode| !mode.is_empty())
}

/// Whether the saver that kept a mode is over, as the shell starts: the charger is in, or the computer was switched on
/// since (it may have been charged while it was off; where the battery is still low the saver starts again by itself).
pub fn saver_is_over() -> bool {
    let kept = saver_mode_file().and_then(|f| std::fs::metadata(f).ok()?.modified().ok()?.elapsed().ok());
    let up = std::fs::read_to_string("/proc/uptime").ok().and_then(|t| t.split('.').next()?.parse().ok()).map(Duration::from_secs);
    saver_over(battery().is_some_and(|b| b.charging), kept, up)
}

fn saver_over(charging: bool, kept_since: Option<Duration>, up_since: Option<Duration>) -> bool {
    charging || matches!((kept_since, up_since), (Some(kept), Some(up)) if kept > up)
}

/// Keeps the mode to put back, or forgets it.
pub fn keep_saver_mode(mode: Option<&str>) {
    let Some(file) = saver_mode_file() else { return };
    let done = match mode {
        Some(mode) => file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&file, mode)),
        None => std::fs::remove_file(&file).or_else(|e| if file.exists() { Err(e) } else { Ok(()) }),
    };
    if let Err(e) = done {
        eprintln!("zohara-shell: the power mode to put back could not be kept: {e}");
    }
}

/// Puts back the power mode the automatic saver changed.
pub fn restore_power_mode(mode: &str) -> bool {
    matches!(mode, "power-saver" | "balanced" | "performance") && done("powerprofilesctl", &["set", mode])
}

/// Sets the power mode to one of the two the battery saver tile uses. Any other name is refused.
pub fn set_power_mode(mode: &str) -> bool {
    matches!(mode, "power-saver" | "balanced") && done("powerprofilesctl", &["set", mode])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_wpctl_prints() {
        assert_eq!(parse_volume("Volume: 0.40\n"), Some((40, false)));
        assert_eq!(parse_volume("Volume: 0.55 [MUTED]\n"), Some((55, true)));
        assert_eq!(parse_volume("Volume: 1.30"), Some((130, false)));
        assert_eq!(parse_volume("Volume: 2.0"), Some((150, false)));
        assert_eq!(parse_volume("nonsense"), None);
    }

    #[test]
    fn a_fine_step_is_one_percent_and_still_moves_a_coarse_panel() {
        let at = |raw| percent_of_raw(raw, 1000);
        assert_eq!(at(brightness_step(500, 1000, true, FINE_STEP)), at(500) + 1);
        assert_eq!(at(brightness_step(500, 1000, false, FINE_STEP)), at(500) - 1);
        assert_eq!(brightness_step(1000, 1000, true, FINE_STEP), 1000);
        assert_eq!(brightness_step(10, 1000, false, FINE_STEP), 10, "never below the floor");
        // eight levels: one percent is less than a level, so it moves by one
        assert_eq!(brightness_step(3, 7, true, FINE_STEP), 4);
        assert_eq!(brightness_step(3, 7, false, FINE_STEP), 2);
        assert_eq!(brightness_step(0, 7, false, FINE_STEP), 1);
    }

    #[test]
    fn a_microphone_above_100_reads_as_100() {
        assert_eq!(volume_of(SOURCE, "Volume: 1.30 [MUTED]"), Some((100, true)));
        assert_eq!(volume_of(SINK, "Volume: 1.30"), Some((130, false)));
    }

    #[test]
    fn only_the_output_goes_above_100_and_only_when_allowed() {
        let of = |id, up, boost| step_args(id, up, STEP, boost).join(" ");
        assert_eq!(of(SINK, true, false), format!("set-volume -l 1.0 {SINK} 5%+"));
        assert_eq!(of(SINK, true, true), format!("set-volume -l 1.5 {SINK} 5%+"));
        assert_eq!(of(SINK, false, true), format!("set-volume -l 1.5 {SINK} 5%-"));
        assert_eq!(of(SOURCE, true, true), format!("set-volume -l 1.0 {SOURCE} 5%+"));
        assert_eq!((volume_cap(SINK, false), volume_cap(SINK, true), volume_cap(SOURCE, true)), (100, 150, 100));
    }

    #[test]
    fn the_network_details_are_read_from_nmcli() {
        let list = " :40:2412 MHz:1:54 Mbit/s:WPA2\n*:70:5785 MHz:157:1170 Mbit/s:WPA2 WPA3\n";
        assert_eq!(wifi_lines(list), ["Signal 70%", "5 GHz, channel 157", "Security: WPA2 WPA3", "Link speed 1170 Mbit/s"]);
        assert_eq!(wifi_lines("*:::::\n"), ["Security: none"]);
        assert!(wifi_lines(" :40:2412 MHz:1:54 Mbit/s:WPA2\n").is_empty());
        assert!(wifi_lines("").is_empty());
        for (freq, name) in [("2412 MHz", Some("2.4 GHz")), ("5180 MHz", Some("5 GHz")), ("6135 MHz", Some("6 GHz")), ("900 MHz", None), ("", None)] {
            assert_eq!(band(freq), name, "{freq}");
        }
        assert_eq!(
            address_lines("IP4.ADDRESS[1]:10.0.0.5/24\nIP4.ADDRESS[2]:10.0.0.6/24\nIP4.GATEWAY:10.0.0.1\n"),
            ["IP address 10.0.0.5/24", "Router 10.0.0.1"]
        );
        assert!(address_lines("IP4.GATEWAY:\n").is_empty());
        let devices = "wlan0:wifi:connected\nenp1s0:ethernet:unavailable\neth1:ethernet:connected (externally)\n";
        assert_eq!(connected_device(devices, "wifi").as_deref(), Some("wlan0"));
        assert_eq!(connected_device(devices, "ethernet").as_deref(), Some("eth1"));
        assert_eq!(connected_device("../x:wifi:connected\n-a:wifi:connected\n", "wifi"), None);
        assert_eq!(connected_device("", "wifi"), None);
        assert_eq!(connectivity_words("limited\n"), Some("No internet"));
        assert_eq!(connectivity_words("portal"), Some("Sign-in page needed"));
        assert_eq!((connectivity_words("full"), connectivity_words("unknown"), connectivity_words("")), (None, None, None));
    }

    #[test]
    fn brightness_steps_along_the_curve_and_never_goes_dark() {
        assert_eq!(brightness_step(500, 1000, true, STEP), 567);
        assert_eq!(brightness_step(500, 1000, false, STEP), 428);
        assert_eq!(brightness_step(10, 1000, false, STEP), 10);
        assert_eq!(brightness_step(990, 1000, true, STEP), 1000);
        assert_eq!(brightness_step(1, 7, false, STEP), 1);
        assert_eq!(brightness_step(1, 7, true, STEP), 2);
    }

    #[test]
    fn the_curve_goes_from_the_floor_to_the_top_and_back() {
        for max in [1, 7, 100, 255, 96_000, u32::MAX] {
            assert_eq!(raw_of(0, max), darkest(max).min(max));
            assert_eq!(raw_of(100, max), max);
            assert_eq!(raw_of(200, max), max);
            let mut last = 0;
            for percent in 0..=100 {
                let raw = raw_of(percent, max);
                assert!(raw >= last, "{max} {percent}");
                assert_eq!(raw_of(percent_of_raw(raw, max), max), raw, "{max} {percent}");
                last = raw;
            }
        }
        assert_eq!(percent_of_raw(500, 1000), 70);
        assert_eq!(percent_of_raw(0, 1000), 0, "below the floor");
    }

    #[test]
    fn every_step_moves_until_the_end() {
        for max in [7, 100, 255, 96_000] {
            for (up, end, percent) in [(true, max, STEP), (false, darkest(max), STEP), (true, max, FINE_STEP), (false, darkest(max), FINE_STEP)] {
                let mut raw = if up { darkest(max) } else { max };
                let mut steps = 0;
                while raw != end {
                    let next = brightness_step(raw, max, up, percent);
                    assert!(if up { next > raw } else { next < raw }, "{max} {raw} {up}");
                    raw = next;
                    steps += 1;
                    assert!(steps <= 100);
                }
            }
        }
    }

    #[test]
    fn reads_nmcli_with_colons_in_names() {
        assert_eq!(
            fields(r"*:Cafe\: upstairs:70:WPA2"),
            ["*", "Cafe: upstairs", "70", "WPA2"]
        );
        let list = parse_wifi_list(
            " :Home:40:WPA2\n*:Home:35:WPA2\n :Open:90:\n ::80:WPA2\n :Home:99:WPA2\n",
        );
        let names: Vec<_> = list
            .iter()
            .map(|n| (n.name.as_str(), n.signal, n.in_use, n.secured))
            .collect();
        assert_eq!(
            names,
            [("Home", 35, true, true), ("Open", 90, false, false)]
        );
    }

    #[test]
    fn reads_the_devices() {
        let (wired, wifi, name) =
            parse_devices("wifi:connected:Home\nethernet:unavailable:\nloopback:connected:lo\n");
        assert_eq!((wired, wifi, name.as_deref()), (false, true, Some("Home")));
        assert_eq!(
            parse_devices("ethernet:connected:Wired\n"),
            (true, false, None)
        );
    }

    #[test]
    fn reads_the_sound_outputs() {
        let list = "Sink #1\n\tName: alsa.speakers\n\tDescription: Built-in Speakers\n\tMute: no\nSink #2\n\tName: hdmi\n\tDescription: TV\n";
        let all = parse_outputs(list, "hdmi\n");
        let seen: Vec<_> = all
            .iter()
            .map(|o| (o.id.as_str(), o.name.as_str(), o.in_use))
            .collect();
        assert_eq!(
            seen,
            [
                ("alsa.speakers", "Built-in Speakers", false),
                ("hdmi", "TV", true)
            ]
        );
    }

    #[test]
    fn reads_the_ports_of_the_devices() {
        let list = "Sink #0\n\tState: RUNNING\n\tName: alsa.speakers\n\tDescription: Built-in Audio\n\tMute: no\n\tProperties:\n\t\tdevice.description = \"x\"\n\tPorts:\n\t\tanalog-output-headphones: Headphones (type: Headphones, priority: 9000, availability unknown)\n\t\tanalog-output-speaker: Speakers (type: Speaker, priority: 10000, availability unknown)\n\tActive Port: analog-output-speaker\n\tFormats:\n\t\tpcm\nSink #1\n\tName: hdmi\n\tDescription: TV\n\tPorts:\n\t\thdmi-output-0: HDMI / DP (type: HDMI, priority: 5900)\n\tActive Port: hdmi-output-0\n";
        let all = parse_outputs(list, "alsa.speakers");
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].index, all[0].in_use), (0, true));
        assert_eq!(all[0].port.as_deref(), Some("analog-output-speaker"));
        let ports: Vec<_> = all[0].ports.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect();
        assert_eq!(
            ports,
            [("analog-output-headphones", "Headphones"), ("analog-output-speaker", "Speakers")]
        );
        assert_eq!(all[1].ports.len(), 1, "the ports of the next device are its own");
        assert_eq!(all[1].index, 1);
        assert!(!all[1].in_use);
    }

    #[test]
    fn a_port_with_a_space_in_its_name_is_kept() {
        let list = "Sink #2\n\tName: alsa_output.hifi\n\tDescription: Speaker\n\tPorts:\n\t\t[Out] Speaker: Speaker (type: Speaker, priority: 100, available)\n\t\t[Out] Headphones: Headphones (type: Headphones, priority: 200)\n\tActive Port: [Out] Speaker\n";
        let found = parse_outputs(list, "alsa_output.hifi");
        assert_eq!(found[0].ports.len(), 2);
        assert_eq!(found[0].ports[0].id, "[Out] Speaker");
        assert_eq!(found[0].port.as_deref(), Some("[Out] Speaker"));
        assert!(!port_id("-x"));
    }

    #[test]
    fn a_hostile_device_name_is_cut_and_its_bad_ports_dropped() {
        let long = "x".repeat(300);
        let list = format!(
            "Sink #4\n\tName: good\n\tDescription: a\u{7}b{long}\n\tPorts:\n\t\t--evil: nope (type: x)\n\t\tok-port: Fine\n\tActive Port: --flag\n"
        );
        let found = parse_outputs(&list, "");
        assert_eq!(found.len(), 1);
        assert!(found[0].name.chars().count() <= 120 && !found[0].name.contains('\u{7}'));
        assert_eq!(found[0].ports.len(), 1, "a port that starts like a flag is not kept");
        assert_eq!(found[0].port, None, "an active port that is a flag is not kept");
        assert!(parse_outputs("Sink #x\n\tName: n\n", "").is_empty(), "no number, no device");
    }

    #[test]
    fn reads_the_programs_that_play() {
        let list = "Sink Input #42\n\tDriver: protocol-native.c\n\tSink: 1\n\tCorked: no\n\tMute: yes\n\tVolume: front-left: 65536 / 40% / -20.00 dB,   front-right: 65536 / 40% / -20.00 dB\n\t        balance 0.00\n\tProperties:\n\t\tmedia.name = \"Night Drive\"\n\t\tapplication.name = \"VLC media player\"\n\t\tapplication.icon_name = \"vlc\"\nSink Input #43\n\tSink: 0\n\tMute: no\n\tVolume: front-left: 90000 / 137% / 1.00 dB\n\tProperties:\n\t\tmedia.name = \"Track\"\n\t\tapplication.icon_name = \"bad icon; rm\"\n";
        let found = parse_programs(list);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].index, 42);
        assert_eq!(found[0].name, "VLC media player");
        assert_eq!(found[0].icon.as_deref(), Some("vlc"));
        assert_eq!((found[0].volume, found[0].muted, found[0].sink), (40, true, Some(1)));
        assert_eq!(found[1].name, "Track", "no application name: the track's name");
        assert_eq!(found[1].icon, None, "an icon name with spaces is not looked up");
        assert_eq!((found[1].volume, found[1].muted), (100, false), "above 100% is shown as 100%");
    }

    #[test]
    fn the_level_of_a_program_is_read_from_its_first_channel() {
        assert_eq!(percent_in("front-left: 0 / 0% / -inf dB"), Some(0));
        assert_eq!(percent_in("nothing here"), None);
        assert_eq!(icon_name("firefox"), Some("firefox".to_owned()));
        assert_eq!(icon_name(""), None);
        assert_eq!(plain("  a\nb  ", 10), "a b");
        assert!(!word("--set"));
        assert!(word("alsa_output.pci-0000.analog-stereo"));
    }

    #[test]
    fn a_saver_is_over_with_the_charger_or_after_a_restart_of_the_computer() {
        let s = |n| Some(Duration::from_secs(n));
        assert!(saver_over(true, s(10), s(500)));
        assert!(saver_over(false, s(900), s(500)), "kept before the computer was switched on");
        assert!(!saver_over(false, s(10), s(500)), "only the shell started again");
        assert!(!saver_over(false, None, s(500)) && !saver_over(false, s(10), None));
    }

    #[test]
    fn the_battery_warns_once_at_each_mark() {
        let at = |percent, charging| Battery { percent, charging };
        assert_eq!(
            battery_warning(Some(at(16, false)), at(15, false)),
            Some("Battery low")
        );
        assert_eq!(battery_warning(Some(at(15, false)), at(14, false)), None);
        assert_eq!(
            battery_warning(Some(at(6, false)), at(5, false)),
            Some("Battery almost empty")
        );
        assert_eq!(
            battery_warning(None, at(3, false)),
            Some("Battery almost empty")
        );
        assert_eq!(battery_warning(Some(at(50, false)), at(10, true)), None);
        assert_eq!(
            battery_warning(Some(at(10, true)), at(10, false)),
            Some("Battery low")
        );
        assert_eq!(battery_warning(None, at(80, false)), None);
    }

    #[test]
    fn power_modes_go_round_among_those_there_are() {
        let two = "* balanced:\n    Driver: x\n  power-saver:\n";
        assert_eq!(next_mode("power-saver", two), Some("balanced"));
        assert_eq!(next_mode("balanced", two), Some("power-saver"));
        assert_eq!(next_mode("unknown", two), None);
    }

    #[test]
    fn the_own_battery_is_found_and_a_mouse_is_not() {
        let root = std::env::temp_dir().join(format!("zohara-battery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (name, files) in [
            ("AC", vec![("type", "Mains")]),
            (
                "a-mouse",
                vec![("type", "Battery"), ("scope", "Device"), ("capacity", "5")],
            ),
            (
                "BAT0",
                vec![
                    ("type", "Battery"),
                    ("capacity", "73"),
                    ("status", "Charging"),
                ],
            ),
        ] {
            std::fs::create_dir_all(root.join(name)).unwrap();
            for (file, text) in files {
                std::fs::write(root.join(name).join(file), text).unwrap();
            }
        }
        assert_eq!(
            battery_in(&root),
            Some(Battery {
                percent: 73,
                charging: true
            })
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod airplane_tests {
    use super::*;

    #[test]
    fn what_was_on_comes_back_and_with_no_record_both_do() {
        let on = Radios {
            wifi: true,
            bluetooth: false,
        };
        assert_eq!(radios_back(Some(on)), on);
        assert_eq!(
            radios_back(None),
            Radios {
                wifi: true,
                bluetooth: true
            }
        );
    }

    #[test]
    fn an_old_record_does_not_outlive_radios_switched_by_hand() {
        let both = Radios {
            wifi: true,
            bluetooth: true,
        };
        let wifi = Radios {
            wifi: true,
            bluetooth: false,
        };
        let none = Radios {
            wifi: false,
            bluetooth: false,
        };
        assert_eq!(record(None, both), Some(both));
        assert_eq!(
            record(Some(both), wifi),
            Some(wifi),
            "Bluetooth was switched off by hand since"
        );
        assert_eq!(record(Some(wifi), none), Some(wifi), "a second on");
        assert_eq!(
            record(None, none),
            Some(none),
            "all off already: it ends as it began"
        );
    }

    #[test]
    fn a_vpn_is_a_vpn_or_wireguard_connection_line() {
        assert!(vpn_active("802-11-wireless\nvpn\n"));
        assert!(vpn_active("wireguard\n"));
        assert!(!vpn_active("802-3-ethernet\nbridge\n"));
        assert!(!vpn_active(""));
    }

    #[test]
    fn the_microphones_are_the_sources_without_monitors() {
        let list = "Source #1\n\tName: alsa_input.pci-0000_00_1f.3.analog-stereo\n\tDescription: Internal Microphone\n\
                    Source #2\n\tName: alsa_output.pci.monitor\n\tDescription: Monitor of Speakers\n\
                    Source #3\n\tName: bluez_input.AA\n\tDescription: Headset\n";
        let mics = parse_sources(list, "bluez_input.AA\n");
        let names: Vec<&str> = mics.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, vec!["Internal Microphone", "Headset"]);
        assert!(mics[1].in_use && !mics[0].in_use);
    }

    #[test]
    fn busctl_strings_are_unescaped() {
        // as busctl (systemd 262) printed `Say "hi" é ا a\b<tab>c<newline>d'e`
        let printed = r#""Say \"hi\" \303\251 \330\247 a\\b\tc\nd\'e" and more"#;
        assert_eq!(unquote(printed).as_deref(), Some("Say \"hi\" é ا a\\b\tc\nd'e"));
        assert_eq!(unquote(r#""never closed"#), None);
        assert_eq!(unquote("no quote"), None);
    }

    #[test]
    fn something_records_when_a_source_output_is_listed() {
        assert!(parse_recording("12\talsa\tPipeWire\tfloat32le\n"));
        assert!(!parse_recording(""));
        assert!(!parse_recording("  \n"));
    }

    #[test]
    fn only_a_keyboard_light_folder_is_one() {
        assert!(is_keyboard_light("asus::kbd_backlight"));
        assert!(is_keyboard_light("platform::kbdlight"));
        assert!(!is_keyboard_light("input3::capslock"));
        assert!(!is_keyboard_light("amdgpu_bl1"));
    }

    #[test]
    fn a_device_path_is_one_adapter_and_one_device() {
        assert!(is_device_path("/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF"));
        assert!(!is_device_path("/org/bluez/hci0"));
        assert!(!is_device_path("/org/bluez/hci0/dev_AA_BB/service0010"));
        assert!(!is_device_path("/org/freedesktop/login1"));
        assert!(!is_device_path("/org/bluez/hci0/dev_AA; rm"));
    }

    #[test]
    fn the_devices_are_found_in_the_bus_tree() {
        let tree = "Service org.bluez:\n└─/org\n  └─/org/bluez\n    ├─/org/bluez/hci0\n    │ ├─/org/bluez/hci0/dev_F4_0F_24_11\n    │ │ └─/org/bluez/hci0/dev_F4_0F_24_11/service0010\n    │ └─/org/bluez/hci0/dev_11_22_33_44_55_66\n";
        assert_eq!(
            device_paths(tree),
            vec!["/org/bluez/hci0/dev_F4_0F_24_11", "/org/bluez/hci0/dev_11_22_33_44_55_66"]
        );
        assert_eq!(address_of("/org/bluez/hci0/dev_F4_0F_24_11"), "F4:0F:24:11");
    }

    #[test]
    fn a_bus_answer_loses_its_type_letter() {
        assert_eq!(bus_value("b true\n"), "true");
        assert_eq!(bus_value("y 87"), "87");
        assert_eq!(bus_value("s \"Headset\""), "\"Headset\"");
        assert_eq!(bus_value(""), "");
    }

    #[test]
    fn the_screen_light_never_goes_fully_dark_but_the_keyboard_may() {
        assert_eq!(darkest(3), 1);
        assert_eq!(percent_of(0, 3), 0);
    }
}
