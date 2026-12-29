//! Screen recording and instant replay. The compositor draws the pictures (`record_draw.rs`, as for a screen share) and
//! gives them to `zohara-record`, a small program of its own, over a pipe; that one has ffmpeg write the file. No program
//! can ask for a recording: it starts from the person's keys, from the toolbar of the screenshot chooser (`region.rs`)
//! or from our own shell over the control socket, and the recorder is given no way to read the screen itself.
//!
//! A recording counts down on the screen, then runs until it is stopped. It ends, with a file that plays, when the screen
//! locks (so also before a sleep), when another console is in front, when the recorded window closes or is kept out of
//! captures, when the recorded screen goes or changes its size, when the disk fills, and when the session ends. While it
//! runs the screens stay on and the shell shows a sign with the time and Stop; it is told what runs on its private line
//! (`shell_proc.rs`; also written to `zohara-recording-DISPLAY` for tests and tools). A shell that cannot be kept running
//! ends every recording.
//!
//! Instant replay (`[recording] replay`, off unless chosen) is the same with the pieces kept in memory and nothing
//! saved until asked. It stops at the lock and on another console, its pictures are thrown away, and it starts again
//! afterwards.
//!
//! The file is in `Videos/Screen recordings` (`[recording] folder`). When it is finished the shell is told and shows a card
//! with its first picture (`report_line`).

use std::{
    cell::RefCell,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Read, Write},
    os::{
        fd::OwnedFd,
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc::{Sender, channel},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use smithay::{
    backend::renderer::element::{Id, memory::MemoryRenderBuffer},
    desktop::Window,
    output::Output,
    reexports::calloop::{
        Interest, Mode, PostAction, RegistrationToken,
        generic::Generic,
        timer::{TimeoutAction, Timer},
    },
    utils::{Buffer as BufferCoords, Logical, Physical, Point, Rectangle, Size},
};

use crate::{
    config::Recording,
    night, share::Target, shots,
    state::State,
};

/// The program that writes the file. It is given the pictures of the screen.
const RECORDER: &str = "zohara-record";
/// Frames that may wait for the recorder: one that does not fit is dropped, so the desktop never waits.
const MOST_WAITING: usize = 2;
/// The longest line the recorder says, and the most of them read at once.
const MOST_SAID: usize = 4096;
/// How long the ring of a click is drawn.
pub const RING: Duration = Duration::from_millis(450);
const MOST_RINGS: usize = 16;
/// Replays being saved at once.
const MOST_SAVING: usize = 2;
/// At the end of the session, how long the recorders are waited for.
pub const AT_THE_END: Duration = Duration::from_secs(8);

/// What goes into a recording, chosen on the toolbar or taken from `[recording]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choices {
    pub sound: bool,
    pub mic: bool,
    pub pointer: bool,
    pub clicks: bool,
    pub fps: u32,
}

impl Choices {
    pub fn of(set: &Recording) -> Self {
        Self { sound: set.computer_sound, mic: set.microphone, pointer: set.pointer, clicks: set.clicks, fps: set.fps }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The seconds still counted on the screen.
    Counting(u32),
    Running,
    /// Told to finish: the recorder closes the file.
    Ending,
}

/// What the writer thread is given.
enum Message {
    Frame(Vec<u8>),
    Order(Vec<u8>),
}

/// The pipe to the recorder, written by a thread of its own: the desktop never waits for it.
struct Feed {
    send: Sender<Message>,
    waiting: Arc<AtomicUsize>,
}

impl Feed {
    fn new(mut pipe: ChildStdin) -> Option<Self> {
        let (send, got) = channel::<Message>();
        let waiting = Arc::new(AtomicUsize::new(0));
        let taken = waiting.clone();
        std::thread::Builder::new()
            .name("recording".into())
            .spawn(move || {
                for message in got {
                    let written = match &message {
                        Message::Frame(pixels) => pipe.write_all(b"F").and_then(|()| pipe.write_all(pixels)),
                        Message::Order(bytes) => pipe.write_all(bytes),
                    };
                    if matches!(message, Message::Frame(_)) {
                        taken.fetch_sub(1, Ordering::Relaxed);
                    }
                    if written.is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self { send, waiting })
    }

    /// Whether another picture may be drawn: the recorder has kept up.
    fn ready(&self) -> bool {
        self.waiting.load(Ordering::Relaxed) < MOST_WAITING
    }

    fn frame(&self, pixels: Vec<u8>) {
        self.waiting.fetch_add(1, Ordering::Relaxed);
        let _ = self.send.send(Message::Frame(pixels));
    }

    fn order(&self, bytes: &[u8]) {
        let _ = self.send.send(Message::Order(bytes.to_vec()));
    }
}

/// The screen as it was when the recording of it (or of a part of it) began.
type Seen = (Size<i32, Physical>, f64);

/// One recording, or the replay.
pub struct Take {
    serial: u64,
    pub replay: bool,
    pub target: Target,
    pub choices: Choices,
    pub size: Size<i32, BufferCoords>,
    seen: Option<Seen>,
    pub phase: Phase,
    /// When the count ended, in seconds since 1970 (the shell counts the time from it).
    since: u64,
    feed: Option<Feed>,
    child: Child,
    /// The recording's file (a replay has one only when it is saved).
    out: Option<PathBuf>,
    thumb: PathBuf,
    /// What the recorder says that goes on the card.
    note: String,
    card: bool,
    /// The replay files asked for and not yet written.
    saving: Vec<PathBuf>,
    /// The recorder has said how it ended.
    told: bool,
    /// What it draws (`record_draw.rs`).
    pub canvas: Option<crate::share_draw::Canvas>,
    pub fitted: bool,
    pub sent: bool,
    pub beside: [Id; 4],
    /// The number on the screen while it counts, kept so that it is drawn once a second only.
    pub count_picture: RefCell<Option<(u32, MemoryRenderBuffer)>>,
}

impl Take {
    pub fn counting(&self) -> Option<u32> {
        match self.phase {
            Phase::Counting(left) => Some(left),
            _ => None,
        }
    }

    pub fn running(&self) -> bool {
        self.phase == Phase::Running
    }

    /// The pipe can take a picture.
    pub fn wants_frame(&self) -> bool {
        self.running() && self.feed.as_ref().is_some_and(Feed::ready)
    }

    pub fn give(&mut self, pixels: Vec<u8>) {
        if let Some(feed) = &self.feed {
            feed.frame(pixels);
            self.sent = true;
        }
    }
}

#[derive(Default)]
pub struct Record {
    pub takes: Vec<Take>,
    serial: u64,
    /// The choices of the last toolbar, for the keys: until the session ends or `[recording]` changes.
    pub chosen: Option<Choices>,
    /// Instant replay switched from quick settings or by its action, over the settings.
    replay_hand: Option<bool>,
    /// The replay failed: it stays off, with one message, until it is switched on again or `[recording]` changes.
    replay_broken: bool,
    /// Clicks to ring, where (in points) and when.
    pub clicks: Vec<(Point<f64, Logical>, Instant)>,
    /// The timer that draws the pictures.
    timer: Option<RegistrationToken>,
    written: Option<String>,
}

impl Record {
    /// What is recorded now, as the shell is told.
    pub fn recording_now(&self) -> &str {
        self.written.as_deref().unwrap_or_default()
    }

    /// Whether a recording (not the replay) is counted down or runs: what the record keys stop.
    pub fn busy(&self) -> bool {
        self.takes.iter().any(|t| !t.replay && t.phase != Phase::Ending)
    }

    pub fn counting(&self) -> bool {
        self.takes.iter().any(|t| t.counting().is_some())
    }

    fn replay(&self) -> Option<&Take> {
        self.takes.iter().find(|t| t.replay && t.phase != Phase::Ending)
    }
}

// ---------------------------------------------------------------------------------------------- what is pure

/// The sides of a screen or a part as video wants them: even, never larger than it is.
pub fn even_down(size: Size<i32, Physical>) -> Size<i32, BufferCoords> {
    Size::from(((size.w & !1).max(2), (size.h & !1).max(2)))
}

/// A window's: even, and never smaller than the window (the odd row is black).
pub fn even_up(size: Size<i32, Physical>) -> Size<i32, BufferCoords> {
    Size::from((((size.w + 1) & !1).max(2), ((size.h + 1) & !1).max(2)))
}

/// The year, month and day of a count of days since 1970-01-01 (proleptic Gregorian).
pub fn civil_of(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// `Screen recording 2026-12-26 14-05-09`, at local time `local` (seconds since 1970 on this clock).
pub fn stem(replay: bool, local: i64) -> String {
    let (year, month, day) = civil_of(local.div_euclid(86_400));
    let s = local.rem_euclid(86_400);
    let what = if replay { "Replay" } else { "Screen recording" };
    format!("{what} {year:04}-{month:02}-{day:02} {:02}-{:02}-{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// Makes a new empty file for a recording in `folder`: never one that is there, nor through a link.
pub fn reserve(folder: &Path, stem: &str) -> std::io::Result<PathBuf> {
    for n in 1..=100 {
        let name = if n == 1 { format!("{stem}.mp4") } else { format!("{stem} ({n}).mp4") };
        let path = folder.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(ErrorKind::AlreadyExists, "no new name is free"))
}

/// `Screen recordings` in the videos folder, or what the setting names (as for screenshots).
pub fn folder(setting: &str, home: &Path, dirs: &str) -> Option<PathBuf> {
    if setting.is_empty() {
        let videos = shots::user_dir(dirs, "XDG_VIDEOS_DIR", home).unwrap_or_else(|| home.join("Videos"));
        return Some(videos.join("Screen recordings"));
    }
    shots::folder(setting, home, dirs)
}

/// What the recorder says, a line with tabs between the words.
#[derive(Debug, PartialEq, Eq)]
pub enum Said<'a> {
    /// The encoder is chosen; the sounds that could be opened.
    Ready { computer: bool, mic: bool },
    Note(&'a str),
    LowDisk,
    Saved(u64),
    Failed(&'a str),
    ReplaySaved(u64),
    ReplayFailed(&'a str),
}

pub fn said(line: &str) -> Option<Said<'_>> {
    let mut words = line.split('\t');
    let first = words.next()?;
    let second = words.next().unwrap_or_default();
    Some(match first {
        "ready" => {
            let sounds = words.next().unwrap_or_default();
            let has = |what: &str| sounds.split(',').any(|s| s == what);
            Said::Ready { computer: has("Computer sound"), mic: has("Microphone") }
        }
        "note" => Said::Note(second),
        "low-disk" => Said::LowDisk,
        "saved" => Said::Saved(second.parse().ok()?),
        "failed" => Said::Failed(second),
        "replay-saved" => Said::ReplaySaved(second.parse().ok()?),
        "replay-failed" => Said::ReplayFailed(second),
        _ => return None,
    })
}

/// What the sign is made from: a line a take, `record count 3`, `record on SINCE [sound] [mic]`, `record saving`, or
/// `replay on SECONDS [sound] [mic]`.
pub fn status_line(replay: bool, phase: Phase, since: u64, seconds: u32, choices: Choices) -> Option<String> {
    let sounds = format!("{}{}", if choices.sound { " sound" } else { "" }, if choices.mic { " mic" } else { "" });
    Some(match (replay, phase) {
        (false, Phase::Counting(left)) => format!("record count {left}\n"),
        (false, Phase::Running) => format!("record on {since}{sounds}\n"),
        (false, Phase::Ending) => "record saving\n".into(),
        (true, Phase::Running | Phase::Counting(_)) => format!("replay on {seconds}{sounds}\n"),
        (true, Phase::Ending) => return None,
    })
}

/// The line the shell's card is made from: `record saved` with the file, the small picture, how long it is, which file it
/// is (`Written`), a note, whether the card is wanted, and `recording` or `replay`.
#[allow(clippy::too_many_arguments)]
pub fn saved_line(path: &Path, thumb: &Path, seconds: u64, written: &str, note: &str, card: bool, replay: bool) -> Vec<u8> {
    let what = if replay { "replay" } else { "recording" };
    let card = if card { "1" } else { "0" };
    let seconds = seconds.to_string();
    let note: String = note.chars().take(300).collect();
    let words: [&[u8]; 9] = [
        b"record",
        b"saved",
        path.as_os_str().as_bytes(),
        thumb.as_os_str().as_bytes(),
        seconds.as_bytes(),
        written.as_bytes(),
        note.as_bytes(),
        card.as_bytes(),
        what.as_bytes(),
    ];
    words.join(&0)
}

pub fn failed_line(why: &str) -> Vec<u8> {
    format!("record\0failed\0{}", why.chars().take(300).collect::<String>()).into_bytes()
}

/// Which file it is, as `stat -c '%d %i %s %Y'` would say.
fn written_of(path: &Path) -> Option<String> {
    let m = fs::symlink_metadata(path).ok()?;
    m.is_file().then(|| format!("{} {} {} {}", m.dev(), m.ino(), m.size(), m.mtime()))
}


fn free_mib(folder: &Path) -> Option<u64> {
    let found = rustix::fs::statvfs(folder).ok()?;
    Some(found.f_bavail.saturating_mul(found.f_frsize) / (1024 * 1024))
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The sizes and targets of a recording.
impl State {
    fn record_size(&self, target: &Target) -> Option<Size<i32, BufferCoords>> {
        match target {
            Target::Screen(name) => {
                let output = self.space.outputs().find(|o| o.name() == *name)?;
                Some(even_down(crate::render::screen_pixels(output)?))
            }
            Target::Window(ident) => {
                let (_, _, size) = self.window_to_picture(&self.foreign.surface_of(ident)?)?;
                Some(even_up(size))
            }
            Target::Area(..) => {
                let part = self.share_part(target)?;
                Some(even_down(part.size))
            }
        }
    }

    fn screen_seen(&self, target: &Target) -> Option<Seen> {
        let (Target::Screen(name) | Target::Area(name, _)) = target else { return None };
        let output = self.space.outputs().find(|o| o.name() == *name)?;
        Some((crate::render::screen_pixels(output)?, output.current_scale().fractional_scale()))
    }

    /// The screen the pointer is on, or the first.
    pub fn record_screen_here(&self) -> Option<Output> {
        self.space.output_under(self.pointer_location).next().or_else(|| self.space.outputs().next()).cloned()
    }

    /// The part of one screen a drawn area asks to be recorded: all of a screen when the area covers it.
    pub fn record_area(&self, area: Rectangle<i32, Logical>) -> Option<Target> {
        let screens: Vec<(String, Rectangle<i32, Logical>)> =
            self.space.outputs().filter_map(|o| Some((o.name(), self.space.output_geometry(o)?))).collect();
        let (name, part) = crate::share::on_one_screen(area, &screens)?;
        let whole = screens.iter().any(|(n, g)| *n == name && g.size == part.size);
        Some(if whole { Target::Screen(name) } else { Target::Area(name, part) })
    }

    /// A window as the thing recorded; none that is kept out of captures.
    pub fn record_window(&mut self, window: &Window) -> Option<Target> {
        if crate::windows::hidden_from_capture(window) {
            self.say_no_recording("This window is kept out of screenshots and recordings.");
            return None;
        }
        let ident = self.foreign.identifier_of(window.toplevel()?.wl_surface());
        if ident.is_none() {
            self.say_no_recording("This window cannot be recorded yet.");
        }
        ident.map(Target::Window)
    }

    pub(crate) fn say_no_recording(&mut self, why: &str) {
        eprintln!("zohara-session: no recording: {why}");
        self.tell_shell(&failed_line(why));
    }

    /// Whether the screen can be recorded now: ours, in front and unlocked.
    fn may_record(&self) -> bool {
        // going to sleep: the lock may not be up yet, and a replay must not start again in that moment
        if self.sleeping() {
            return false;
        }
        #[cfg(feature = "drm")]
        let real = self.drm.as_ref().is_some_and(|d| !d.paused());
        #[cfg(not(feature = "drm"))]
        let real = false;
        // with no shell of ours left nothing could show that it is recorded
        real && !self.lock.locked && !self.shell.lost()
    }
}

/// Starting, stopping and following the recorder.
impl State {
    /// Super+Shift+R: stops a recording, else opens the toolbar to choose one (or closes it).
    pub fn record_key(&mut self) {
        if self.record.busy() {
            return self.record_stop();
        }
        if self.pick.as_ref().is_some_and(|p| p.video && !p.counting()) {
            return self.end_pick();
        }
        self.start_record_pick();
    }

    /// Super+Alt+R: stops a recording, else records the screen under the pointer.
    pub fn record_screen_key(&mut self) {
        if self.record.busy() {
            return self.record_stop();
        }
        let choices = self.record.chosen.unwrap_or_else(|| Choices::of(&self.config.recording));
        if let Some(output) = self.record_screen_here() {
            self.end_pick();
            self.record_start(Target::Screen(output.name()), choices);
        }
    }

    /// Stops the recording: during the count nothing is kept, afterwards the file is finished.
    pub fn record_stop(&mut self) {
        for take in &mut self.record.takes {
            if !take.replay {
                end(take);
            }
        }
        self.record_round();
    }

    /// The file says something new about recording: the toolbar's last choices give way to it, and so does the switch of
    /// quick settings when the file's own switch changed. A replay that runs is started again with what is wanted now.
    pub fn record_settings_changed(&mut self, new: &Recording) {
        self.record.chosen = None;
        self.record.replay_broken = false;
        if new.replay != self.config.recording.replay {
            self.record.replay_hand = None;
        }
        for take in &mut self.record.takes {
            if take.replay {
                end(take);
            }
        }
    }

    /// Before a sleep: every recording is finished now and the replay thrown away, not at the moment the lock is up.
    pub fn record_end_all(&mut self) {
        for take in &mut self.record.takes {
            end(take);
        }
        self.record_round();
    }

    /// Begins to record `target`, after the count.
    pub fn record_start(&mut self, target: Target, choices: Choices) {
        if self.record.busy() || !self.may_record() {
            return;
        }
        let set = self.config.recording.clone();
        let out = match self.new_recording_file(false) {
            Ok(out) => out,
            Err(why) => return self.say_no_recording(&why),
        };
        let count = set.countdown;
        if let Err(why) = self.start_take(target, choices, Some(out.clone()), Phase::Counting(count)) {
            let _ = fs::remove_file(&out);
            return self.say_no_recording(&why);
        }
        let serial = self.record.serial;
        if count == 0 {
            return self.record_go(serial);
        }
        let added = self.handle.insert_source(Timer::from_duration(Duration::from_secs(1)), move |_, _, state| state.record_count(serial));
        if let Err(e) = added {
            eprintln!("zohara-session: the countdown will not run: {e}");
            return self.record_go(serial);
        }
        self.record_round();
    }

    /// A new empty file in the recordings folder, with room on its disk.
    fn new_recording_file(&mut self, replay: bool) -> Result<PathBuf, String> {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let dirs = shots::user_dirs_text(&home);
        let set = &self.config.recording;
        let folder = folder(&set.folder, &home, &dirs).ok_or("The recordings folder in the settings is not a folder.")?;
        fs::create_dir_all(&folder).map_err(|e| format!("The folder {} cannot be made: {e}", folder.display()))?;
        if free_mib(&folder).is_some_and(|free| free < set.min_free_mb) {
            return Err("There is not enough free space to record.".into());
        }
        let now = i64::try_from(unix_now()).unwrap_or(0);
        reserve(&folder, &stem(replay, now + night::zone_offset(now)))
            .map_err(|e| format!("No new file can be made in {}: {e}", folder.display()))
    }

    /// Starts a recorder for a take, which waits for `G` before it records.
    fn start_take(&mut self, target: Target, choices: Choices, out: Option<PathBuf>, phase: Phase) -> Result<(), String> {
        let size = self.record_size(&target).ok_or("There is nothing to record.")?;
        let program = crate::programs::find(RECORDER).ok_or("The recorder (zohara-record) is not installed.")?;
        let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or("No runtime directory.")?);
        self.record.serial += 1;
        let serial = self.record.serial;
        let display = Path::new(&self.socket_name).file_name().unwrap_or_default().to_owned();
        let named = |what: &str| {
            let mut name = OsString::from(what);
            name.push(&display);
            name
        };
        let mut thumb_name = named("zohara-recording-thumb-");
        thumb_name.push(format!("-{serial}.png"));
        let thumb = runtime.join(thumb_name);
        let set = &self.config.recording;
        let mut command = Command::new(program);
        command.args(["--width".into(), size.w.to_string(), "--height".into(), size.h.to_string()]);
        command.args(["--fps".into(), choices.fps.to_string(), "--min-free".into(), set.min_free_mb.to_string()]);
        command.arg("--thumb").arg(&thumb);
        if choices.sound {
            command.arg("--sound");
        }
        if choices.mic {
            command.arg("--mic");
        }
        if set.encoder == "software" {
            command.arg("--software");
        }
        match &out {
            Some(out) => {
                command.arg("--out").arg(out);
            }
            None => {
                command.args(["--replay".into(), set.replay_seconds.to_string()]);
                command.arg("--replay-dir").arg(runtime.join(named("zohara-replay-")));
            }
        }
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).env_remove("WAYLAND_DISPLAY").env_remove("DISPLAY");
        let card = set.card;
        let mut child = command.spawn().map_err(|e| format!("The recorder could not be started: {e}"))?;
        let (pipe, said) = (child.stdin.take(), child.stdout.take());
        let feed = pipe.and_then(Feed::new);
        let (Some(feed), Some(said)) = (feed, said) else {
            let _ = child.kill().and_then(|()| child.wait().map(drop));
            return Err("The recorder could not be given the pictures.".into());
        };
        let seen = self.screen_seen(&target);
        self.record.takes.push(Take {
            serial,
            replay: out.is_none(),
            target,
            choices,
            size,
            seen,
            phase,
            since: unix_now(),
            feed: Some(feed),
            child,
            out,
            thumb,
            note: String::new(),
            card,
            saving: Vec::new(),
            told: false,
            canvas: None,
            fitted: false,
            sent: false,
            beside: std::array::from_fn(|_| Id::new()),
            count_picture: RefCell::default(),
        });
        self.listen_to_recorder(serial, said);
        Ok(())
    }

    /// Reads what a recorder says, until its end.
    fn listen_to_recorder(&mut self, serial: u64, said_by: std::process::ChildStdout) {
        let mut heard = Vec::new();
        let source = Generic::new(File::from(OwnedFd::from(said_by)), Interest::READ, Mode::Level);
        let added = self.handle.insert_source(source, move |_, file, state| {
            let mut buffer = [0u8; 1024];
            let mut from: &File = file;
            Ok(match from.read(&mut buffer) {
                Ok(n) if n > 0 => {
                    heard.extend_from_slice(&buffer[..n]);
                    while let Some(end) = heard.iter().position(|b| *b == b'\n') {
                        let line: Vec<u8> = heard.drain(..=end).collect();
                        state.record_said(serial, String::from_utf8_lossy(&line[..end]).as_ref());
                    }
                    // a line that never ends is thrown away
                    if heard.len() > MOST_SAID {
                        heard.clear();
                    }
                    PostAction::Continue
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => PostAction::Continue,
                _ => {
                    state.record_gone(serial);
                    PostAction::Remove
                }
            })
        });
        if let Err(e) = added {
            eprintln!("zohara-session: the recorder is not listened to: {e}");
        }
    }

    fn record_count(&mut self, serial: u64) -> TimeoutAction {
        let Some(take) = self.record.takes.iter_mut().find(|t| t.serial == serial) else { return TimeoutAction::Drop };
        let Phase::Counting(left) = take.phase else { return TimeoutAction::Drop };
        match crate::region::after_second(left) {
            Some(next) => {
                take.phase = Phase::Counting(next);
                self.record_round();
                TimeoutAction::ToDuration(Duration::from_secs(1))
            }
            None => {
                self.record_go(serial);
                TimeoutAction::Drop
            }
        }
    }

    /// The count is over: the first picture, then the word to begin.
    fn record_go(&mut self, serial: u64) {
        let Some(take) = self.record.takes.iter_mut().find(|t| t.serial == serial) else { return };
        take.phase = Phase::Running;
        take.since = unix_now();
        self.record_round();
        #[cfg(feature = "drm")]
        crate::drm::record_now(self);
        if let Some(feed) = self.record.takes.iter().find(|t| t.serial == serial).and_then(|t| t.feed.as_ref()) {
            feed.order(b"G");
        }
    }

    fn record_said(&mut self, serial: u64, line: &str) {
        let Some(at) = self.record.takes.iter().position(|t| t.serial == serial) else { return };
        let Some(word) = said(line) else { return };
        let take = &mut self.record.takes[at];
        match word {
            Said::Ready { computer, mic } => {
                take.choices.sound = computer;
                take.choices.mic = mic;
            }
            Said::Note(note) => {
                if !take.note.is_empty() {
                    take.note.push(' ');
                }
                take.note.push_str(note);
            }
            Said::LowDisk => {
                let why = "The disk was nearly full, so the recording was stopped.";
                take.note = why.into();
                let replay = take.replay;
                end(take);
                if replay {
                    take.told = true;
                    self.replay_stops_failed(why);
                }
            }
            Said::Saved(seconds) => {
                take.told = true;
                let (path, thumb, note, card) = (take.out.clone(), take.thumb.clone(), take.note.clone(), take.card);
                end(take);
                if let Some(path) = path {
                    self.tell_saved(&path, &thumb, seconds, &note, card, false);
                }
            }
            Said::Failed(why) => {
                take.told = true;
                let (replay, why) = (take.replay, why.to_owned());
                end(take);
                if replay {
                    self.replay_stops_failed(&why);
                } else {
                    self.say_no_recording(&why);
                }
            }
            Said::ReplaySaved(seconds) => {
                if !take.saving.is_empty() {
                    let path = take.saving.remove(0);
                    let (thumb, note, card) = (take.thumb.clone(), take.note.clone(), take.card);
                    self.tell_saved(&path, &thumb, seconds, &note, card, true);
                }
            }
            Said::ReplayFailed(why) => {
                if !take.saving.is_empty() {
                    let path = take.saving.remove(0);
                    let why = why.to_owned();
                    remove_if_empty(&path);
                    self.say_no_recording(&why);
                }
            }
        }
        self.record_round();
    }

    fn tell_saved(&mut self, path: &Path, thumb: &Path, seconds: u64, note: &str, card: bool, replay: bool) {
        let Some(written) = written_of(path) else {
            return self.say_no_recording("The recording's file is not there.");
        };
        eprintln!("zohara-session: recorded {}", path.display());
        self.tell_shell(&saved_line(path, thumb, seconds, &written, note, card, replay));
    }

    fn replay_stops_failed(&mut self, why: &str) {
        self.record.replay_broken = true;
        self.say_no_recording(&format!("Instant replay stopped and is off now: {why}"));
    }

    /// The recorder's end. One that did not say how it ended (it crashed) leaves the file as far as it got, which plays.
    fn record_gone(&mut self, serial: u64) {
        let Some(at) = self.record.takes.iter().position(|t| t.serial == serial) else { return };
        let mut take = self.record.takes.remove(at);
        take.feed = None;
        // a count that was given up says nothing, and neither does a replay that was switched off
        let silent = take.told || take.phase == Phase::Ending && !take.sent;
        if !silent {
            match &take.out {
                Some(out) if written_of(out).is_some() && fs::metadata(out).is_ok_and(|m| m.len() > 0) => {
                    let note = "The recorder stopped unexpectedly: the file may be cut short.";
                    self.tell_saved(out, &take.thumb, unix_now().saturating_sub(take.since), note, take.card, false);
                }
                _ if take.phase != Phase::Ending => {
                    if take.replay {
                        self.replay_stops_failed("the recorder stopped.");
                    } else {
                        self.say_no_recording("The recorder stopped.");
                    }
                }
                _ => {}
            }
        }
        if let Some(out) = &take.out {
            remove_if_empty(out);
        }
        for path in &take.saving {
            remove_if_empty(path);
        }
        if matches!(take.child.try_wait(), Ok(None)) {
            self.children.push(take.child);
        }
        self.record_round();
    }

    /// Instant replay as it is wanted now: from the quick settings or its action, else the settings.
    pub fn replay_wanted(&self) -> bool {
        !self.record.replay_broken && self.record.replay_hand.unwrap_or(self.config.recording.replay)
    }

    pub fn set_replay(&mut self, on: Option<bool>) {
        let on = on.unwrap_or(!self.replay_wanted());
        self.record.replay_hand = Some(on);
        self.record.replay_broken = false;
        self.record_round();
    }

    /// Super+Alt+G: the last seconds become a file.
    pub fn replay_save(&mut self) {
        if self.record.replay().is_none_or(|t| !t.running()) {
            return self.say_no_recording("Instant replay is off. Turn it on in quick settings first.");
        }
        if self.record.replay().is_some_and(|t| t.saving.len() >= MOST_SAVING) {
            return;
        }
        let out = match self.new_recording_file(true) {
            Ok(out) => out,
            Err(why) => return self.say_no_recording(&why),
        };
        let Some(take) = self.record.takes.iter_mut().find(|t| t.replay && t.running()) else { return };
        let Some(feed) = &take.feed else { return };
        let name = out.as_os_str().as_bytes();
        let mut order = vec![b'S'];
        order.extend_from_slice(&u32::try_from(name.len()).unwrap_or(0).to_le_bytes());
        order.extend_from_slice(name);
        feed.order(&order);
        take.saving.push(out);
    }

    /// Ends what may not go on, starts the replay when it is due, and writes the shell's sign. Called every round.
    pub fn record_round(&mut self) {
        let may = self.may_record();
        let mut takes = std::mem::take(&mut self.record.takes);
        for take in &mut takes {
            if take.phase == Phase::Ending {
                continue;
            }
            let goes_on = may
                && match &take.target {
                    Target::Screen(_) | Target::Area(..) => take.seen.is_some() && self.screen_seen(&take.target) == take.seen,
                    Target::Window(ident) => {
                        let window = self.foreign.surface_of(ident).and_then(|s| self.window_of(&s));
                        window.is_some_and(|w| !crate::windows::hidden_from_capture(&w))
                    }
                };
            // the replay of another size of picture, or switched off, ends too
            let unwanted = take.replay && !self.replay_wanted();
            if !goes_on || unwanted {
                end(take);
            }
        }
        takes.append(&mut self.record.takes);
        self.record.takes = takes;
        self.start_replay_when_due();
        self.sync_recording_file();
        self.sync_record_timer();
    }

    fn start_replay_when_due(&mut self) {
        if !self.replay_wanted() || self.record.takes.iter().any(|t| t.replay) || !self.may_record() {
            return;
        }
        let Some(output) = self.record_screen_here() else { return };
        // as the settings say, never as the last toolbar did: a microphone switched on for one recording is not on here
        let choices = Choices::of(&self.config.recording);
        match self.start_take(Target::Screen(output.name()), choices, None, Phase::Running) {
            Ok(()) => {
                let serial = self.record.serial;
                self.record_go(serial);
            }
            Err(why) => self.replay_stops_failed(&why),
        }
    }

    fn sync_recording_file(&mut self) {
        let seconds = self.config.recording.replay_seconds;
        let text: String = self
            .record
            .takes
            .iter()
            .filter_map(|t| status_line(t.replay, t.phase, t.since, seconds, t.choices))
            // a take that ends having recorded nothing shows nothing
            .collect();
        if self.record.written.as_deref() != Some(text.as_str()) {
            self.write_file("zohara-recording", &text);
            self.record.written = Some(text);
        }
    }

    /// The timer that draws runs while something is recorded, as often as the fastest of them asks.
    fn sync_record_timer(&mut self) {
        let wanted = self.record.takes.iter().any(Take::running);
        if !wanted {
            if let Some(token) = self.record.timer.take() {
                self.handle.remove(token);
            }
            return;
        }
        if self.record.timer.is_some() {
            return;
        }
        let added = self.handle.insert_source(Timer::immediate(), |_, _, state| {
            let fps = state.record.takes.iter().filter(|t| t.running()).map(|t| t.choices.fps).max().unwrap_or(30);
            state.record.clicks.retain(|(_, at)| at.elapsed() < RING);
            state.record_round();
            #[cfg(feature = "drm")]
            crate::drm::record_now(state);
            // the round may have taken the timer away
            match state.record.timer {
                Some(_) => TimeoutAction::ToDuration(Duration::from_secs(1) / fps.max(1)),
                None => TimeoutAction::Drop,
            }
        });
        self.record.timer = added.ok();
    }

    /// A button or a finger went down at `at`: a ring in the recordings that show clicks.
    pub fn record_click(&mut self, at: Point<f64, Logical>) {
        if self.record.takes.iter().any(|t| t.running() && t.choices.clicks) {
            if self.record.clicks.len() >= MOST_RINGS {
                self.record.clicks.remove(0);
            }
            self.record.clicks.push((at, Instant::now()));
        }
    }

    /// The session ends: every recording is finished, and waited for a while.
    pub fn record_shutdown(&mut self) {
        for take in &mut self.record.takes {
            end(take);
        }
        let until = Instant::now() + AT_THE_END;
        while Instant::now() < until && self.record.takes.iter_mut().any(|t| matches!(t.child.try_wait(), Ok(None))) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Tells a take to finish. A count is given up: nothing was recorded.
fn end(take: &mut Take) {
    if take.phase == Phase::Ending {
        return;
    }
    let counting = matches!(take.phase, Phase::Counting(_));
    take.phase = Phase::Ending;
    if counting {
        take.sent = false;
    }
    // the word goes, then the pipe is closed, which the recorder reads as the same
    if let Some(feed) = take.feed.take() {
        feed.order(if counting || take.replay { b"X" } else { b"Q" });
    }
}

/// Takes away a reserved file that nothing was written into.
fn remove_if_empty(path: &Path) {
    if fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() == 0) {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_sides_are_even() {
        assert_eq!(even_down((1365, 767).into()), Size::from((1364, 766)));
        assert_eq!(even_up((401, 300).into()), Size::from((402, 300)));
        assert_eq!(even_down((1, 1).into()), Size::from((2, 2)));
    }

    #[test]
    fn a_name_says_the_day_and_time() {
        // 2026-12-26 14:05:09 on this clock
        assert_eq!(stem(false, 1_798_293_909), "Screen recording 2026-12-26 14-05-09");
        assert_eq!(stem(true, 0), "Replay 1970-01-01 00-00-00");
        assert_eq!(civil_of(19_782), (2024, 2, 29));
        assert_eq!(civil_of(-1), (1969, 12, 31));
    }

    #[test]
    fn a_new_file_never_takes_the_name_of_another_or_of_a_link() {
        let dir = std::env::temp_dir().join(format!("zohara-record-names-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        std::os::unix::fs::symlink(dir.join("victim"), dir.join("a.mp4")).unwrap();
        assert_eq!(reserve(&dir, "a").unwrap(), dir.join("a (2).mp4"));
        assert_eq!(reserve(&dir, "a").unwrap(), dir.join("a (3).mp4"));
        assert!(!dir.join("victim").exists());
        remove_if_empty(&dir.join("a (2).mp4"));
        assert!(!dir.join("a (2).mp4").exists() && dir.join("a.mp4").is_symlink());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_folder_is_in_the_videos_folder_unless_set() {
        let home = Path::new("/home/me");
        assert_eq!(folder("", home, ""), Some("/home/me/Videos/Screen recordings".into()));
        assert_eq!(folder("", home, "XDG_VIDEOS_DIR=\"$HOME/Filme\"\n"), Some("/home/me/Filme/Screen recordings".into()));
        assert_eq!(folder("~/v", home, ""), Some("/home/me/v".into()));
        assert_eq!(folder("v", home, ""), None);
    }

    #[test]
    fn the_recorders_lines_are_read() {
        assert_eq!(said("ready\tlibx264\tComputer sound,Microphone"), Some(Said::Ready { computer: true, mic: true }));
        assert_eq!(said("ready\tlibx264\t"), Some(Said::Ready { computer: false, mic: false }));
        assert_eq!(said("saved\t12"), Some(Said::Saved(12)));
        assert_eq!(said("replay-failed\tfull"), Some(Said::ReplayFailed("full")));
        assert_eq!(said("low-disk"), Some(Said::LowDisk));
        for bad in ["", "saved\tx", "what", "started\tlibx264"] {
            assert_eq!(said(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_sign_is_told_the_phase_the_time_and_the_sounds() {
        let choices = Choices { sound: true, mic: true, pointer: true, clicks: false, fps: 30 };
        let quiet = Choices { sound: false, mic: false, ..choices };
        assert_eq!(status_line(false, Phase::Counting(3), 0, 30, choices).unwrap(), "record count 3\n");
        assert_eq!(status_line(false, Phase::Running, 100, 30, choices).unwrap(), "record on 100 sound mic\n");
        assert_eq!(status_line(false, Phase::Running, 100, 30, quiet).unwrap(), "record on 100\n");
        assert_eq!(status_line(false, Phase::Ending, 100, 30, quiet).unwrap(), "record saving\n");
        assert_eq!(status_line(true, Phase::Running, 100, 30, choices).unwrap(), "replay on 30 sound mic\n");
        assert_eq!(status_line(true, Phase::Ending, 100, 30, choices), None);
    }

    #[test]
    fn the_card_is_told_in_words_with_a_zero_between_them() {
        let line = saved_line(Path::new("/v/a.mp4"), Path::new("/r/t.png"), 7, "1 2 3 4", "", true, false);
        assert_eq!(line, b"record\0saved\0/v/a.mp4\0/r/t.png\x007\x001 2 3 4\0\x001\0recording");
        assert_eq!(failed_line("no"), b"record\0failed\0no");
    }
}
