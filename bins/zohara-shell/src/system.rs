//! What the shell asks of the system: sound and screen-light keys (`zohara-shell --media`), the power menu, and the
//! small socket through which a key press tells the running shell what to show.

use std::{
    os::unix::net::UnixDatagram,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use shell_services::system::{self, SINK, SOURCE};

/// What to show on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    pub kind: Kind,
    pub percent: u8,
    pub muted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Volume,
    Mic,
    Brightness,
    /// The virtual desktop now shown; `percent` is its number.
    Desktop,
}

impl Level {
    /// The picture that goes with it, by its name in the icon theme.
    pub fn icon(self) -> &'static str {
        match self.kind {
            Kind::Brightness => "display-brightness-symbolic",
            Kind::Desktop => "view-grid-symbolic",
            Kind::Mic if self.muted => "microphone-sensitivity-muted-symbolic",
            Kind::Mic => "audio-input-microphone-symbolic",
            Kind::Volume if self.muted || self.percent == 0 => "audio-volume-muted-symbolic",
            Kind::Volume if self.percent < 34 => "audio-volume-low-symbolic",
            Kind::Volume if self.percent < 67 => "audio-volume-medium-symbolic",
            Kind::Volume => "audio-volume-high-symbolic",
        }
    }

    pub fn to_line(self) -> String {
        let kind = match self.kind {
            Kind::Volume => "volume",
            Kind::Mic => "mic",
            Kind::Brightness => "brightness",
            Kind::Desktop => "desktop",
        };
        format!("osd {kind} {} {}", self.percent, u8::from(self.muted))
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
            _ => return None,
        };
        let percent: u8 = words.next()?.parse().ok()?;
        let muted = words.next()? == "1";
        (percent <= 100).then_some(Self {
            kind,
            percent,
            muted,
        })
    }
}

fn change(what: &str) -> Option<Level> {
    let sound = |kind, id| {
        system::volume(id).map(|(percent, muted)| Level {
            kind,
            percent,
            muted,
        })
    };
    if let Some(number) = what.strip_prefix("desktop-") {
        // the compositor has made the change; this only shows it
        return Some(Level {
            kind: Kind::Desktop,
            percent: number.parse().ok().filter(|n| (1..=9).contains(n))?,
            muted: false,
        });
    }
    let done = match what {
        // turning it up is wanting to hear it
        "volume-up" => system::set_muted(SINK, false) && system::step_volume(SINK, true),
        "volume-down" => system::step_volume(SINK, false),
        "volume-mute" => system::toggle_muted(SINK),
        "mic-mute" => system::toggle_muted(SOURCE),
        "brightness-up" | "brightness-down" => {
            return Some(Level {
                kind: Kind::Brightness,
                percent: system::step_brightness(what == "brightness-up")?,
                muted: false,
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
        sound(Kind::Volume, SINK)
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

/// `zohara-shell --media WHAT`: makes the change and tells the running shell, if there is one.
pub fn media_key(what: &str) -> bool {
    let Some(level) = change(what) else {
        eprintln!("zohara-shell: could not do {what}");
        return false;
    };
    if let (Some(path), Ok(socket)) = (socket_path(), UnixDatagram::unbound()) {
        // no shell listening means nothing to show; the change itself is made
        let _ = socket.send_to(level.to_line().as_bytes(), path);
    }
    true
}

/// Opens the socket the keys write to. The old one of an earlier shell is replaced.
pub fn listen() -> Option<UnixDatagram> {
    let path = socket_path()?;
    let _ = std::fs::remove_file(&path);
    let socket = UnixDatagram::bind(&path).ok()?;
    socket.set_nonblocking(true).ok()?;
    Some(socket)
}

/// The command behind one entry of the power menu.
fn power_command(action: &str, session: Option<&str>) -> Option<Vec<String>> {
    let words: &[&str] = match action {
        "sleep" => &["systemctl", "suspend"],
        "restart" => &["systemctl", "reboot"],
        "shutdown" => &["systemctl", "poweroff"],
        "lock" => &["zohara-lock"],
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
    Some(words.iter().map(|w| (*w).to_owned()).collect())
}

fn start(words: &[String]) {
    let Some((program, rest)) = words.split_first() else {
        return;
    };
    match Command::new(program)
        .args(rest)
        .stdin(Stdio::null())
        .spawn()
    {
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
        match power_command(action, session.as_deref()) {
            Some(words) => start(&words),
            None => eprintln!("zohara-shell: cannot do '{action}' here"),
        }
    } else if event == "settings:open" {
        start(&["zohara-settings".to_owned()]);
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
        };
        assert_eq!(Level::from_line(&level.to_line()), Some(level));
        assert_eq!(Level::from_line("osd volume 200 0"), None);
        assert_eq!(Level::from_line("quit"), None);
    }

    #[test]
    fn power_entries_have_their_commands() {
        assert_eq!(
            power_command("shutdown", None).unwrap(),
            ["systemctl", "poweroff"]
        );
        assert_eq!(
            power_command("logout", Some("3")).unwrap(),
            ["loginctl", "terminate-session", "3"]
        );
        assert_eq!(power_command("logout", None), None);
        assert_eq!(power_command("format-disk", Some("3")), None);
    }
}
