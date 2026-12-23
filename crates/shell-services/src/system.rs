//! Sound, screen light, battery, Wi-Fi, Bluetooth and power mode, asked of the programs that manage them
//! (`wpctl`, `nmcli`, `bluetoothctl`, `powerprofilesctl`, `logind`, `/sys`). Every call may take a while: make it
//! off the thread that draws.

use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub const SINK: &str = "@DEFAULT_AUDIO_SINK@";
pub const SOURCE: &str = "@DEFAULT_AUDIO_SOURCE@";
/// One step of a key, in percent.
pub const STEP: u32 = 5;

/// What a program printed, if it ran and succeeded.
fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn done(program: &str, args: &[&str]) -> bool {
    output(program, args).is_some()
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
    let percent = (value * 100.0).round().clamp(0.0, 100.0) as u8;
    Some((percent, text.contains("[MUTED]")))
}

/// The level and whether it is muted.
pub fn volume(id: &str) -> Option<(u8, bool)> {
    parse_volume(&output("wpctl", &["get-volume", id])?)
}

pub fn set_volume(id: &str, percent: u8) -> bool {
    done(
        "wpctl",
        &["set-volume", id, &format!("{}%", percent.min(100))],
    )
}

pub fn step_volume(id: &str, up: bool) -> bool {
    let by = format!("{STEP}%{}", if up { '+' } else { '-' });
    done("wpctl", &["set-volume", "-l", "1.0", id, &by])
}

pub fn set_muted(id: &str, muted: bool) -> bool {
    done("wpctl", &["set-mute", id, if muted { "1" } else { "0" }])
}

pub fn toggle_muted(id: &str) -> bool {
    done("wpctl", &["set-mute", id, "toggle"])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// What `pactl` calls it.
    pub id: String,
    /// What a person calls it.
    pub name: String,
    pub in_use: bool,
}

/// From `pactl list sinks` (in English): each sink's `Name:` and `Description:`.
fn parse_outputs(list: &str, current: &str) -> Vec<Output> {
    let mut found = Vec::new();
    let mut id = None;
    for line in list.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix("Name: ") {
            id = Some(name.to_owned());
        } else if let Some(text) = line.strip_prefix("Description: ")
            && let Some(id) = id.take()
        {
            found.push(Output {
                in_use: id == current.trim(),
                name: text.to_owned(),
                id,
            });
        }
    }
    found
}

/// Where sound can go: speakers, headphones, a screen's speakers.
pub fn outputs() -> Vec<Output> {
    let current = output("pactl", &["get-default-sink"]).unwrap_or_default();
    output("pactl", &["list", "sinks"])
        .map(|list| parse_outputs(&list, &current))
        .unwrap_or_default()
}

pub fn use_output(id: &str) -> bool {
    !id.starts_with('-') && done("pactl", &["set-default-sink", id])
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

/// `None` where the screen's light cannot be changed (a desktop computer).
pub fn brightness() -> Option<u8> {
    let (dir, _) = backlight()?;
    let max = read_number(&dir.join("max_brightness")).filter(|m| *m > 0)?;
    Some(percent_of(read_number(&dir.join("brightness"))?, max))
}

/// The next brightness: a step of the range, never fully dark (a black screen looks like a broken one).
fn brightness_step(now: u32, max: u32, up: bool) -> u32 {
    let step = (max * STEP / 100).max(1);
    let next = if up {
        now.saturating_add(step)
    } else {
        now.saturating_sub(step)
    };
    next.clamp(darkest(max), max)
}

fn darkest(max: u32) -> u32 {
    (max / 100).max(1)
}

fn write_brightness(change: impl Fn(u32, u32) -> u32) -> Option<u8> {
    let (dir, real) = backlight()?;
    let max = read_number(&dir.join("max_brightness")).filter(|m| *m > 0)?;
    let next = change(read_number(&dir.join("brightness"))?, max).clamp(darkest(max), max);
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
                "backlight",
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
    Some(percent_of(next, max))
}

pub fn step_brightness(up: bool) -> Option<u8> {
    write_brightness(|now, max| brightness_step(now, max, up))
}

pub fn set_brightness(percent: u8) -> Option<u8> {
    write_brightness(|_, max| (u64::from(max) * u64::from(percent.min(100)) / 100) as u32)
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
}

/// One line of `nmcli -t`: fields split at `:`, with `\:` and `\\` standing for themselves.
fn fields(line: &str) -> Vec<String> {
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
    Network {
        wired,
        wifi_on,
        wifi,
    }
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
    done("nmcli", &["radio", "wifi", if on { "on" } else { "off" }])
}

/// Whether a connection of this name is kept, so no password is asked for.
pub fn wifi_is_known(name: &str) -> bool {
    output("nmcli", &["-t", "-f", "NAME", "connection", "show"]).is_some_and(|t| {
        t.lines()
            .any(|l| fields(l).first().is_some_and(|f| f == name))
    })
}

/// Connects. The password goes to `nmcli` on its input, never on the command line, where others could read it.
pub fn connect_wifi(name: &str, password: Option<&str>) -> bool {
    // a name starting with a dash would be taken for an option
    if name.starts_with('-') {
        return false;
    }
    let Some(password) = password else {
        return done("nmcli", &["--wait", "20", "connection", "up", "id", name])
            || done(
                "nmcli",
                &["--wait", "20", "device", "wifi", "connect", name],
            );
    };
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
    let ok = child.wait().is_ok_and(|s| s.success());
    if !ok {
        // a wrong password must not leave a half-made connection that is then tried without asking
        done("nmcli", &["connection", "delete", "id", name]);
    }
    ok
}

// ---------------------------------------------------------------------------
// Do not disturb
// ---------------------------------------------------------------------------

/// The file whose being there means: no pop-ups. It outlasts a restart, as the setting should.
fn quiet_file() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state")))?;
    Some(state.join("zohara/do-not-disturb"))
}

pub fn quiet() -> bool {
    quiet_file().is_some_and(|f| f.exists())
}

pub fn set_quiet(on: bool) -> bool {
    let Some(file) = quiet_file() else {
        return false;
    };
    if on {
        file.parent()
            .is_some_and(|d| std::fs::create_dir_all(d).is_ok())
            && std::fs::write(file, "").is_ok()
    } else {
        std::fs::remove_file(&file).is_ok() || !file.exists()
    }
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

pub fn set_bluetooth(on: bool) -> bool {
    bluetooth_property("set-property", &["b", if on { "true" } else { "false" }]).is_some()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_wpctl_prints() {
        assert_eq!(parse_volume("Volume: 0.40\n"), Some((40, false)));
        assert_eq!(parse_volume("Volume: 0.55 [MUTED]\n"), Some((55, true)));
        assert_eq!(parse_volume("Volume: 1.20"), Some((100, false)));
        assert_eq!(parse_volume("nonsense"), None);
    }

    #[test]
    fn brightness_steps_and_never_goes_dark() {
        assert_eq!(brightness_step(500, 1000, true), 550);
        assert_eq!(brightness_step(500, 1000, false), 450);
        assert_eq!(brightness_step(20, 1000, false), 10);
        assert_eq!(brightness_step(990, 1000, true), 1000);
        assert_eq!(brightness_step(1, 7, false), 1);
        assert_eq!(brightness_step(1, 7, true), 2);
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
