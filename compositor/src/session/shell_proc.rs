//! The shell, started by the compositor itself (`--shell`), on a connection of its own. That connection is the only one
//! that may ask for the pictures of windows (`thumbs`, `capture.rs`): the shell's other connections, and every other
//! program of the same person, are not offered them, whatever file they run from.
//!
//! The picture connection is the shell's standard input (a socket pair made here, no name or secret in the environment),
//! and `--pictures-on-stdin` says so. The shell takes it at its start and gives its standard input to /dev/null
//! (`shell-parts/src/guard.rs`), so no program the shell starts inherits it. The shell starts again when it stops, at
//! most a few times a minute. The rules here are pure and tested; the spawn is `State::start_shell`.
//!
//! The shell also gets a private line to the compositor (`--link-with-pictures`): a pair of datagram sockets made here,
//! whose one end goes to it over the picture connection before anything else is said there. On it the compositor says
//! what is shared and recorded, for the shell's signs, and the shell sends what it asks for. No other program can write
//! or listen there, as it could with a file or a socket in the runtime folder.
//!
//! The shell does not get the variables that can load code into it (`held`). They reach it under another name, which no
//! library reads, and it gives them back to the programs it starts (`shell-services/src/child_env.rs`).

use std::{
    collections::VecDeque,
    ffi::{OsStr, OsString},
    io::IoSlice,
    mem::MaybeUninit,
    os::{
        fd::{AsFd, OwnedFd},
        unix::net::{UnixDatagram, UnixStream},
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
use smithay::reexports::calloop::{
    Interest, Mode, PostAction, RegistrationToken,
    generic::Generic,
    timer::{TimeoutAction, Timer},
};

use crate::state::{ClientState, State};

/// The shell's program name.
pub const SHELL: &str = "zohara-shell";

/// The packaged program, preferred over whatever the PATH finds.
const PACKAGED: &str = "/usr/bin/zohara-shell";

/// Most starts in `START_WINDOW` (the first one too). Past that the compositor stops trying for this session and says so.
pub const MOST_STARTS: usize = 4;
pub const START_WINDOW: Duration = Duration::from_secs(60);

/// The pause before a shell that stopped is started again, so that a passing fault does not use up every start.
const PAUSE: Duration = Duration::from_secs(1);

/// The argument that tells the shell its standard input is the picture connection.
const PICTURES_ARG: &str = "--pictures-on-stdin";

/// The argument that tells the shell its standard output is the keys connection (the on-screen keyboard's keys).
pub const KEYS_ARG: &str = "--keys-on-stdout";

/// The argument that says the private line's end comes over the picture connection (`shell-parts/src/guard.rs`).
const LINK_ARG: &str = "--link-with-pictures";

/// The longest request the shell sends on the line.
const MOST_ASKED: usize = 256;
/// The most of them read at once.
const MOST_AT_ONCE: usize = 16;

/// The compositor's end of the private line.
struct Link {
    socket: UnixDatagram,
    token: Option<RegistrationToken>,
    /// What the shell was last told, a datagram each.
    told: Vec<String>,
}

/// Puts one descriptor on a stream, beside one byte: the other end takes both before it reads anything else.
fn send_descriptor(stream: &UnixStream, descriptor: impl AsFd) -> std::io::Result<()> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut ancillary = SendAncillaryBuffer::new(&mut space);
    let descriptors = [descriptor.as_fd()];
    ancillary.push(SendAncillaryMessage::ScmRights(&descriptors));
    sendmsg(stream, &[IoSlice::new(&[0])], &mut ancillary, SendFlags::NOSIGNAL)?;
    Ok(())
}

/// The name a held variable reaches the shell under, and the list of variables set for the shell alone. Both are read in
/// `shell-services/src/child_env.rs`: keep them the same there.
const HELD: &str = "ZOHARA_HELD_";
const ADDED: &str = "ZOHARA_SHELL_ADDED";

/// Variables the shell must not have, by the start of their name: the loader, and the modules, drivers, layers and
/// loaders of the libraries the shell links.
const HELD_PREFIXES: &[&str] = &[
    "LD_", "GIO_", "GSETTINGS_", "GDK_PIXBUF_", "GLYCIN_", "GST_", "PANGO_", "VK_", "__VK_", "EGL_", "__EGL_", "__GLX_", "__GL_",
    "LIBGL_", "MESA_", "GALLIUM_", "GBM_", "LIBVA_", "VDPAU_", "GNUTLS_", "P11_KIT_", "OPENSSL_", "MALLOC_",
];

/// The same, by their whole name: GTK's module and data folders, and what glibc and Xlib load from.
const HELD_NAMES: &[&str] = &[
    "GTK_MODULES", "GTK3_MODULES", "GTK_PATH", "GTK_EXE_PREFIX", "GTK_DATA_PREFIX", "GTK_IM_MODULE_FILE", "GTK_MEDIA",
    "G_RESOURCE_OVERLAYS", "GCONV_PATH", "GETCONF_DIR", "LOCPATH", "NLSPATH", "TZDIR", "GLIBC_TUNABLES", "HOSTALIASES",
    "LOCALDOMAIN", "RES_OPTIONS", "RESOLV_HOST_CONF", "NIS_PATH", "XLOCALEDIR", "XLOCALELIBDIR",
];

/// Whether the shell must not have this variable. Every `..._DEBUG` switch is one too.
pub fn held(name: &str) -> bool {
    HELD_NAMES.contains(&name) || HELD_PREFIXES.iter().any(|p| name.starts_with(p)) || name.ends_with("_DEBUG")
}

/// The shell's environment, made from the compositor's `vars`: all of it, but the variables of `held` go in under
/// `HELD` + their name. GTK's Vulkan and Vulkan's implicit layers are turned off for the shell, because the Vulkan
/// loader takes layers and drivers, which are code, from the person's own folders.
pub fn shell_env(vars: impl IntoIterator<Item = (OsString, OsString)>) -> Vec<(OsString, OsString)> {
    let mut out = Vec::new();
    let mut disabled = OsString::new();
    for (name, value) in vars {
        match name.to_str() {
            // a descriptor's number: handed to nobody
            Some("WAYLAND_SOCKET") => {}
            // left from an outer session: only ours count
            Some(n) if n == ADDED || n.starts_with(HELD) => {}
            Some(n) if held(n) => out.push((format!("{HELD}{n}").into(), value)),
            Some("GDK_DISABLE") => {
                out.push((format!("{HELD}GDK_DISABLE").into(), value.clone()));
                disabled = value;
            }
            _ => out.push((name, value)),
        }
    }
    if !disabled.is_empty() {
        disabled.push(",");
    }
    disabled.push("vulkan");
    out.push(("GDK_DISABLE".into(), disabled));
    out.push(("VK_LOADER_LAYERS_DISABLE".into(), "~implicit~".into()));
    out.push((ADDED.into(), "GDK_DISABLE,VK_LOADER_LAYERS_DISABLE".into()));
    out
}

/// The shell's program: the packaged one when `is_file` says it is there, else the first `SHELL` in the PATH that is an
/// absolute file. A relative PATH entry is skipped: the program must not come from the working directory.
pub fn find_program(path: Option<&OsStr>, is_file: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    if is_file(Path::new(PACKAGED)) {
        return Some(PathBuf::from(PACKAGED));
    }
    std::env::split_paths(path?).filter(|dir| dir.is_absolute()).map(|dir| dir.join(SHELL)).find(|p| is_file(p))
}

/// Records a start at `now` if the shell may be started: fewer than `MOST_STARTS` in the last `START_WINDOW`.
pub fn may_start(starts: &mut VecDeque<Instant>, now: Instant) -> bool {
    while starts.front().is_some_and(|&t| now.duration_since(t) > START_WINDOW) {
        starts.pop_front();
    }
    if starts.len() >= MOST_STARTS {
        return false;
    }
    starts.push_back(now);
    true
}

/// The shell as the compositor runs it: which program, with which arguments, and the child while it lives.
#[derive(Default)]
pub struct ShellRun {
    /// Found once at start (`find_program`).
    pub program: Option<PathBuf>,
    /// The arguments the shell is started with (`--shell-arg`).
    pub args: Vec<String>,
    /// Whether the compositor starts the shell at all (`--shell`).
    wanted: bool,
    child: Option<Child>,
    starts: VecDeque<Instant>,
    given_up: bool,
    link: Option<Link>,
}

impl ShellRun {
    pub fn new(program: Option<PathBuf>, args: Vec<String>) -> Self {
        Self { program, args, wanted: true, ..Default::default() }
    }

    /// Whether the shell should be running now: wanted, not running, and not given up on.
    pub fn due(&self) -> bool {
        self.wanted && self.child.is_none() && !self.given_up
    }

    /// Takes the child away when it has ended, and says how. True when it did.
    pub fn reap(&mut self) -> bool {
        let Some(Ok(Some(status))) = self.child.as_mut().map(Child::try_wait) else { return false };
        eprintln!("zohara-session: the shell stopped ({status})");
        self.child = None;
        true
    }

    /// Whether the last start was long enough ago.
    fn rested(&self, now: Instant) -> bool {
        self.starts.back().is_none_or(|&t| now.saturating_duration_since(t) >= PAUSE)
    }

    /// The process of the shell we started, while it lives (or is not yet reaped, so the number is not another's).
    pub fn pid(&self) -> Option<u32> {
        self.child.as_ref().map(Child::id)
    }

    pub fn give_up(&mut self) {
        self.given_up = true;
    }

    /// Whether a shell of our own was wanted and none will run any more: nothing could show that the screen is shared
    /// or recorded.
    pub fn lost(&self) -> bool {
        self.wanted && self.given_up
    }

    pub fn set_child(&mut self, child: Child) {
        self.child = Some(child);
    }
}

impl State {
    /// Looks at the shell once a second, so that a shell that stopped is started again even when nothing else happens.
    pub fn watch_shell(&mut self) {
        if !self.shell.wanted {
            return;
        }
        let every = Duration::from_secs(1);
        let added = self.handle.insert_source(Timer::from_duration(every), move |_, _, state| {
            state.tend_shell(Instant::now());
            if state.shell.given_up { TimeoutAction::Drop } else { TimeoutAction::ToDuration(every) }
        });
        if let Err(e) = added {
            eprintln!("zohara-session: a shell that stops will not be started again: {e}");
        }
    }

    /// Starts the shell when it is due and there is a screen. Gives up for good when it keeps stopping.
    pub fn tend_shell(&mut self, now: Instant) {
        if self.shell.reap() {
            // the shell that asked for a peek cannot end it any more
            self.peek = None;
            self.drop_shell_link();
        }
        if !self.shell.due() || !self.shell.rested(now) || self.space.outputs().next().is_none() {
            return;
        }
        // after the session's first programs (they tell the services the display), and once the X server has its number
        if !self.pending_run.is_empty() || self.x11.to_start() || self.x11.holds_programs() {
            return;
        }
        // the portal service refuses a shell older than itself, and may have to be started again for screen sharing
        if !self.share.settled(now) {
            return;
        }
        if self.shell.program.is_none() {
            eprintln!("zohara-session: no {SHELL} found; the shell is not started");
            self.lose_the_shell();
            return;
        }
        if !may_start(&mut self.shell.starts, now) {
            eprintln!("zohara-session: the shell stopped {MOST_STARTS} times in {} seconds; not starting it again", START_WINDOW.as_secs());
            self.lose_the_shell();
            return;
        }
        self.start_shell();
    }

    /// No shell of ours runs again this session: what would go on with no sign of it ends.
    fn lose_the_shell(&mut self) {
        self.shell.give_up();
        self.share_end_all();
        self.record_end_all();
    }

    /// The end of the line the shell is given, with our end kept and listened to.
    fn link_shell(&mut self, pictures: &UnixStream) -> std::io::Result<()> {
        let (ours, theirs) = UnixDatagram::pair()?;
        ours.set_nonblocking(true)?;
        send_descriptor(pictures, &theirs)?;
        let source = Generic::new(ours.try_clone()?, Interest::READ, Mode::Level);
        let added = self.handle.insert_source(source, |_, socket, state| {
            let mut buffer = [0u8; MOST_ASKED];
            for _ in 0..MOST_AT_ONCE {
                let Ok(n) = socket.recv(&mut buffer) else { break };
                // only the shell has the other end
                let shell = state.shell.pid();
                state.request_from(&buffer[..n], shell);
            }
            Ok(PostAction::Continue)
        });
        let token = added.map_err(|e| std::io::Error::other(e.to_string()))?;
        self.shell.link = Some(Link { socket: ours, token: Some(token), told: Vec::new() });
        Ok(())
    }

    fn drop_shell_link(&mut self) {
        if let Some(token) = self.shell.link.take().and_then(|mut l| l.token.take()) {
            self.handle.remove(token);
        }
    }

    /// Called every round: tells the shell what is shared and recorded now, and whether another program's surface lies
    /// over its bars, when that has changed. A shell that does not read is told at a later round.
    pub fn sync_shell_link(&mut self) {
        if self.shell.link.is_none() {
            return;
        }
        let (sharing, recording) = (self.share.sharing_now(), self.record.recording_now());
        let covered = !(sharing.is_empty() && recording.is_empty()) && self.bars_covered();
        let now = vec![
            format!("sharing\n{sharing}"),
            format!("recording\n{recording}"),
            format!("covered\n{}", if covered { "yes" } else { "no" }),
        ];
        let Some(link) = &mut self.shell.link else { return };
        if link.told != now && now.iter().all(|line| link.socket.send(line.as_bytes()).is_ok()) {
            link.told = now;
        }
    }

    /// Starts the shell on a connection of its own that may ask for window pictures, with the environment of `shell_env`.
    fn start_shell(&mut self) {
        let Some(program) = self.shell.program.clone() else { return };
        let (ours, theirs) = match UnixStream::pair() {
            Ok(pair) => pair,
            Err(e) => {
                eprintln!("zohara-session: could not start the shell: {e}");
                return;
            }
        };
        self.drop_shell_link();
        // sent before the connection is served, so that it is the first thing on it
        let linked = self.link_shell(&ours);
        if let Err(e) = &linked {
            eprintln!("zohara-session: the shell has no private line, so no signs: {e}");
        }
        let data = ClientState { shell: AtomicBool::new(true), ..Default::default() };
        if let Err(e) = self.display_handle.insert_client(ours, Arc::new(data)) {
            eprintln!("zohara-session: could not start the shell: {e}");
            return;
        }
        // the keys connection (on-screen keyboard) is the shell's standard output; without it the shell has no keys
        let keys = match UnixStream::pair() {
            Ok((ours, theirs)) => {
                let data = ClientState { keys: AtomicBool::new(true), ..Default::default() };
                match self.display_handle.insert_client(ours, Arc::new(data)) {
                    Ok(_) => Some(theirs),
                    Err(e) => {
                        eprintln!("zohara-session: the shell has no keyboard connection: {e}");
                        None
                    }
                }
            }
            Err(e) => {
                eprintln!("zohara-session: the shell has no keyboard connection: {e}");
                None
            }
        };
        let mut command = Command::new(&program);
        command.args(&self.shell.args).arg(PICTURES_ARG).env_clear().envs(shell_env(std::env::vars_os()));
        if linked.is_ok() {
            command.arg(LINK_ARG);
        }
        if keys.is_some() {
            command.arg(KEYS_ARG);
        }
        command.env("WAYLAND_DISPLAY", &self.socket_name).env("XDG_SESSION_TYPE", "wayland").envs(self.cursors.borrow().env());
        match self.x11.display() {
            Some(display) => command.env("DISPLAY", display),
            None => command.env_remove("DISPLAY"),
        };
        command.stdin(Stdio::from(OwnedFd::from(theirs)));
        if let Some(keys) = keys {
            command.stdout(Stdio::from(OwnedFd::from(keys)));
        }
        match command.spawn() {
            Ok(child) => self.shell.set_child(child),
            Err(e) => eprintln!("zohara-session: could not start the shell: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_packaged_shell_comes_first_and_relative_path_entries_are_skipped() {
        let path = std::ffi::OsString::from("relative:/opt/bin:/usr/local/bin");
        let found = |p: &Path| p == Path::new("/usr/local/bin/zohara-shell") || p == Path::new("/opt/bin/zohara-shell");
        assert_eq!(find_program(Some(&path), found), Some(PathBuf::from("/opt/bin/zohara-shell")));
        let packaged = |p: &Path| p == Path::new(PACKAGED) || p == Path::new("/opt/bin/zohara-shell");
        assert_eq!(find_program(Some(&path), packaged), Some(PathBuf::from(PACKAGED)));
        assert_eq!(find_program(Some(&path), |_| false), None);
        assert_eq!(find_program(None, |_| true), Some(PathBuf::from(PACKAGED)));
    }

    fn env_of(vars: &[(&str, &str)]) -> std::collections::BTreeMap<String, String> {
        let vars = vars.iter().map(|(n, v)| (OsString::from(n), OsString::from(v)));
        shell_env(vars).into_iter().map(|(n, v)| (n.into_string().unwrap(), v.into_string().unwrap())).collect()
    }

    #[test]
    fn what_loads_code_reaches_the_shell_only_under_another_name() {
        for name in [
            "LD_PRELOAD", "LD_LIBRARY_PATH", "LD_AUDIT", "GTK_MODULES", "GTK_PATH", "GTK_EXE_PREFIX", "GTK_DATA_PREFIX",
            "GIO_EXTRA_MODULES", "GIO_MODULE_DIR", "GSETTINGS_SCHEMA_DIR", "GDK_PIXBUF_MODULE_FILE", "GCONV_PATH",
            "GST_PLUGIN_PATH", "VK_LAYER_PATH", "VK_ICD_FILENAMES", "__EGL_VENDOR_LIBRARY_FILENAMES", "__GLX_VENDOR_LIBRARY_NAME",
            "LIBGL_DRIVERS_PATH", "MESA_LOADER_DRIVER_OVERRIDE", "GBM_BACKENDS_PATH", "LIBVA_DRIVERS_PATH", "G_DEBUG",
            "GSK_DEBUG", "GDK_DEBUG", "WAYLAND_DEBUG", "GLYCIN_DATA_DIR",
        ] {
            let env = env_of(&[(name, "x")]);
            assert_ne!(env.get(name).map(String::as_str), Some("x"), "{name} must not reach the shell");
            assert_eq!(env[&format!("{HELD}{name}")], "x", "{name} is kept for the programs");
        }
    }

    #[test]
    fn everything_else_is_the_persons_own() {
        for name in [
            "HOME", "PATH", "LANG", "LC_ALL", "XDG_DATA_DIRS", "SSH_AUTH_SOCK", "XAUTHORITY", "QT_QPA_PLATFORM", "GTK_IM_MODULE",
            "XMODIFIERS", "SDL_VIDEODRIVER", "MOZ_ENABLE_WAYLAND", "EDITOR", "GTK_THEME", "GSK_RENDERER", "SOMETHING_OF_MY_OWN",
        ] {
            assert_eq!(env_of(&[(name, "x")])[name], "x", "{name} is kept");
        }
    }

    #[test]
    fn a_descriptor_and_an_outer_sessions_held_variables_are_dropped() {
        let env = env_of(&[("WAYLAND_SOCKET", "7"), ("ZOHARA_HELD_LD_PRELOAD", "old"), ("ZOHARA_SHELL_ADDED", "PATH")]);
        assert!(!env.contains_key("WAYLAND_SOCKET") && !env.contains_key("ZOHARA_HELD_LD_PRELOAD"));
        assert_eq!(env[ADDED], "GDK_DISABLE,VK_LOADER_LAYERS_DISABLE");
    }

    #[test]
    fn the_shell_has_no_vulkan_and_the_persons_settings_of_it_are_kept() {
        let env = env_of(&[]);
        assert_eq!(env["GDK_DISABLE"], "vulkan");
        assert_eq!(env["VK_LOADER_LAYERS_DISABLE"], "~implicit~");
        let env = env_of(&[("GDK_DISABLE", "gl"), ("VK_LOADER_LAYERS_DISABLE", "~all~")]);
        assert_eq!(env["GDK_DISABLE"], "gl,vulkan");
        assert_eq!(env["ZOHARA_HELD_GDK_DISABLE"], "gl");
        assert_eq!(env["ZOHARA_HELD_VK_LOADER_LAYERS_DISABLE"], "~all~");
    }

    #[test]
    fn a_shell_that_stopped_rests_a_moment() {
        let mut run = ShellRun::new(Some(PathBuf::from("/x")), Vec::new());
        let t0 = Instant::now();
        assert!(run.rested(t0));
        may_start(&mut run.starts, t0);
        assert!(!run.rested(t0 + PAUSE / 2));
        assert!(run.rested(t0 + PAUSE));
    }

    #[test]
    fn the_shell_starts_at_most_a_few_times_a_minute() {
        let mut starts = VecDeque::new();
        let t0 = Instant::now();
        for i in 0..MOST_STARTS as u64 {
            assert!(may_start(&mut starts, t0 + Duration::from_secs(i)), "start {i} is allowed");
        }
        assert!(!may_start(&mut starts, t0 + Duration::from_secs(10)), "one start too many in a minute is refused");
        assert!(may_start(&mut starts, t0 + START_WINDOW + Duration::from_secs(5)), "after the minute it may start again");
    }

    #[test]
    fn a_shell_that_was_never_given_is_not_due() {
        let run = ShellRun::default();
        assert!(!run.due());
        assert!(ShellRun::new(Some(PathBuf::from("/x")), Vec::new()).due());
    }
}
