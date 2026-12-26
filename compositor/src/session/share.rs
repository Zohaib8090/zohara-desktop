//! Screen sharing (calls, OBS). Programs ask the portal service for it over D-Bus; the portal service hands the ask to
//! `xdg-desktop-portal-wlr`, which copies the pictures into PipeWire. The compositor starts that program itself
//! (`--sharing`), on a private connection (`ClientState::sharer`), because no other program may read the screen.
//!
//! The person always chooses what is shown. The portal program runs `zohara-session --choose-share` for each ask; that
//! asks the running compositor over the control socket, which has the shell show the picker. The shell's answer (known by
//! its process) lets the portal program read that one screen or window, once: a program that talks to the portal program
//! directly, and names a screen nobody chose, is given nothing.
//!
//! A share is not a screenshot: a picture is sent only when something in it changed, a dark or locked screen makes it wait
//! and does not end it, and it follows a window that changes size. The drawing is in `share_draw.rs`.

use std::{
    collections::VecDeque,
    ffi::OsStr,
    os::unix::net::UnixDatagram,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use smithay::{
    output::WeakOutput,
    reexports::wayland_server::{Client, protocol::wl_shm},
    utils::{Buffer as BufferCoords, Size},
    wayland::{
        image_capture_source::ImageCaptureSource,
        image_copy_capture::{BufferConstraints, CaptureFailureReason, Frame, FrameRef, Session, SessionRef},
    },
};

use crate::{
    capture::Ident,
    control,
    shell_proc::may_start,
    state::{ClientState, State},
};

/// The program that turns the portal's asks into PipeWire streams, and the settings it is given: never the person's own
/// file, which any program could write "do not ask" into.
const PORTAL: &str = "/usr/lib/xdg-desktop-portal-wlr";
const PORTAL_SETTINGS: &str = "/usr/share/zohara/share-portal.conf";

/// Run once, before the shell is started. The portal service looks only once, as it starts, at what its helpers can do:
/// one left from another session, or one that was faster than ours, is started again. Later would be too late, because it
/// refuses the shell if it starts after it. `zohara-session.target` is up once the services know the display.
const SETTLE: &str = r#"name=org.freedesktop.impl.portal.desktop.wlr
n=0
until [ "$(busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus NameHasOwner s $name 2>/dev/null)" = "b true" ] &&
    systemctl --user --quiet is-active zohara-session.target; do
    n=$((n + 1))
    [ "$n" -ge 30 ] && break
    sleep 0.1
done
exec systemctl --user try-restart xdg-desktop-portal.service"#;

/// The shell waits for `SETTLE` at most this long.
const SETTLE_MOST: Duration = Duration::from_secs(6);

/// A choice is good for this long: the program that asked starts its share at once.
const CHOICE_LASTS: Duration = Duration::from_secs(60);

/// How long the picker may stay unanswered. The portal program does nothing else meanwhile, and does not read what the
/// compositor tells it: too long, and its connection would fill up.
const PICK_LASTS: Duration = Duration::from_secs(120);

/// A window being resized: the share takes its new size when it has kept it this long. Until then it is cut or padded.
const SIZE_SETTLES: Duration = Duration::from_millis(300);

/// Longest line sent to the shell (its buffer is 8192 bytes), and longest texts in it, in characters.
const MOST_LINE: usize = 7000;
const MOST_APP: usize = 64;
const MOST_TITLE: usize = 100;

/// What is shared: a screen by its name, or a window by its `ext-foreign-toplevel-list` identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Screen(String),
    Window(String),
}

impl Target {
    /// `screen eDP-1` or `window IDENTIFIER`.
    pub fn parse(words: &str) -> Option<Self> {
        let (kind, name) = words.trim().split_once(' ')?;
        let plain = !name.is_empty() && name.len() <= 64 && name.chars().all(|c| c.is_ascii_graphic());
        match kind {
            "screen" if plain => Some(Self::Screen(name.to_owned())),
            "window" if plain => Some(Self::Window(name.to_owned())),
            _ => None,
        }
    }

    /// As the portal program reads it from its chooser.
    fn choice(&self) -> String {
        match self {
            Self::Screen(name) => format!("Monitor: {name}"),
            Self::Window(ident) => format!("Window: {ident}"),
        }
    }
}

/// The shell's answer to a picker: the number of the picker, and what was chosen (nothing: the person said no).
/// `12 screen eDP-1`, `12 window IDENTIFIER` or `12 none`.
pub fn parse_answer(rest: &str) -> Option<(u64, Option<Target>)> {
    let (serial, choice) = rest.trim().split_once(' ')?;
    let serial = serial.parse().ok()?;
    if choice.trim() == "none" {
        return Some((serial, None));
    }
    Target::parse(choice).map(|t| (serial, Some(t)))
}

/// What the picker offers.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Offer {
    /// Name, and what to call it.
    pub screens: Vec<(String, String)>,
    /// Identifier, program, title.
    pub windows: Vec<(String, String, String)>,
}

fn clean(text: &str, most: usize) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(most).collect()
}

impl Offer {
    /// The line for the shell (`shell-model/src/share.rs` reads it), words with a zero byte between them. Windows that do
    /// not fit are taken out of the offer, the last ones first.
    fn line(&mut self, serial: u64) -> Vec<u8> {
        let mut line = format!("share\0ask\0{serial}");
        for (name, label) in &self.screens {
            line += &format!("\0screen\0{}\0{}", clean(name, MOST_APP), clean(label, MOST_TITLE));
        }
        let mut fitting = 0;
        for (ident, app, title) in &self.windows {
            let more = format!("\0window\0{ident}\0{}\0{}", clean(app, MOST_APP), clean(title, MOST_TITLE));
            if line.len() + more.len() > MOST_LINE {
                break;
            }
            line += &more;
            fitting += 1;
        }
        self.windows.truncate(fitting);
        line.into_bytes()
    }

    fn has(&self, target: &Target) -> bool {
        match target {
            Target::Screen(name) => self.screens.iter().any(|(n, _)| n == name),
            Target::Window(ident) => self.windows.iter().any(|(i, ..)| i == ident),
        }
    }
}

/// A picker that is on the screen.
struct Asking {
    serial: u64,
    offer: Offer,
    /// The chooser that waits for the answer, and the shell that shows the picker.
    chooser: u32,
    shell: u32,
    since: Instant,
}

/// A share that is running.
pub struct Live {
    pub session: Session,
    pub target: Target,
    /// The size its pictures have, and the size its window has taken since.
    pub size: Size<i32, BufferCoords>,
    changing: Option<(Size<i32, BufferCoords>, Instant)>,
    /// The picture asked for. It waits here until something changed.
    pub frame: Option<Frame>,
    #[cfg(feature = "drm")]
    pub canvas: Option<crate::share_draw::Canvas>,
}

/// The portal program, while it runs.
#[derive(Default)]
struct Portal {
    child: Option<Child>,
    starts: VecDeque<Instant>,
    looked: Option<Instant>,
    given_up: bool,
}

#[derive(Default)]
pub struct Share {
    /// Set by `--sharing`.
    wanted: bool,
    portal: Portal,
    settling: Option<(Child, Instant)>,
    asking: Option<Asking>,
    serial: u64,
    /// What was chosen and not shared yet.
    choices: Vec<(Target, Instant)>,
    pub live: Vec<Live>,
}

impl Share {
    /// Whether something is shared now.
    pub fn running(&self) -> bool {
        !self.live.is_empty()
    }

    /// `portal_there`: the portal program and its settings are installed.
    pub fn new(wanted: bool, portal_there: bool) -> Self {
        if wanted && !portal_there {
            eprintln!("zohara-session: no screen sharing: {PORTAL} or {PORTAL_SETTINGS} is not installed");
        }
        Self { wanted: wanted && portal_there, ..Default::default() }
    }

    /// Whether the portals are as they should be when the shell starts.
    pub fn settled(&mut self, now: Instant) -> bool {
        if !self.wanted || self.portal.given_up {
            return true;
        }
        match self.settling.as_mut() {
            // the portal program has not been started yet
            None => !self.portal.starts.is_empty(),
            Some((child, since)) => {
                let over = !matches!(child.try_wait(), Ok(None)) || now.duration_since(*since) >= SETTLE_MOST;
                if over {
                    self.settling = None;
                }
                over
            }
        }
    }
}

pub fn installed() -> bool {
    Path::new(PORTAL).is_file() && Path::new(PORTAL_SETTINGS).is_file()
}

/// Takes the choice for this target, if the person made it a moment ago. Each is good for one share.
fn take_choice(choices: &mut Vec<(Target, Instant)>, target: &Target, now: Instant) -> bool {
    choices.retain(|(_, at)| now.duration_since(*at) < CHOICE_LASTS);
    let Some(at) = choices.iter().position(|(t, _)| t == target) else { return false };
    choices.remove(at);
    true
}

/// The new size a share takes, once its window has kept that size for `SIZE_SETTLES`.
fn settle_size<T: PartialEq + Copy>(have: T, now_is: T, changing: &mut Option<(T, Instant)>, now: Instant) -> Option<T> {
    if now_is == have {
        *changing = None;
        return None;
    }
    match *changing {
        Some((size, since)) if size == now_is => (now.duration_since(since) >= SIZE_SETTLES).then(|| {
            *changing = None;
            now_is
        }),
        _ => {
            *changing = Some((now_is, now));
            None
        }
    }
}

pub fn constraints(size: Size<i32, BufferCoords>) -> BufferConstraints {
    BufferConstraints { size, shm: vec![wl_shm::Format::Xrgb8888, wl_shm::Format::Argb8888], dma: None }
}

fn is_sharer(client: Option<Client>) -> bool {
    client.is_some_and(|c| c.get_data::<ClientState>().is_some_and(|c| c.sharer))
}

fn target_of(source: &ImageCaptureSource) -> Option<Target> {
    if let Some(ident) = source.user_data().get::<Ident>() {
        return Some(Target::Window(ident.0.clone()));
    }
    source.user_data().get::<WeakOutput>()?.upgrade().map(|o| Target::Screen(o.name()))
}

fn alive(pid: u32) -> bool {
    Path::new("/proc").join(pid.to_string()).exists()
}

fn chooser_socket(pid: u32) -> String {
    format!("zohara-share-{pid}")
}

impl State {
    /// Starts the portal program when it is due, once a second at most. It goes with the compositor, whose connection it
    /// holds; one that stopped (PipeWire started again, say) is started again, a few times a minute at most.
    pub fn tend_share_portal(&mut self, now: Instant) {
        let portal = &mut self.share.portal;
        if !self.share.wanted || portal.given_up || portal.looked.is_some_and(|at| now.duration_since(at) < Duration::from_secs(1)) {
            return;
        }
        // after the session's first programs, which tell the services the display
        if !self.pending_run.is_empty() || self.space.outputs().next().is_none() {
            return;
        }
        portal.looked = Some(now);
        if let Some(child) = portal.child.as_mut() {
            match child.try_wait() {
                Ok(Some(status)) => eprintln!("zohara-session: the screen sharing program stopped ({status})"),
                _ => return,
            }
            portal.child = None;
        }
        let first = portal.starts.is_empty();
        if !may_start(&mut portal.starts, now) {
            eprintln!("zohara-session: the screen sharing program keeps stopping; not starting it again");
            portal.given_up = true;
            return;
        }
        let mut command = Command::new(PORTAL);
        command.args(["--replace", "--config", PORTAL_SETTINGS]).env("ZOHARA_DISPLAY", &self.socket_name);
        let data = ClientState { sharer: true, ..Default::default() };
        self.share.portal.child = self.start_on_own_connection(command, data, false, "start the screen sharing program");
        if first {
            let settle = Command::new("sh").arg("-c").arg(SETTLE).stdin(Stdio::null()).stdout(Stdio::null()).spawn();
            match settle {
                Ok(child) => self.share.settling = Some((child, now)),
                Err(e) => eprintln!("zohara-session: the portal service was not told of screen sharing: {e}"),
            }
        }
    }

    /// The portal program asks what to share (`choose`): the shell shows its picker. One at a time.
    pub fn share_pick(&mut self, chooser: Option<u32>) {
        let Some(chooser) = chooser else { return };
        let shell = self.shell.pid().filter(|_| !self.lock.locked);
        let (Some(shell), None) = (shell, &self.share.asking) else {
            self.answer_chooser(chooser, None);
            return;
        };
        self.share.serial += 1;
        let serial = self.share.serial;
        let mut offer = self.share_offer();
        let line = offer.line(serial);
        if self.tell_shell(&line) {
            self.share.asking = Some(Asking { serial, offer, chooser, shell, since: Instant::now() });
        } else {
            self.answer_chooser(chooser, None);
        }
    }

    /// The screens, and the windows from the front to the back. One kept out of captures is not offered.
    fn share_offer(&self) -> Offer {
        let screens = self
            .space
            .outputs()
            .map(|o| {
                let made = o.physical_properties();
                let size = crate::render::screen_pixels(o).map(|s| format!("{} x {}", s.w, s.h)).unwrap_or_default();
                let label = [made.make, made.model, size].into_iter().filter(|w| !w.is_empty() && w != "Unknown").collect::<Vec<_>>().join(" ");
                (o.name(), label)
            })
            .collect();
        let windows = self
            .space
            .elements()
            .rev()
            .chain(self.minimized.iter().rev())
            .chain(self.parked.iter().rev())
            .filter(|w| !crate::windows::hidden_from_capture(w))
            .filter_map(|w| {
                let ident = self.foreign.identifier_of(w.toplevel()?.wl_surface())?;
                let (app, title) = self.app_and_title(w)?;
                Some((ident, app, title))
            })
            .collect();
        Offer { screens, windows }
    }

    /// The shell's answer. Only the shell that shows the picker may give it, and only what was offered.
    pub fn share_answer(&mut self, sender: Option<u32>, serial: u64, chosen: Option<Target>) {
        let right = |a: &Asking| a.serial == serial && sender == Some(a.shell);
        let Some(asking) = self.share.asking.take_if(|a| right(a)) else {
            eprintln!("control: a screen sharing answer nobody waits for");
            return;
        };
        let chosen = chosen.filter(|t| asking.offer.has(t) && !self.lock.locked);
        if let Some(target) = &chosen {
            self.share.choices.push((target.clone(), Instant::now()));
        }
        self.answer_chooser(asking.chooser, chosen.as_ref());
    }

    /// Answers the waiting chooser: an empty answer is a no.
    fn answer_chooser(&self, chooser: u32, chosen: Option<&Target>) {
        let Some(path) = control::runtime_file(&chooser_socket(chooser), &self.socket_name) else { return };
        let answer = chosen.map(Target::choice).unwrap_or_default();
        let sent = UnixDatagram::unbound().and_then(|s| {
            s.set_nonblocking(true)?;
            s.send_to(answer.as_bytes(), path)
        });
        if let Err(e) = sent {
            eprintln!("zohara-session: the screen sharing program was not answered: {e}");
        }
    }

    /// Called every round: ends a picker nobody can answer any more, and brings the shares up to date.
    pub fn sync_shares(&mut self, now: Instant) {
        let (locked, shell) = (self.lock.locked, self.shell.pid());
        let over = |a: &mut Asking| locked || shell != Some(a.shell) || now.duration_since(a.since) >= PICK_LASTS || !alive(a.chooser);
        if let Some(asking) = self.share.asking.take_if(over) {
            self.tell_shell(format!("share\0close\0{}", asking.serial).as_bytes());
            self.answer_chooser(asking.chooser, None);
        }
        if self.share.live.is_empty() {
            return;
        }
        let mut live = std::mem::take(&mut self.share.live);
        // letting go of a session tells the portal program that the share is over
        live.retain(|l| self.may_go_on(&l.target));
        for l in &mut live {
            let Some(size) = self.share_size(&l.target) else { continue };
            if let Some(size) = settle_size(l.size, size, &mut l.changing, now) {
                l.size = size;
                l.session.update_constraints(constraints(size));
                // its buffer has the old size: the program makes new ones
                if let Some(frame) = l.frame.take() {
                    frame.fail(CaptureFailureReason::BufferConstraints);
                }
            }
        }
        self.share.live = live;
    }

    fn may_go_on(&self, target: &Target) -> bool {
        match target {
            Target::Screen(name) => self.space.outputs().any(|o| o.name() == *name),
            Target::Window(ident) => {
                let window = self.foreign.surface_of(ident).and_then(|s| self.window_of(&s));
                window.is_some_and(|w| !crate::windows::hidden_from_capture(&w))
            }
        }
    }

    /// The size a picture of this has now. None while it has none (a screen between two modes).
    fn share_size(&self, target: &Target) -> Option<Size<i32, BufferCoords>> {
        match target {
            Target::Screen(name) => {
                let mode = self.space.outputs().find(|o| o.name() == *name)?.current_mode()?;
                Some((mode.size.w, mode.size.h).into())
            }
            Target::Window(ident) => {
                let (_, _, size) = self.window_to_picture(&self.foreign.surface_of(ident)?)?;
                Some((size.w, size.h).into())
            }
        }
    }

    /// Takes in a new session of the portal program. Gives back the session when it is not one of its own, or when nobody
    /// chose what it is of: its pictures then fail (`share_frame`), which ends that share and no other.
    pub fn begin_share(&mut self, session: Session) -> Option<Session> {
        if !is_sharer(session.client()) {
            return Some(session);
        }
        let target = target_of(&session.source());
        let chosen = target.as_ref().is_some_and(|t| take_choice(&mut self.share.choices, t, Instant::now()));
        let (true, Some(target), Some(now)) = (chosen, target, session.current_constraints()) else {
            eprintln!("zohara-session: a screen was asked for that nobody chose to share");
            return Some(session);
        };
        self.share.live.push(Live {
            session,
            target,
            size: now.size,
            changing: None,
            frame: None,
            #[cfg(feature = "drm")]
            canvas: None,
        });
        None
    }

    /// Keeps the picture a share asked for until it is drawn. Gives it back when it is not for a share.
    pub fn share_frame(&mut self, session: &SessionRef, frame: Frame) -> Option<Frame> {
        if let Some(live) = self.share.live.iter_mut().find(|l| l.session == *session) {
            live.frame = Some(frame);
            return None;
        }
        if is_sharer(session.client()) {
            frame.fail(CaptureFailureReason::Unknown);
            return None;
        }
        Some(frame)
    }

    pub fn end_share(&mut self, session: &SessionRef) {
        self.share.live.retain(|l| l.session != *session);
    }

    pub fn forget_share_frame(&mut self, frame: &FrameRef) {
        for live in &mut self.share.live {
            live.frame.take_if(|f| *f == *frame);
        }
    }
}

/// `zohara-session --choose-share`, started by the portal program: asks the running compositor, waits for the person, and
/// prints what they chose. Nothing printed is a no.
pub fn choose() {
    let display = std::env::var_os("ZOHARA_DISPLAY").or_else(|| std::env::var_os("WAYLAND_DISPLAY")).unwrap_or_default();
    match ask(&display) {
        Ok(choice) if !choice.is_empty() => println!("{choice}"),
        Ok(_) => {}
        Err(e) => eprintln!("zohara-session: nothing chosen to share: {e}"),
    }
}

fn ask(display: &OsStr) -> std::io::Result<String> {
    let none = || std::io::Error::other("no XDG_RUNTIME_DIR");
    let mine = control::runtime_file(&chooser_socket(std::process::id()), display).ok_or_else(none)?;
    let compositor = control::runtime_file("zohara-control", display).ok_or_else(none)?;
    let _ = std::fs::remove_file(&mine);
    let socket = UnixDatagram::bind(&mine)?;
    // a little longer than the compositor waits, so that its no comes first
    let answer = socket
        .set_read_timeout(Some(PICK_LASTS + Duration::from_secs(5)))
        .and_then(|()| socket.send_to(b"share-pick", compositor))
        .and_then(|_| {
            let mut buffer = [0u8; 256];
            let n = socket.recv(&mut buffer)?;
            Ok(String::from_utf8_lossy(&buffer[..n]).into_owned())
        });
    let _ = std::fs::remove_file(&mine);
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(name: &str) -> Target {
        Target::Screen(name.into())
    }

    #[test]
    fn the_shells_answer_is_read() {
        assert_eq!(parse_answer("3 screen eDP-1\n"), Some((3, Some(screen("eDP-1")))));
        assert_eq!(parse_answer("4 window ab12"), Some((4, Some(Target::Window("ab12".into())))));
        assert_eq!(parse_answer("5 none"), Some((5, None)));
        for bad in ["", "6", "x screen eDP-1", "7 screen", "7 screen ", "7 region 1", "7 screen a b", "none"] {
            assert_eq!(parse_answer(bad), None, "{bad:?}");
        }
        assert_eq!(parse_answer(&format!("8 window {}", "x".repeat(65))), None);
    }

    #[test]
    fn a_choice_is_printed_as_the_portal_program_reads_it() {
        assert_eq!(screen("HDMI-A-1").choice(), "Monitor: HDMI-A-1");
        assert_eq!(Target::Window("ab12".into()).choice(), "Window: ab12");
    }

    #[test]
    fn a_choice_is_good_once_and_not_for_long() {
        let t0 = Instant::now();
        let mut choices = vec![(screen("eDP-1"), t0)];
        assert!(!take_choice(&mut choices, &screen("HDMI-A-1"), t0), "another screen than the one chosen");
        assert!(!take_choice(&mut choices, &Target::Window("eDP-1".into()), t0));
        assert!(take_choice(&mut choices, &screen("eDP-1"), t0));
        assert!(!take_choice(&mut choices, &screen("eDP-1"), t0), "used up");
        choices.push((screen("eDP-1"), t0));
        assert!(!take_choice(&mut choices, &screen("eDP-1"), t0 + CHOICE_LASTS), "too late");
    }

    #[test]
    fn the_offer_is_one_line_that_fits_and_holds_no_more_than_was_sent() {
        let mut offer = Offer {
            screens: vec![("eDP-1".into(), "Laptop 1920 x 1080".into())],
            windows: vec![("ab".into(), "foot".into(), "a\0b\nc".into())],
        };
        assert_eq!(offer.line(7), b"share\0ask\x007\0screen\0eDP-1\0Laptop 1920 x 1080\0window\0ab\0foot\0a b c");
        assert!(offer.has(&screen("eDP-1")) && offer.has(&Target::Window("ab".into())));
        assert!(!offer.has(&Target::Window("eDP-1".into())));

        let many = (0..200).map(|n| (format!("w{n}"), "app".to_owned(), "ü".repeat(300))).collect();
        let mut offer = Offer { screens: Vec::new(), windows: many };
        assert!(offer.line(1).len() <= MOST_LINE);
        assert!(offer.has(&Target::Window("w0".into())));
        assert!(!offer.has(&Target::Window("w199".into())), "not sent, so it cannot be chosen");
    }

    #[test]
    fn a_share_takes_a_new_size_once_it_stays() {
        let t0 = Instant::now();
        let mut changing = None;
        assert_eq!(settle_size(1, 1, &mut changing, t0), None);
        assert_eq!(settle_size(1, 2, &mut changing, t0), None);
        assert_eq!(settle_size(1, 3, &mut changing, t0 + SIZE_SETTLES), None, "still moving");
        assert_eq!(settle_size(1, 3, &mut changing, t0 + SIZE_SETTLES * 2), Some(3));
        assert_eq!(changing, None);
        assert_eq!(settle_size(1, 2, &mut changing, t0), None);
        assert_eq!(settle_size(1, 1, &mut changing, t0 + SIZE_SETTLES), None, "back to the size it had");
        assert_eq!(changing, None);
    }

    #[test]
    fn without_sharing_the_shell_waits_for_nothing() {
        let now = Instant::now();
        assert!(Share::new(false, true).settled(now));
        assert!(Share::new(true, false).settled(now), "not installed");
        assert!(!Share::new(true, true).settled(now), "the portal program is started first");
    }
}
