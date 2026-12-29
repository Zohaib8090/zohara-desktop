//! Screen sharing (calls, OBS, recorders that use the portal). Programs ask the portal service for it over D-Bus; the portal service hands the ask to
//! `xdg-desktop-portal-wlr`, which copies the pictures into PipeWire. The compositor starts that program itself
//! (`--sharing`), on a private connection (`ClientState::sharer`), because no other program may read the screen.
//!
//! The person always chooses what is shown. The portal program runs `zohara-session --choose-share` for each ask; that
//! asks the running compositor over the control socket, which has the shell show the picker. The shell's answer (known by
//! its process) lets the portal program read that one screen or window, once, and only for the request it was asked in:
//! the portal program is on the session bus through `portal_relay.rs`, which says whose request it has in hand. A program
//! that talks to the portal program itself, and names a screen nobody chose for it, is given nothing.
//!
//! The portal program also hands programs a token to "remember" a choice, and a program that brings one back is not sent
//! through the chooser. The person is asked all the same: the share is veiled (plain black) while the picker offers the one
//! screen or window it was made for (`Waiting::Again`).
//!
//! The portal program (0.8.4) crashes when it is told a share is over while a program receives it, and every other share
//! would go with it. So a share is never ended from here that way: one whose window or screen is gone is sent one black
//! picture and then nothing (`Live::over`), until the program ends it. Stop does the same to every share at once, so that
//! those who watch are left with black and not with the last picture, and a moment later ends the portal program itself,
//! which takes every stream with it; a fresh one is started (`share_stop`, `share_end_portal`). The portal program has no
//! way of telling a program that its share was ended.
//!
//! A share is not a screenshot: a picture is sent when something in it changed (and twice a second when nothing does, as a
//! picture lost while the stream was being set up would otherwise never be made good), and a dark screen makes it wait and
//! does not end it.
//!
//! A share keeps the size it started with. A window or a screen that grows is shown smaller, to fit; one that shrinks
//! stands in the middle with black round it (`fit`, `share_draw.rs`). A new size in the middle of a stream is not safe
//! with the portal program: it asks for the next picture before it reads the new size, hands the refused buffer on as a
//! broken one while it changes over, and the program that receives gets no picture ever after. Behind the lock one black picture is sent and then nothing.
//! The drawing is in `share_draw.rs`.
//!
//! A part of the screen: the portal has no such source, so the portal program is told the whole screen, and the
//! compositor gives its pictures the size of the part and draws only that (`Target::Area`). The person draws the part with
//! the screenshot chooser (`region.rs`).
//!
//! What is shared now (a line each: `screen`, `area` or `window`) is told to the shell on its private line
//! (`shell_proc.rs`), from which it shows its sign, keeps notifications quiet and offers Stop (`share-stop`,
//! `share_stop`). It is also written to `zohara-sharing-DISPLAY`, for tests and tools; the shell the compositor started
//! does not read that file, which any program of the person could write over.

use std::{
    collections::VecDeque,
    ffi::OsStr,
    io::Read,
    os::unix::net::UnixDatagram,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

#[cfg(feature = "drm")]
use smithay::backend::renderer::element::Id;
use smithay::{
    output::WeakOutput,
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        wayland_protocols::ext::image_copy_capture::v1::server::{
            ext_image_copy_capture_frame_v1::{ExtImageCopyCaptureFrameV1, FailureReason},
            ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1,
        },
        wayland_server::protocol::wl_shm,
    },
    utils::{Buffer as BufferCoords, Logical, Physical, Point, Rectangle, Size},
    wayland::{image_capture_source::ImageCaptureSource, image_copy_capture::BufferConstraints},
};

use crate::{
    capture::Ident,
    control,
    portal_relay::{Ask, Relay, Step},
    shell_proc::may_start,
    sharer_capture::{Frame, Session},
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
/// This program, when the running one cannot be named (it was replaced meanwhile).
const CHOOSER: &str = "/usr/bin/zohara-session";

/// The shell waits for `SETTLE` at most this long.
const SETTLE_MOST: Duration = Duration::from_secs(6);

/// A choice is good for this long: the program that asked starts its share at once.
const CHOICE_LASTS: Duration = Duration::from_secs(10);

/// How long the picker may stay unanswered. The portal program does nothing else meanwhile, and does not read what the
/// compositor tells it: too long, and its connection would fill up.
const PICK_LASTS: Duration = Duration::from_secs(120);

/// How long after Stop the portal program is ended: the black picture has reached those who receive by then.
const BLACK_TAKES: Duration = Duration::from_millis(500);

/// Longest line sent to the shell (its buffer is 8192 bytes), and longest texts in it, in characters.
const MOST_LINE: usize = 7000;
const MOST_APP: usize = 64;
const MOST_TITLE: usize = 100;

/// The smallest part of a screen that is shared, in pixels: video programs cannot send less.
const LEAST_PART: i32 = 32;

/// What is shared: a screen by its name, a window by its `ext-foreign-toplevel-list` identifier, or a part of a screen
/// (in points from the screen's own corner), which only the person's drawing makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Screen(String),
    Window(String),
    Area(String, Rectangle<i32, Logical>),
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

    /// As the chooser is told it: the portal program knows no parts, so a part is its screen.
    fn words(&self) -> String {
        match self {
            Self::Screen(name) | Self::Area(name, _) => format!("screen {name}"),
            Self::Window(ident) => format!("window {ident}"),
        }
    }

    /// The word for the shell's sign.
    fn kind(&self) -> &'static str {
        match self {
            Self::Screen(_) => "screen",
            Self::Window(_) => "window",
            Self::Area(..) => "area",
        }
    }
}

/// What the program that asked may be given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Types {
    pub screens: bool,
    pub windows: bool,
}

impl Types {
    /// The words after `share-pick`: `screen`, `window` or both.
    pub fn parse(words: &str) -> Option<Self> {
        let mut types = Self::default();
        for word in words.split_whitespace() {
            match word {
                "screen" => types.screens = true,
                "window" => types.windows = true,
                _ => return None,
            }
        }
        (types.screens || types.windows).then_some(types)
    }

    fn words(self) -> String {
        let mut words = Vec::new();
        if self.screens {
            words.push("screen");
        }
        if self.windows {
            words.push("window");
        }
        words.join(" ")
    }
}

/// The shell's answer to a picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    No,
    /// A part of a screen, which the person now draws.
    Area,
    Chosen(Target),
}

/// The shell's answer to a picker: the number of the picker, and what was chosen.
/// `12 screen eDP-1`, `12 window IDENTIFIER`, `12 area` or `12 none`.
pub fn parse_answer(rest: &str) -> Option<(u64, Reply)> {
    let (serial, choice) = rest.trim().split_once(' ')?;
    let serial = serial.parse().ok()?;
    match choice.trim() {
        "none" => Some((serial, Reply::No)),
        "area" => Some((serial, Reply::Area)),
        _ => Target::parse(choice).map(|t| (serial, Reply::Chosen(t))),
    }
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
            // a part is made here, from the person's drawing, never taken from an answer
            Target::Area(..) => false,
        }
    }
}

/// Who waits for the person's answer.
enum Waiting {
    /// The chooser the portal program runs, and the request it runs it for.
    Chooser(u32, Ask),
    /// A share the portal program made without asking, because the program brought back a remembered choice. It stands
    /// among the running ones, veiled, until the person says yes.
    Again { session: ExtImageCopyCaptureSessionV1, source: Target },
}

/// A picker that is on the screen.
struct Asking {
    serial: u64,
    offer: Offer,
    waiting: Waiting,
    /// The shell that shows the picker.
    shell: u32,
    since: Instant,
    /// The person chose "a part of the screen" and is drawing it.
    drawing: bool,
}

/// A share that is running.
pub struct Live {
    pub session: Session,
    pub target: Target,
    /// The size its pictures have, and the size its window has taken since.
    pub size: Size<i32, BufferCoords>,
    /// Whether the last picture had to be fitted into that size.
    pub fitted: bool,
    /// The picture asked for. It waits here until something changed.
    pub frame: Option<Frame>,
    /// Nobody has said yes to it: it is sent plain black and nothing else.
    pub veiled: bool,
    /// What it showed is gone (the window closed, the screen was taken away): nothing more is sent.
    pub over: bool,
    /// Whether the last picture was made behind the lock or the veil.
    pub dark: bool,
    /// When a picture was last sent.
    pub sent: Option<Instant>,
    /// The frame drawn round a shared part, for the person: the ids of its four sides.
    #[cfg(feature = "drm")]
    pub outline: [Id; 4],
    /// And of the black beside a fitted picture: an id that stays is drawn once, not at every picture.
    #[cfg(feature = "drm")]
    pub beside: [Id; 4],
    #[cfg(feature = "drm")]
    pub canvas: Option<crate::share_draw::Canvas>,
}

/// The portal program, while it runs.
#[derive(Default)]
struct Portal {
    child: Option<Child>,
    starts: VecDeque<Instant>,
    looked: Option<Instant>,
    /// It has stopped so often lately that it is left for a while (and that has been said).
    resting: bool,
}

#[derive(Default)]
pub struct Share {
    /// Set by `--sharing`.
    wanted: bool,
    portal: Portal,
    settling: Option<(Child, Instant)>,
    asking: Option<Asking>,
    serial: u64,
    /// What was chosen and not shared yet, and for whose request.
    choices: Vec<(Ask, Target, Instant)>,
    /// The portal program's way to the session bus.
    relay: Option<Relay>,
    pub live: Vec<Live>,
    /// What `zohara-sharing` and the shell's line say.
    written: Option<String>,
}

impl Share {
    /// `portal_there`: the portal program and its settings are installed.
    pub fn new(wanted: bool, portal_there: bool) -> Self {
        if wanted && !portal_there {
            eprintln!("zohara-session: no screen sharing: {PORTAL} or {PORTAL_SETTINGS} is not installed");
        }
        Self { wanted: wanted && portal_there, ..Default::default() }
    }

    /// Whether the picker is on the screen.
    pub fn picking(&self) -> bool {
        self.asking.as_ref().is_some_and(|a| !a.drawing)
    }

    /// What is shared now, as the shell is told.
    pub fn sharing_now(&self) -> &str {
        self.written.as_deref().unwrap_or_default()
    }

    /// Whether the portals are as they should be when the shell starts.
    pub fn settled(&mut self, now: Instant) -> bool {
        if !self.wanted || self.portal.resting {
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

/// Takes the choice for this source, if the person made it a moment ago for this very request. Good for one share. A
/// screen's source also takes a chosen part of that screen.
fn take_choice(choices: &mut Vec<(Ask, Target, Instant)>, ask: &Ask, source: &Target, now: Instant) -> Option<Target> {
    choices.retain(|(.., at)| now.duration_since(*at) < CHOICE_LASTS);
    let at = choices.iter().position(|(a, t, _)| a == ask && fits(t, source))?;
    Some(choices.remove(at).1)
}

/// Where the session bus is, as this session's programs find it.
fn session_bus() -> String {
    std::env::var("DBUS_SESSION_BUS_ADDRESS").ok().filter(|a| !a.is_empty()).unwrap_or_else(|| {
        format!("unix:path={}/bus", std::env::var("XDG_RUNTIME_DIR").unwrap_or_default())
    })
}

/// Whether what was chosen is what a source was made for, or a part of it.
fn fits(chosen: &Target, source: &Target) -> bool {
    match (chosen, source) {
        (Target::Area(screen, _), Target::Screen(name)) => screen == name,
        _ => chosen == source,
    }
}

/// A part of a screen (`area`, in points) as pixels of a screen `screen` pixels large at `scale`: inside the screen, with
/// even sides, at least `LEAST_PART`. None when nothing of it is on the screen.
pub fn part_pixels(area: Rectangle<i32, Logical>, scale: f64, screen: Size<i32, Physical>) -> Option<Rectangle<i32, Physical>> {
    let whole = Rectangle::from_size(screen);
    let part: Rectangle<i32, Physical> = area.to_f64().to_physical(scale).to_i32_round();
    let part = part.intersection(whole)?;
    if part.size.w <= 0 || part.size.h <= 0 {
        return None;
    }
    let side = |length: i32, room: i32| (length.max(LEAST_PART).min(room)) & !1;
    let size = Size::<i32, Physical>::from((side(part.size.w, screen.w), side(part.size.h, screen.h)));
    let at = Point::<i32, Physical>::from((part.loc.x.min(screen.w - size.w), part.loc.y.min(screen.h - size.h)));
    (size.w > 0 && size.h > 0).then(|| Rectangle::new(at, size))
}

/// The screen most of `area` (global, in points) lies on, and that part of it from the screen's own corner.
pub fn on_one_screen(area: Rectangle<i32, Logical>, screens: &[(String, Rectangle<i32, Logical>)]) -> Option<(String, Rectangle<i32, Logical>)> {
    let shared = |screen: &Rectangle<i32, Logical>| area.intersection(*screen).map_or(0, |o| i64::from(o.size.w.max(0)) * i64::from(o.size.h.max(0)));
    let (name, screen) = screens.iter().filter(|(_, s)| shared(s) > 0).max_by_key(|(_, s)| shared(s))?;
    let part = area.intersection(*screen)?;
    Some((name.clone(), Rectangle::new(part.loc - screen.loc, part.size)))
}

/// Whether process `pid` is `ancestor` or a program it started (through a shell or two). Only the chooser the portal
/// program runs may bring up the picker.
fn descends(pid: u32, ancestor: u32, parent: impl Fn(u32) -> Option<u32>) -> bool {
    let mut at = pid;
    for _ in 0..4 {
        if at == ancestor {
            return true;
        }
        match parent(at) {
            Some(up) if up > 1 => at = up,
            _ => return false,
        }
    }
    false
}

/// The parent of a process, from the fourth field of its `stat` line. The name before it may hold spaces and brackets.
fn parent_in(stat: &str) -> Option<u32> {
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

fn parent_of(pid: u32) -> Option<u32> {
    parent_in(&std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
}

/// Where a picture `content` large goes in one `size` large, and how much smaller it is drawn: whole, in the middle,
/// never larger than it is.
pub fn fit(content: Size<i32, Physical>, size: Size<i32, Physical>) -> (Point<i32, Physical>, f64) {
    let factor = (f64::from(size.w) / f64::from(content.w.max(1))).min(f64::from(size.h) / f64::from(content.h.max(1))).min(1.0);
    let taken = content.to_f64().upscale(factor).to_i32_round::<i32>();
    (Point::from(((size.w - taken.w) / 2, (size.h - taken.h) / 2)), factor)
}

pub fn constraints(size: Size<i32, BufferCoords>) -> BufferConstraints {
    BufferConstraints { size, shm: vec![wl_shm::Format::Xrgb8888, wl_shm::Format::Argb8888], dma: None }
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
    /// holds; one that stopped (PipeWire started again, say) is started again, a few times a minute at most. Never given up
    /// for good: it crashes of its own now and then when a program ends its share.
    pub fn tend_share_portal(&mut self, now: Instant) {
        let portal = &mut self.share.portal;
        if !self.share.wanted || portal.looked.is_some_and(|at| now.duration_since(at) < Duration::from_secs(1)) {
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
            if !std::mem::replace(&mut portal.resting, true) {
                eprintln!("zohara-session: the screen sharing program keeps stopping; waiting before it is started again");
            }
            return;
        }
        portal.resting = false;
        if self.share.relay.is_none() {
            match Relay::start(&session_bus()) {
                Ok(relay) => self.share.relay = Some(relay),
                Err(e) => {
                    eprintln!("zohara-session: no screen sharing: {e}");
                    self.share.wanted = false;
                    return;
                }
            }
        }
        let Some(address) = self.share.relay.as_ref().map(|r| r.address().to_owned()) else { return };
        // no number is expected until the new one's is known
        if let Some(relay) = &self.share.relay {
            relay.expect(0);
        }
        // this very program answers the portal program's question, whatever the PATH says
        let chooser = std::env::current_exe().ok().filter(|p| p.is_file()).unwrap_or_else(|| CHOOSER.into());
        let mut command = Command::new(PORTAL);
        command.args(["--replace", "--config", PORTAL_SETTINGS]).env("ZOHARA_DISPLAY", &self.socket_name);
        // the programs it runs itself (the chooser, a screenshot tool) come from the system's folder alone
        command.env("DBUS_SESSION_BUS_ADDRESS", address).env("PATH", "/usr/bin").env("ZOHARA_CHOOSER", chooser);
        let data = ClientState { sharer: true, ..Default::default() };
        self.share.portal.child = self.start_on_own_connection(command, data, false, "start the screen sharing program");
        if let (Some(relay), Some(child)) = (&self.share.relay, &self.share.portal.child) {
            relay.expect(child.id());
        }
        if first {
            let settle = Command::new("/usr/bin/sh").arg("-c").arg(SETTLE).stdin(Stdio::null()).stdout(Stdio::null()).spawn();
            match settle {
                Ok(child) => self.share.settling = Some((child, now)),
                Err(e) => eprintln!("zohara-session: the portal service was not told of screen sharing: {e}"),
            }
        }
    }

    /// The portal program's chooser asks what to share (`choose`): the shell shows its picker. One at a time, and for
    /// nothing else than that chooser.
    pub fn share_pick(&mut self, chooser: Option<u32>, types: Types) {
        let Some(chooser) = chooser else { return };
        let portal = self.share.portal.child.as_ref().map(|c| c.id());
        if !portal.is_some_and(|portal| descends(chooser, portal, parent_of)) {
            eprintln!("zohara-session: a program that is not the screen sharing program asked for the picker");
            self.answer_chooser(chooser, None);
            return;
        }
        let Some(ask) = self.in_hand(Step::Select) else {
            eprintln!("zohara-session: the picker was asked for with no request for it");
            self.answer_chooser(chooser, None);
            return;
        };
        let offer = self.share_offer(types);
        if let Some(Waiting::Chooser(chooser, _)) = self.ask_person(offer, Waiting::Chooser(chooser, ask)) {
            self.answer_chooser(chooser, None);
        }
    }

    /// The request the portal program has in hand, when it is at this step of it.
    fn in_hand(&self, step: Step) -> Option<Ask> {
        self.share.relay.as_ref()?.current().filter(|(at, _)| *at == step).map(|(_, ask)| ask)
    }

    /// Has the shell show the picker. Gives back who waits when it cannot be shown now.
    fn ask_person(&mut self, mut offer: Offer, waiting: Waiting) -> Option<Waiting> {
        let shell = self.shell.pid().filter(|_| !self.lock.locked);
        let (Some(shell), None) = (shell, &self.share.asking) else { return Some(waiting) };
        self.share.serial += 1;
        let serial = self.share.serial;
        let line = offer.line(serial);
        if !self.tell_shell(&line) {
            return Some(waiting);
        }
        self.share.asking = Some(Asking { serial, offer, waiting, shell, since: Instant::now(), drawing: false });
        None
    }

    /// The person's answer goes to whoever waits for it: `chosen` is what may be shared, nothing is a no.
    fn share_settle(&mut self, waiting: Waiting, chosen: Option<Target>) {
        match waiting {
            Waiting::Chooser(chooser, ask) => {
                // asked again in the same request: the answer before is not good any more
                self.share.choices.retain(|(a, ..)| *a != ask);
                if let Some(target) = &chosen {
                    self.share.choices.push((ask, target.clone(), Instant::now()));
                }
                self.answer_chooser(chooser, chosen.as_ref());
            }
            Waiting::Again { session, source } => self.unveil(&session, chosen.filter(|t| fits(t, &source))),
        }
    }

    /// The person answered for a veiled share: it shows what was chosen, or it is over.
    fn unveil(&mut self, session: &ExtImageCopyCaptureSessionV1, chosen: Option<Target>) {
        let size = chosen.as_ref().and_then(|t| self.share_size(t));
        let Some(live) = self.share.live.iter_mut().find(|l| l.session.object == *session) else { return };
        match (chosen, size) {
            // the whole screen or window it was made for has the size it has; a part of the screen is fitted into it
            (Some(target), Some(_)) => {
                live.target = target;
                live.veiled = false;
            }
            // it stays black and gets nothing: telling the portal program it is over would crash it (see above)
            _ => live.over = true,
        }
        self.sync_sharing_file();
    }

    /// The screens, and the windows from the front to the back, as far as the program may be given them. A window kept out
    /// of captures is not offered.
    fn share_offer(&self, types: Types) -> Offer {
        let screens = self
            .space
            .outputs()
            .filter(|_| types.screens)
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
            .filter(|w| types.windows && !crate::windows::hidden_from_capture(w))
            .filter_map(|w| {
                let ident = self.foreign.identifier_of(w.toplevel()?.wl_surface())?;
                let (app, title) = self.app_and_title(w)?;
                Some((ident, app, title))
            })
            .collect();
        Offer { screens, windows }
    }

    /// The shell's answer. Only the shell that shows the picker may give it, and only what was offered.
    pub fn share_answer(&mut self, sender: Option<u32>, serial: u64, reply: Reply) {
        let right = |a: &Asking| a.serial == serial && !a.drawing && sender == Some(a.shell);
        let Some(mut asking) = self.share.asking.take_if(|a| right(a)) else {
            eprintln!("control: a screen sharing answer nobody waits for");
            return;
        };
        match reply {
            Reply::Area if !asking.offer.screens.is_empty() && !self.lock.locked => {
                asking.drawing = true;
                self.share.asking = Some(asking);
                if !self.start_share_pick() {
                    self.share_area(None);
                }
            }
            Reply::Chosen(target) if asking.offer.has(&target) && !self.lock.locked => self.share_settle(asking.waiting, Some(target)),
            _ => self.share_settle(asking.waiting, None),
        }
    }

    /// The person drew the part to share (`area`, global, in points), or gave up.
    pub fn share_area(&mut self, area: Option<Rectangle<i32, Logical>>) {
        let Some(asking) = self.share.asking.take_if(|a| a.drawing) else { return };
        let screens: Vec<(String, Rectangle<i32, Logical>)> =
            self.space.outputs().filter_map(|o| Some((o.name(), self.space.output_geometry(o)?))).collect();
        let chosen = area
            .filter(|_| !self.lock.locked)
            .and_then(|a| on_one_screen(a, &screens))
            .filter(|(name, _)| asking.offer.screens.iter().any(|(n, _)| n == name))
            .map(|(name, part)| Target::Area(name, part));
        self.share_settle(asking.waiting, chosen);
    }

    /// The person pressed Stop: every share ends now, and nothing chosen before is good any more. From our own shell
    /// alone.
    pub fn share_stop(&mut self, sender: Option<u32>) {
        if sender.is_none() || sender != self.shell.pid() {
            eprintln!("control: only the shell may stop a screen share");
            return;
        }
        self.share_end_all();
    }

    /// Ends every share, and the question about one.
    pub fn share_end_all(&mut self) {
        self.share.choices.clear();
        if let Some(asking) = self.share.asking.take() {
            self.withdraw_picker(&asking);
            if let Waiting::Chooser(chooser, _) = asking.waiting {
                self.answer_chooser(chooser, None);
            }
        }
        if self.share.live.is_empty() {
            return;
        }
        // nothing but black from here on
        for live in &mut self.share.live {
            live.over = true;
        }
        self.sync_sharing_file();
        #[cfg(feature = "drm")]
        self.handle.insert_idle(crate::drm::share_now);
        let later = self.handle.insert_source(Timer::from_duration(BLACK_TAKES), |_, _, state| {
            state.share_end_portal();
            TimeoutAction::Drop
        });
        if later.is_err() {
            self.share_end_portal();
        }
    }

    /// Ends the portal program, and with it every stopped stream. Left alone when something new was asked for or begun
    /// since the Stop: that needs the program, and the stopped streams get nothing either way.
    fn share_end_portal(&mut self) {
        if self.share.asking.is_some() || self.share.live.iter().any(|l| !l.over) || self.share.live.is_empty() {
            return;
        }
        // the program that holds the streams goes first, so that it is told nothing (it would crash, see above)
        if let Some(mut child) = self.share.portal.child.take() {
            if let Err(e) = child.kill().and_then(|()| child.wait().map(drop)) {
                eprintln!("zohara-session: the screen sharing program could not be ended: {e}");
            }
            // ending it on purpose does not count against how often it may stop
            self.share.portal.starts.pop_back();
            self.share.portal.looked = None;
        }
        self.share.live.clear();
    }

    /// Answers the waiting chooser: an empty answer is a no.
    fn answer_chooser(&self, chooser: u32, chosen: Option<&Target>) {
        let Some(path) = control::runtime_file(&chooser_socket(chooser), &self.socket_name) else { return };
        let answer = chosen.map(Target::words).unwrap_or_default();
        let sent = UnixDatagram::unbound().and_then(|s| {
            s.set_nonblocking(true)?;
            s.send_to(answer.as_bytes(), path)
        });
        if let Err(e) = sent {
            eprintln!("zohara-session: the screen sharing program was not answered: {e}");
        }
    }

    /// What is shared now, for the shell's sign. A veiled share shows nothing yet.
    fn sync_sharing_file(&mut self) {
        let text: String = self.share.live.iter().filter(|l| !l.veiled && !l.over).map(|l| format!("{}\n", l.target.kind())).collect();
        if self.share.written.as_deref() != Some(text.as_str()) {
            self.write_file("zohara-sharing", &text);
            self.share.written = Some(text);
        }
    }

    /// Called every round: ends a picker nobody can answer any more, and brings the shares up to date.
    pub fn sync_shares(&mut self, now: Instant) {
        let (locked, shell) = (self.lock.locked, self.shell.pid());
        // a part being drawn ends with the chooser, however it ended
        let drawing_over = self.pick.as_ref().is_none_or(|p| !p.share);
        let live = &self.share.live;
        let over = |a: &mut Asking| {
            let gone = match &a.waiting {
                Waiting::Chooser(pid, _) => !alive(*pid),
                Waiting::Again { session, .. } => !live.iter().any(|l| l.session.object == *session),
            };
            locked || shell != Some(a.shell) || now.duration_since(a.since) >= PICK_LASTS || gone || (a.drawing && drawing_over)
        };
        if let Some(asking) = self.share.asking.take_if(over) {
            self.withdraw_picker(&asking);
            self.share_settle(asking.waiting, None);
        }
        // a choice made before the lock is not used after it
        if locked {
            self.share.choices.clear();
        }
        self.sync_sharing_file();
        if self.share.live.is_empty() {
            return;
        }
        let mut live = std::mem::take(&mut self.share.live);
        for l in &mut live {
            // gone: the next picture is black (`share_draw.rs`), and it is the last
            l.over |= !self.may_go_on(&l.target);
        }
        self.share.live = live;
        self.sync_sharing_file();
    }

    fn may_go_on(&self, target: &Target) -> bool {
        match target {
            Target::Screen(name) => self.space.outputs().any(|o| o.name() == *name),
            Target::Window(ident) => {
                let window = self.foreign.surface_of(ident).and_then(|s| self.window_of(&s));
                window.is_some_and(|w| !crate::windows::hidden_from_capture(&w))
            }
            // the screen may have become smaller than where the part was
            Target::Area(name, _) => self.space.outputs().any(|o| o.name() == *name) && self.share_part(target).is_some(),
        }
    }

    /// A shared part as pixels of its screen, as that screen is now.
    pub fn share_part(&self, target: &Target) -> Option<Rectangle<i32, Physical>> {
        let Target::Area(name, area) = target else { return None };
        let output = self.space.outputs().find(|o| o.name() == *name)?;
        part_pixels(*area, output.current_scale().fractional_scale(), crate::render::screen_pixels(output)?)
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
            Target::Area(..) => self.share_part(target).map(|p| (p.size.w, p.size.h).into()),
        }
    }

    /// Takes away the picker, or the drawing of a part, that nobody waits for any more.
    fn withdraw_picker(&mut self, asking: &Asking) {
        if asking.drawing {
            self.end_pick();
        } else {
            self.tell_shell(format!("share\0close\0{}", asking.serial).as_bytes());
        }
    }

    /// Takes in a new session of the portal program (`sharer_capture.rs`), whose source is `source_size` large. One nobody
    /// chose anything for (a remembered choice) is veiled while the person is asked. When the person cannot be asked now
    /// the session is let go of, which ends that share and no other.
    pub fn begin_share(&mut self, session: Session, source_size: Size<i32, BufferCoords>) {
        let Some(source) = target_of(&session.source) else { return };
        let ask = self.in_hand(Step::Start);
        match ask.and_then(|ask| take_choice(&mut self.share.choices, &ask, &source, Instant::now())) {
            Some(target) => self.add_share(session, source_size, target, false),
            None => self.ask_again(session, source_size, source),
        }
    }

    /// The picker for a share that was made without one: it offers what the session is of, and nothing else.
    fn ask_again(&mut self, session: Session, source_size: Size<i32, BufferCoords>, source: Target) {
        let types = Types { screens: matches!(source, Target::Screen(_)), windows: matches!(source, Target::Window(_)) };
        let mut offer = self.share_offer(types);
        offer.screens.retain(|(name, _)| source == Target::Screen(name.clone()));
        offer.windows.retain(|(ident, ..)| source == Target::Window(ident.clone()));
        let waiting = Waiting::Again { session: session.object.clone(), source: source.clone() };
        let refused = offer == Offer::default() || self.ask_person(offer, waiting).is_some();
        if refused {
            eprintln!("zohara-session: a screen was asked for that nobody chose to share");
        }
        let object = session.object.clone();
        self.add_share(session, source_size, source, true);
        // refused: black, and nothing after it (the session is not closed, see the top of the file)
        if let Some(live) = self.share.live.iter_mut().find(|l| refused && l.session.object == object) {
            live.over = true;
        }
    }

    /// Starts a share of `target`. A session with nothing of it to send is let go of.
    fn add_share(&mut self, session: Session, source_size: Size<i32, BufferCoords>, target: Target, veiled: bool) {
        // a part has its own size, not the screen's the source was made for
        let size = match &target {
            Target::Area(..) => match self.share_size(&target) {
                Some(size) => size,
                None => return,
            },
            _ => source_size,
        };
        if size != source_size {
            session.update_constraints(&constraints(size));
        }
        self.share.live.push(Live {
            session,
            target,
            size,
            fitted: false,
            frame: None,
            veiled,
            over: false,
            dark: veiled || self.lock.locked,
            sent: None,
            #[cfg(feature = "drm")]
            outline: std::array::from_fn(|_| Id::new()),
            #[cfg(feature = "drm")]
            beside: std::array::from_fn(|_| Id::new()),
            #[cfg(feature = "drm")]
            canvas: None,
        });
        self.sync_sharing_file();
        // drawn ahead of the first request (`share_draw.rs`)
        #[cfg(feature = "drm")]
        self.handle.insert_idle(crate::drm::share_now);
    }

    /// Keeps the picture a share asked for until it is drawn. One asked for before is forgotten without a word
    /// (`sharer_capture.rs`); one for no share fails.
    pub fn share_frame(&mut self, session: &ExtImageCopyCaptureSessionV1, frame: Frame) {
        let Some(live) = self.share.live.iter_mut().find(|l| l.session.object == *session) else {
            return frame.fail(FailureReason::Unknown);
        };
        live.frame = Some(frame);
        // the portal program gives the first picture of a stream about a thirtieth of a second before it asks again, so
        // that one does not wait for the screen's next drawing
        #[cfg(feature = "drm")]
        if live.sent.is_none() {
            self.handle.insert_idle(crate::drm::share_now);
        }
    }

    pub fn end_share(&mut self, session: &ExtImageCopyCaptureSessionV1) {
        let held = |a: &mut Asking| matches!(&a.waiting, Waiting::Again { session: held, .. } if held == session);
        if let Some(asking) = self.share.asking.take_if(held) {
            self.withdraw_picker(&asking);
        }
        let before = self.share.live.len();
        self.share.live.retain(|l| l.session.object != *session);
        if self.share.live.len() != before {
            self.sync_sharing_file();
        }
    }

    pub fn forget_share_frame(&mut self, frame: &ExtImageCopyCaptureFrameV1) {
        for live in &mut self.share.live {
            live.frame.take_if(|f| f.is(frame));
        }
    }
}

/// The most of the portal program's list of sources that is read.
const MOST_LIST: u64 = 256 * 1024;

/// What the portal program's list offers: a line `Monitor: NAME DESCRIPTION` for each screen and `Window: TITLE (IDENT)`
/// for each window the asking program may be given.
fn types_in(list: &str) -> Types {
    Types {
        screens: list.lines().any(|l| l.starts_with("Monitor: ")),
        windows: list.lines().any(|l| l.starts_with("Window: ")),
    }
}

/// The line of the list that stands for what was chosen (`screen NAME` or `window IDENT`): the portal program wants it
/// back exactly as it wrote it.
fn line_for<'a>(list: &'a str, chosen: &str) -> Option<&'a str> {
    match Target::parse(chosen)? {
        Target::Screen(name) => list.lines().find(|l| l.strip_prefix("Monitor: ").is_some_and(|r| r.split(' ').next() == Some(name.as_str()))),
        Target::Window(ident) => {
            let end = format!(" ({ident})");
            list.lines().find(|l| l.starts_with("Window: ") && l.ends_with(&end))
        }
        Target::Area(..) => None,
    }
}

/// `zohara-session --choose-share`, started by the portal program with its list of sources on standard input: asks the
/// running compositor, waits for the person, and prints the line of what they chose. Nothing printed is a no.
pub fn choose() {
    let display = std::env::var_os("ZOHARA_DISPLAY").or_else(|| std::env::var_os("WAYLAND_DISPLAY")).unwrap_or_default();
    let mut list = Vec::new();
    if let Err(e) = std::io::stdin().take(MOST_LIST).read_to_end(&mut list) {
        eprintln!("zohara-session: nothing chosen to share: {e}");
        return;
    }
    let list = String::from_utf8_lossy(&list);
    let types = types_in(&list);
    if types == Types::default() {
        return;
    }
    match ask(&display, types) {
        Ok(choice) => {
            if let Some(line) = line_for(&list, &choice) {
                println!("{line}");
            }
        }
        Err(e) => eprintln!("zohara-session: nothing chosen to share: {e}"),
    }
}

fn ask(display: &OsStr, types: Types) -> std::io::Result<String> {
    let none = || std::io::Error::other("no XDG_RUNTIME_DIR");
    let mine = control::runtime_file(&chooser_socket(std::process::id()), display).ok_or_else(none)?;
    let compositor = control::runtime_file("zohara-control", display).ok_or_else(none)?;
    let _ = std::fs::remove_file(&mine);
    let socket = UnixDatagram::bind(&mine)?;
    // a little longer than the compositor waits, so that its no comes first
    let answer = socket
        .set_read_timeout(Some(PICK_LASTS + Duration::from_secs(5)))
        .and_then(|()| socket.send_to(format!("share-pick {}", types.words()).as_bytes(), compositor))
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
        assert_eq!(parse_answer("3 screen eDP-1\n"), Some((3, Reply::Chosen(screen("eDP-1")))));
        assert_eq!(parse_answer("4 window ab12"), Some((4, Reply::Chosen(Target::Window("ab12".into())))));
        assert_eq!(parse_answer("5 none"), Some((5, Reply::No)));
        assert_eq!(parse_answer("5 area"), Some((5, Reply::Area)));
        for bad in ["", "6", "x screen eDP-1", "7 screen", "7 screen ", "7 region 1", "7 screen a b", "7 area 0 0 5 5", "none"] {
            assert_eq!(parse_answer(bad), None, "{bad:?}");
        }
        assert_eq!(parse_answer(&format!("8 window {}", "x".repeat(65))), None);
    }

    fn area(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn the_chooser_answers_with_the_portal_programs_own_line() {
        let list = "Monitor: eDP-1 Dell Inc. (eDP-1)\nMonitor: HDMI-A-1 LG\nWindow: notes (ab12) (ff00)\nWindow: x (ab12)\n";
        assert_eq!(types_in(list), Types { screens: true, windows: true });
        assert_eq!(types_in("Window: a (b)\n"), Types { screens: false, windows: true });
        assert_eq!(types_in(""), Types::default());
        assert_eq!(line_for(list, "screen eDP-1"), Some("Monitor: eDP-1 Dell Inc. (eDP-1)"));
        assert_eq!(line_for(list, "screen HDMI-A-1"), Some("Monitor: HDMI-A-1 LG"));
        assert_eq!(line_for(list, "screen HDMI"), None, "a screen's whole name");
        assert_eq!(line_for(list, "window ff00"), Some("Window: notes (ab12) (ff00)"));
        assert_eq!(line_for(list, "window ab12"), Some("Window: x (ab12)"), "not the title that says another's name");
        assert_eq!(line_for(list, ""), None);
    }

    #[test]
    fn the_allowed_kinds_go_with_the_ask() {
        assert_eq!(Types::parse("screen window"), Some(Types { screens: true, windows: true }));
        assert_eq!(Types::parse("window"), Some(Types { screens: false, windows: true }));
        assert_eq!(Types::parse(""), None);
        assert_eq!(Types::parse("screen all"), None);
        assert_eq!(Types { screens: true, windows: false }.words(), "screen");
    }

    #[test]
    fn a_part_is_told_to_the_portal_program_as_its_screen() {
        assert_eq!(Target::Area("eDP-1".into(), area(1, 2, 3, 4)).words(), "screen eDP-1");
        assert_eq!(Target::parse("area eDP-1"), None, "an answer cannot name a part");
    }

    fn ask(session: &str, sender: &str) -> Ask {
        Ask { session: session.into(), sender: sender.into() }
    }

    #[test]
    fn a_choice_is_good_once_and_not_for_long() {
        let t0 = Instant::now();
        let one = ask("/s/one", ":1.5");
        let mut choices = vec![(one.clone(), screen("eDP-1"), t0)];
        assert_eq!(take_choice(&mut choices, &one, &screen("HDMI-A-1"), t0), None, "another screen than the one chosen");
        assert_eq!(take_choice(&mut choices, &one, &Target::Window("eDP-1".into()), t0), None);
        assert_eq!(take_choice(&mut choices, &one, &screen("eDP-1"), t0), Some(screen("eDP-1")));
        assert_eq!(take_choice(&mut choices, &one, &screen("eDP-1"), t0), None, "used up");
        choices.push((one.clone(), screen("eDP-1"), t0));
        assert_eq!(take_choice(&mut choices, &one, &screen("eDP-1"), t0 + CHOICE_LASTS), None, "too late");
    }

    #[test]
    fn a_choice_goes_to_the_request_it_was_made_for_and_to_no_other() {
        let t0 = Instant::now();
        let one = ask("/s/one", ":1.5");
        let mut choices = vec![(one.clone(), screen("eDP-1"), t0)];
        for other in [ask("/s/two", ":1.5"), ask("/s/one", ":1.9"), ask("/s/two", ":1.9")] {
            assert_eq!(take_choice(&mut choices, &other, &screen("eDP-1"), t0), None, "{other:?}");
        }
        assert_eq!(take_choice(&mut choices, &one, &screen("eDP-1"), t0), Some(screen("eDP-1")));
    }

    #[test]
    fn a_screens_source_takes_the_part_chosen_of_it() {
        let t0 = Instant::now();
        let one = ask("/s/one", ":1.5");
        let part = Target::Area("eDP-1".into(), area(10, 10, 100, 80));
        let mut choices = vec![(one.clone(), part.clone(), t0)];
        assert_eq!(take_choice(&mut choices, &one, &screen("HDMI-A-1"), t0), None);
        assert_eq!(take_choice(&mut choices, &one, &screen("eDP-1"), t0), Some(part));
    }

    #[test]
    fn a_part_is_inside_its_screen_with_even_sides() {
        let screen: Size<i32, Physical> = (1920, 1080).into();
        let px = |x, y, w, h| Rectangle::<i32, Physical>::new((x, y).into(), (w, h).into());
        assert_eq!(part_pixels(area(10, 20, 101, 51), 1.0, screen), Some(px(10, 20, 100, 50)));
        assert_eq!(part_pixels(area(10, 20, 100, 60), 1.25, screen), Some(px(13, 25, 124, 74)));
        assert_eq!(part_pixels(area(1900, 1070, 200, 200), 1.0, screen), Some(px(1888, 1048, 32, 32)), "a sliver grows inwards");
        assert_eq!(part_pixels(area(-50, -50, 100, 100), 1.0, screen), Some(px(0, 0, 50, 50)));
        assert_eq!(part_pixels(area(3000, 0, 100, 100), 1.0, screen), None, "the screen became smaller");
    }

    #[test]
    fn a_drawing_over_two_screens_is_cut_to_the_one_it_is_mostly_on() {
        let screens = vec![("A".to_owned(), area(0, 0, 1000, 800)), ("B".to_owned(), area(1000, 0, 1000, 800))];
        assert_eq!(on_one_screen(area(900, 100, 300, 100), &screens), Some(("B".into(), area(0, 100, 200, 100))));
        assert_eq!(on_one_screen(area(100, 100, 300, 100), &screens), Some(("A".into(), area(100, 100, 300, 100))));
        assert_eq!(on_one_screen(area(5000, 0, 10, 10), &screens), None);
    }

    #[test]
    fn only_the_portal_programs_own_chooser_descends_from_it() {
        // 300 is the portal program, 301 the shell it ran, 302 the chooser; 400 is somebody else's
        let parent = |pid| match pid {
            302 => Some(301),
            301 => Some(300),
            300 => Some(10),
            400 => Some(10),
            10 => Some(1),
            _ => None,
        };
        assert!(descends(302, 300, parent) && descends(301, 300, parent));
        assert!(!descends(400, 300, parent));
        assert!(!descends(999, 300, parent));
        assert_eq!(parent_in("302 (a) b (c) S 301 302 302 0"), Some(301));
        assert_eq!(parent_in("nonsense"), None);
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
        assert!(!offer.has(&Target::Area("eDP-1".into(), area(0, 0, 100, 100))));

        let many = (0..200).map(|n| (format!("w{n}"), "app".to_owned(), "ü".repeat(300))).collect();
        let mut offer = Offer { screens: Vec::new(), windows: many };
        assert!(offer.line(1).len() <= MOST_LINE);
        assert!(offer.has(&Target::Window("w0".into())));
        assert!(!offer.has(&Target::Window("w199".into())), "not sent, so it cannot be chosen");
    }

    #[test]
    fn a_picture_of_another_size_is_shown_whole_in_the_middle() {
        let size = |w, h| Size::<i32, Physical>::from((w, h));
        let at = |x, y| Point::<i32, Physical>::from((x, y));
        assert_eq!(fit(size(800, 600), size(800, 600)), (at(0, 0), 1.0));
        assert_eq!(fit(size(400, 300), size(800, 600)), (at(200, 150), 1.0), "never larger than it is");
        assert_eq!(fit(size(1600, 600), size(800, 600)), (at(0, 150), 0.5), "as wide as there is room");
        assert_eq!(fit(size(800, 1200), size(800, 600)), (at(200, 0), 0.5));
        assert_eq!(fit(size(0, 0), size(800, 600)).1, 1.0);
    }

    #[test]
    fn without_sharing_the_shell_waits_for_nothing() {
        let now = Instant::now();
        assert!(Share::new(false, true).settled(now));
        assert!(Share::new(true, false).settled(now), "not installed");
        assert!(!Share::new(true, true).settled(now), "the portal program is started first");
    }
}
