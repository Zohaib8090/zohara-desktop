//! X11 programs, through `xwayland-satellite`: it starts Xwayland, is its window manager and hands every X window to
//! us as an ordinary window. The session starts it when it is installed, gives the programs it starts its `DISPLAY`,
//! starts it again a few times if it dies and ends it with the session. Without it everything else works as before.
//!
//! All X programs share one X server and can read and control **each other**. The satellite reaches the compositor by a
//! socket of its own (`<socket>-x11`), whose connections are refused what reads or drives other programs: see
//! [`may_use`]. That limits what comes through X; it is no sandbox, since an X program is a program of this person and
//! can connect to the ordinary socket like any other.

use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Arc,
    time::{Duration, Instant},
};

use smithay::{
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        wayland_server::Client,
    },
    wayland::socket::ListeningSocketSource,
};

use crate::state::{ClientState, State};

/// At most this many new starts within [`WITHIN`]; after that X programs are off for the rest of the session.
const MOST_RESTARTS: usize = 5;
const WITHIN: Duration = Duration::from_secs(600);
/// How long programs of the session wait for the X server before they are started anyway.
const PATIENCE: Duration = Duration::from_secs(5);
/// The pause before it is started again, and how long the old X server is given to leave its number.
const PAUSE: Duration = Duration::from_secs(1);
const LEAVE: Duration = Duration::from_secs(5);
const LAST_NUMBER: u32 = 32;

/// What a connection that came through the satellite may use. It is refused reading the screen, typing for others,
/// arranging screens, locking, clipboard tools' access, bars and the window list, whatever the environment allows.
pub fn may_use(client: &Client) -> bool {
    !client.get_data::<ClientState>().is_some_and(|c| c.x11)
}

#[derive(Default)]
enum Run {
    #[default]
    NotStarted,
    Running {
        child: Child,
        since: Instant,
        ready: bool,
    },
    Waiting {
        since: Instant,
    },
    /// Switched off, not installed, or given up.
    Off,
}

#[derive(Default)]
pub struct X11 {
    run: Run,
    number: Option<u32>,
    /// The name of the Wayland socket that is the satellite's.
    socket: String,
    restarts: Restarts,
}

#[derive(Default)]
struct Restarts(Vec<Instant>);

impl Restarts {
    fn allow(&mut self, now: Instant) -> bool {
        self.0.retain(|t| now.duration_since(*t) < WITHIN);
        if self.0.len() >= MOST_RESTARTS {
            return false;
        }
        self.0.push(now);
        true
    }
}

fn lock_file(number: u32) -> PathBuf {
    format!("/tmp/.X{number}-lock").into()
}

fn socket_file(number: u32) -> PathBuf {
    format!("/tmp/.X11-unix/X{number}").into()
}

/// The process an X server's lock file names.
fn lock_owner(contents: &str) -> Option<u32> {
    contents.trim().parse().ok().filter(|pid| *pid > 0)
}

/// Nothing has this number.
fn unused(number: u32) -> bool {
    !lock_file(number).exists() && !socket_file(number).exists()
}

/// Our old number can be had again: nothing is there, or only what a dead server left (which Xwayland removes).
fn left(number: u32) -> bool {
    if unused(number) {
        return true;
    }
    std::fs::read_to_string(lock_file(number))
        .ok()
        .and_then(|c| lock_owner(&c))
        .is_some_and(|pid| !Path::new(&format!("/proc/{pid}")).exists())
}

/// The number to use: the one we had, so programs started before still find the server, else the first free one.
fn choose(before: Option<u32>, left: impl Fn(u32) -> bool, unused: impl Fn(u32) -> bool) -> Option<u32> {
    before.filter(|n| left(*n)).or_else(|| (0..=LAST_NUMBER).find(|n| unused(*n)))
}

impl X11 {
    /// The process id of the satellite, while it runs.
    pub fn satellite_pid(&self) -> Option<u32> {
        match &self.run {
            Run::Running { child, .. } => Some(child.id()),
            _ => None,
        }
    }

    /// The `DISPLAY` for a program started now.
    pub fn display(&self) -> Option<String> {
        match self.run {
            Run::Running { .. } | Run::Waiting { .. } => self.number.map(|n| format!(":{n}")),
            _ => None,
        }
    }

    pub fn to_start(&self) -> bool {
        matches!(self.run, Run::NotStarted)
    }

    /// The X server is still coming up: programs that may want it wait a moment.
    pub fn holds_programs(&self) -> bool {
        matches!(&self.run, Run::Running { ready: false, since, .. } if since.elapsed() < PATIENCE)
    }
}

impl Drop for X11 {
    /// The session ends. Xwayland ends by itself once the satellite is gone.
    fn drop(&mut self) {
        if let Run::Running { child, .. } = &mut self.run {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl State {
    /// Starts the satellite, once, if it is wanted and installed. `ZOHARA_X11=0` switches it off,
    /// `ZOHARA_X11_SATELLITE` names another program; neither can be set in the settings file.
    pub fn start_x11(&mut self) {
        self.x11.run = Run::Off;
        if std::env::var_os("ZOHARA_X11").is_some_and(|v| v == "0") {
            return;
        }
        let name = format!("{}-x11", self.socket_name.to_string_lossy());
        let socket = match ListeningSocketSource::with_name(&name) {
            Ok(socket) => socket,
            Err(e) => {
                eprintln!("zohara-session: no X11 programs, no socket for them: {e}");
                return;
            }
        };
        let added = self.handle.insert_source(socket, |stream, _, state| {
            let _ = state.display_handle.insert_client(stream, Arc::new(ClientState { x11: true, ..Default::default() }));
        });
        if added.is_err() {
            eprintln!("zohara-session: no X11 programs, their socket could not be watched");
            return;
        }
        self.x11.socket = name;
        self.run_satellite();
        if matches!(self.x11.run, Run::Off) {
            return;
        }
        let watched = self.handle.insert_source(Timer::from_duration(Duration::from_millis(100)), |_, _, state| {
            state.watch_satellite();
            match state.x11.run {
                Run::Off => TimeoutAction::Drop,
                Run::Running { ready: true, .. } => TimeoutAction::ToDuration(Duration::from_millis(500)),
                _ => TimeoutAction::ToDuration(Duration::from_millis(100)),
            }
        });
        if watched.is_err() {
            eprintln!("zohara-session: the X server will not be started again if it ends");
        }
    }

    fn run_satellite(&mut self) {
        self.x11.run = Run::Off;
        let Some(number) = choose(self.x11.number, left, unused) else {
            eprintln!("zohara-session: no X11 programs, every display number is taken");
            return;
        };
        let program = std::env::var_os("ZOHARA_X11_SATELLITE").unwrap_or_else(|| "xwayland-satellite".into());
        let started = Command::new(&program)
            .arg(format!(":{number}"))
            .env("WAYLAND_DISPLAY", &self.x11.socket)
            .env("XCURSOR_SIZE", self.cursors.borrow().size().to_string())
            .env_remove("WAYLAND_SOCKET")
            .env_remove("DISPLAY")
            .stdin(Stdio::null())
            .spawn();
        match started {
            Ok(child) => {
                eprintln!("zohara-session: X11 programs use DISPLAY=:{number}");
                self.x11.number = Some(number);
                self.x11.run = Run::Running { child, since: Instant::now(), ready: false };
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                eprintln!("zohara-session: no X11 programs, xwayland-satellite is not installed");
            }
            Err(e) => eprintln!("zohara-session: no X11 programs, xwayland-satellite could not be started: {e}"),
        }
    }

    fn watch_satellite(&mut self) {
        let number = self.x11.number;
        match &mut self.x11.run {
            Run::Running { child, ready, .. } => {
                if let Ok(None) = child.try_wait() {
                    *ready = *ready || number.is_some_and(|n| socket_file(n).exists() && lock_file(n).exists());
                    return;
                }
                if self.x11.restarts.allow(Instant::now()) {
                    eprintln!("zohara-session: xwayland-satellite ended, starting it again");
                    self.x11.run = Run::Waiting { since: Instant::now() };
                } else {
                    eprintln!("zohara-session: xwayland-satellite keeps ending, no more X11 programs in this session");
                    self.x11.run = Run::Off;
                }
            }
            Run::Waiting { since } => {
                let waited = since.elapsed();
                if waited >= PAUSE && (number.is_none_or(left) || waited >= LEAVE) {
                    self.run_satellite();
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_number_is_kept_when_it_is_left() {
        assert_eq!(choose(Some(3), |_| true, |_| true), Some(3));
        assert_eq!(choose(Some(3), |_| false, |n| n == 5), Some(5));
    }

    #[test]
    fn the_first_unused_number_is_taken() {
        assert_eq!(choose(None, |_| true, |n| n > 1), Some(2));
        assert_eq!(choose(None, |_| true, |_| false), None);
    }

    #[test]
    fn lock_files_name_a_process() {
        assert_eq!(lock_owner("      1234\n"), Some(1234));
        assert_eq!(lock_owner(""), None);
        assert_eq!(lock_owner("0\n"), None);
        assert_eq!(lock_owner("junk"), None);
    }

    #[test]
    fn only_so_many_restarts_in_a_while() {
        let mut r = Restarts::default();
        let start = Instant::now();
        for _ in 0..MOST_RESTARTS {
            assert!(r.allow(start));
        }
        assert!(!r.allow(start + Duration::from_secs(1)));
        assert!(r.allow(start + WITHIN));
    }

    #[test]
    fn nothing_is_offered_before_it_runs() {
        let mut x = X11::default();
        x.number = Some(1);
        assert_eq!(x.display(), None);
        assert!(x.to_start() && !x.holds_programs());
        x.run = Run::Waiting { since: Instant::now() };
        assert_eq!(x.display().as_deref(), Some(":1"));
        x.run = Run::Off;
        assert_eq!(x.display(), None);
    }
}
