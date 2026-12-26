//! Screenshots (`ext-image-copy-capture`). Only programs the compositor itself starts for this (the Print Screen key)
//! may read the screen: they get a private connection. `ZOHARA_ALLOW_CAPTURE=1` opens it to every program, for testing
//! or for a screen-sharing portal the person chose to run. Screen sharing itself is in `share.rs`.

use std::{os::fd::OwnedFd, os::unix::net::UnixStream, process::Stdio, sync::{Arc, atomic::Ordering}, time::{Duration, Instant}};

use smithay::{
    desktop::Window,
    output::{Output, WeakOutput},
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        wayland_server::{Client, DisplayHandle, protocol::{wl_shm, wl_surface::WlSurface}},
    },
    utils::{Buffer as BufferCoords, Physical, Scale, Size},
    wayland::{
        foreign_toplevel_list::ForeignToplevelHandle,
        image_capture_source::{
            ImageCaptureSource, ImageCaptureSourceHandler, OutputCaptureSourceHandler, OutputCaptureSourceState,
            ToplevelCaptureSourceHandler, ToplevelCaptureSourceState,
        },
        image_copy_capture::{
            BufferConstraints, CaptureFailureReason, Frame, FrameRef, ImageCopyCaptureHandler, ImageCopyCaptureState, Session,
            SessionRef,
        },
    },
};

use crate::state::{ClientState, State};

/// More pictures than this waiting at once is a program asking in a loop.
const MOST_WAITING: usize = 8;

/// The longest side of a window's picture, in pixels.
const MOST_WINDOW: i32 = 8192;

/// A picture a program asked for, taken the next time its screen is drawn. `window` is a window's surface: its picture is
/// then drawn alone, when its screen (`output`) is next drawn (see `thumbs`).
pub struct Wanted {
    pub output: WeakOutput,
    pub with_pointer: bool,
    pub frame: Frame,
    #[cfg_attr(not(feature = "drm"), allow(dead_code))]
    pub window: Option<WlSurface>,
}

/// The identifier (`ext-foreign-toplevel-list`) of the window a capture source was made for, kept in the source.
pub struct Ident(pub String);

pub struct Capture {
    sources: OutputCaptureSourceState,
    toplevels: ToplevelCaptureSourceState,
    copy: ImageCopyCaptureState,
    /// Kept while their programs want them: dropping one stops it.
    sessions: Vec<Session>,
    pub wanted: Vec<Wanted>,
    /// The programs that read the screen lately, with when each was last seen (`held_readers`).
    recent: Vec<(String, Instant)>,
}

impl Capture {
    /// Whether a program takes pictures of a window or the screen now: a window it may be reading is not slowed down.
    pub fn busy(&self) -> bool {
        !self.wanted.is_empty() || !self.sessions.is_empty()
    }
}

fn may_capture(client: &Client) -> bool {
    crate::x11::may_use(client)
        && (std::env::var_os("ZOHARA_ALLOW_CAPTURE").is_some_and(|v| v == "1")
            || client.get_data::<ClientState>().is_some_and(|c| c.privileged || c.sharer))
}

/// Windows' pictures (thumbnails) go to the shell, and to the programs that may read the screen anyway. Never to anything
/// that came through the X11 satellite.
fn may_capture_window(client: &Client) -> bool {
    crate::x11::may_use(client) && client.get_data::<ClientState>().is_some_and(|c| c.shell.load(Ordering::Relaxed))
        || may_capture(client)
}

impl Capture {
    pub fn new(dh: &DisplayHandle) -> Self {
        Self {
            sources: OutputCaptureSourceState::new_with_filter::<State, _>(dh, may_capture),
            toplevels: ToplevelCaptureSourceState::new_with_filter::<State, _>(dh, may_capture_window),
            // the shell needs the copy manager too; with no screen source it can copy nothing but windows
            copy: ImageCopyCaptureState::new_with_filter::<State, _>(dh, may_capture_window),
            sessions: Vec::new(),
            wanted: Vec::new(),
            recent: Vec::new(),
        }
    }

    /// Gives up on the pictures of a screen that cannot be drawn now (or of all screens).
    #[cfg(feature = "drm")]
    pub fn give_up(&mut self, output: Option<&Output>) {
        let (gone, rest): (Vec<Wanted>, Vec<Wanted>) =
            std::mem::take(&mut self.wanted).into_iter().partition(|w| output.is_none() || w.output.upgrade().as_ref() == output);
        self.wanted = rest;
        gone.into_iter().for_each(|w| w.frame.fail(CaptureFailureReason::Unknown));
    }

    /// The pictures wanted of this screen.
    #[cfg(feature = "drm")]
    pub fn take_for(&mut self, output: &Output) -> Vec<Wanted> {
        let (of_this, rest) = std::mem::take(&mut self.wanted).into_iter().partition(|w| w.output.upgrade().as_ref() == Some(output));
        self.wanted = rest;
        of_this
    }
}

/// The most programs listed as reading the screen, and the longest name of one (the shell's privacy signs read the file).
const MOST_READERS: usize = 16;
const READER_NAME: usize = 40;

/// How long a name stays listed after its last picture session: a screenshot's is over in a moment, and the shell reads
/// the file only once a second.
const READER_HOLD: Duration = Duration::from_secs(2);

/// What a program that reads the screen is listed as; `None` for the shell's own connection. A connection of our own is
/// a socket pair made here, so its process number is this program's and not the screenshot tool's: it is named by its job.
fn reader_label(shell: bool, own_job: bool, sharer: bool, comm: Option<String>) -> Option<String> {
    if shell {
        return None;
    }
    if sharer {
        return Some("Screen sharing".to_owned());
    }
    if own_job {
        return Some("Screenshot".to_owned());
    }
    Some(comm.unwrap_or_else(|| "Program".to_owned()))
}

/// Notes who reads now and forgets those not seen for `READER_HOLD`; gives the names to list, the newest last.
pub fn held_readers(recent: &mut Vec<(String, Instant)>, reading: &[String], now: Instant) -> Vec<String> {
    for name in reading {
        match recent.iter_mut().find(|(known, _)| known == name) {
            Some(entry) => entry.1 = now,
            None => recent.push((name.clone(), now)),
        }
    }
    recent.retain(|(_, seen)| now.saturating_duration_since(*seen) < READER_HOLD);
    // a program could come and go under ever new names
    let extra = recent.len().saturating_sub(MOST_READERS);
    recent.drain(..extra);
    recent.iter().map(|(name, _)| name.clone()).collect()
}

/// The file the shell reads for the screen-reading sign: one program a line. Names are cleaned the same way the shell
/// cleans them: a letter, a digit or one of a few signs stays, anything else is a space; repeats go. A name with nothing
/// left is "Program": no name takes a program off the list.
pub fn readers_text(names: &[String]) -> String {
    let mut kept: Vec<String> = Vec::new();
    for name in names {
        let clean: String = name
            .chars()
            .map(|c| if c.is_alphanumeric() || " -_.+()&:".contains(c) { c } else { ' ' })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(READER_NAME)
            .collect();
        let clean = if clean.is_empty() { "Program".to_owned() } else { clean };
        if !kept.contains(&clean) {
            kept.push(clean);
        }
        if kept.len() == MOST_READERS {
            break;
        }
    }
    kept.iter().map(|name| format!("{name}\n")).collect()
}

impl State {
    /// The programs reading the screen now, one name for each program that holds a picture session. The shell's own
    /// connection (its thumbnails) does not count.
    pub fn screen_readers(&self) -> Vec<String> {
        let shared = self.share.live.iter().map(|l| &l.session);
        self.capture.sessions.iter().chain(shared).filter_map(|session| session.client()).filter_map(|client| self.reader_name(&client)).collect()
    }

    fn reader_name(&self, client: &Client) -> Option<String> {
        let data = client.get_data::<ClientState>();
        let pid = client.get_credentials(&self.display_handle).ok().map(|cred| cred.pid);
        reader_label(
            data.is_some_and(|d| d.shell.load(Ordering::Relaxed)),
            data.is_some_and(|d| d.privileged),
            data.is_some_and(|d| d.sharer),
            pid.and_then(crate::unresponsive::comm_of),
        )
    }

    /// The names to write for the shell: who reads now and who did a moment ago.
    pub fn listed_readers(&mut self) -> Vec<String> {
        let reading = self.screen_readers();
        held_readers(&mut self.capture.recent, &reading, Instant::now())
    }

    /// A session began or ended: its program is noted at once, as both can happen between two rounds, and the loop is
    /// woken when the hold is over so that the name goes.
    fn note_reader(&mut self, client: Option<Client>) {
        let Some(name) = client.and_then(|c| self.reader_name(&c)) else { return };
        held_readers(&mut self.capture.recent, &[name], Instant::now());
        let wake = Timer::from_duration(READER_HOLD + Duration::from_millis(100));
        if let Err(e) = self.handle.insert_source(wake, |_, _, _| TimeoutAction::Drop) {
            eprintln!("zohara-session: the screen-reader list may stay longer: {e}");
        }
    }

    /// The window with this surface and the size of its picture in pixels, also when it is minimised or on another
    /// desktop: its picture is drawn alone, so nothing that covers it is in it.
    pub fn window_to_picture(&self, surface: &WlSurface) -> Option<(Window, Scale<f64>, Size<i32, Physical>)> {
        let window = self.space.elements().chain(self.minimized.iter()).chain(self.parked.iter()).find(|w| w.toplevel().is_some_and(|t| t.wl_surface() == surface))?.clone();
        let output = self.space.outputs_for_element(&window).into_iter().next().or_else(|| self.space.outputs().next().cloned())?;
        let scale = Scale::from(output.current_scale().fractional_scale());
        let size: Size<i32, Physical> = window.geometry().size.to_physical_precise_round(scale);
        let sane = (1..=MOST_WINDOW).contains(&size.w) && (1..=MOST_WINDOW).contains(&size.h);
        sane.then_some((window, scale, size))
    }

    /// A window's picture for the shell's thumbnails: none behind the lock, none of a window with `hide_from_capture`.
    fn wanted_window(&mut self, ident: &str, frame: Frame) {
        let surface = (!self.lock.locked && self.capture.wanted.len() < MOST_WAITING).then(|| self.foreign.surface_of(ident)).flatten();
        // one kept out of captures has no picture here either: the card itself may be on a screenshot
        let surface = surface.filter(|s| self.window_to_picture(s).is_some_and(|(w, ..)| !crate::windows::hidden_from_capture(&w)));
        // drawn with whichever screen is drawn next; the one it is on does not matter
        let output = self.space.outputs().map(|o| o.downgrade()).find(|o| self.can_picture(o));
        match (surface, output) {
            (Some(surface), Some(output)) => self.capture.wanted.push(Wanted { output, with_pointer: false, frame, window: Some(surface) }),
            _ => frame.fail(CaptureFailureReason::Unknown),
        }
    }

    /// Whether a picture of this screen can be taken now: a real screen, with its console in front, and never while the
    /// screen is locked (a password shown with the eye must not be captured).
    fn can_picture(&self, output: &WeakOutput) -> bool {
        #[cfg(feature = "drm")]
        return !self.lock.locked && output.upgrade().is_some_and(|o| self.screen_is_drawn(&o));
        // inside a window on another desktop that desktop takes the pictures
        #[cfg(not(feature = "drm"))]
        {
            let _ = output;
            false
        }
    }

    /// Starts `ZOHARA_SCREEN_PROGRAM` (`kanshi`, say): one program with its arguments, on a connection that may arrange
    /// the screens. Like the other such commands it cannot be set in the settings file.
    #[cfg(feature = "drm")]
    pub fn start_screen_program(&mut self) {
        let command = std::env::var("ZOHARA_SCREEN_PROGRAM").unwrap_or_default();
        let mut words = command.split_whitespace();
        let Some(program) = words.next() else { return };
        let mut command = std::process::Command::new(program);
        command.args(words);
        self.spawn_on_own_connection(command, ClientState { screen_program: true, ..Default::default() }, false, "start the screen program");
    }

    /// Starts a program that may read the screen. `command` is that one program and its arguments, or the built-in
    /// script: nothing else may get the connection.
    /// Gives back the program's standard output, when the command set it up as a pipe.
    pub fn spawn_with_capture(&mut self, command: std::process::Command, names_socket: bool) -> Option<std::process::ChildStdout> {
        self.spawn_on_own_connection(command, ClientState { privileged: true, ..Default::default() }, names_socket, "take a screenshot")
    }

    /// Starts a program on a connection of its own, so it can be told apart. The connection is its standard input,
    /// which needs no unsafe code; it finds it through `WAYLAND_SOCKET`, set here unless `names_socket` says the
    /// command does that itself.
    pub fn spawn_on_own_connection(
        &mut self,
        command: std::process::Command,
        data: ClientState,
        names_socket: bool,
        job: &str,
    ) -> Option<std::process::ChildStdout> {
        let mut child = self.start_on_own_connection(command, data, names_socket, job)?;
        let said = child.stdout.take();
        self.children.push(child);
        said
    }

    /// The same, for a program that is looked after: the caller keeps it.
    pub fn start_on_own_connection(
        &mut self,
        mut command: std::process::Command,
        data: ClientState,
        names_socket: bool,
        job: &str,
    ) -> Option<std::process::Child> {
        let (ours, theirs) = match UnixStream::pair() {
            Ok(pair) => pair,
            Err(e) => {
                eprintln!("zohara-session: could not {job}: {e}");
                return None;
            }
        };
        if let Err(e) = self.display_handle.insert_client(ours, Arc::new(data)) {
            eprintln!("zohara-session: could not {job}: {e}");
            return None;
        }
        if !names_socket {
            command.env("WAYLAND_SOCKET", "0");
        }
        command.env("XCURSOR_SIZE", self.cursors.borrow().size().to_string());
        let started = command.stdin(Stdio::from(OwnedFd::from(theirs))).env_remove("WAYLAND_DISPLAY").env_remove("DISPLAY").spawn();
        match started {
            Ok(child) => Some(child),
            Err(e) => {
                eprintln!("zohara-session: could not {job}: {e}");
                None
            }
        }
    }
}

impl ImageCaptureSourceHandler for State {}

impl ToplevelCaptureSourceHandler for State {
    fn toplevel_capture_source_state(&mut self) -> &mut ToplevelCaptureSourceState {
        &mut self.capture.toplevels
    }

    fn toplevel_source_created(&mut self, source: ImageCaptureSource, toplevel: ForeignToplevelHandle) {
        source.user_data().insert_if_missing(|| Ident(toplevel.identifier()));
    }
}

impl OutputCaptureSourceHandler for State {
    fn output_capture_source_state(&mut self) -> &mut OutputCaptureSourceState {
        &mut self.capture.sources
    }

    fn output_source_created(&mut self, source: ImageCaptureSource, output: &Output) {
        source.user_data().insert_if_missing(|| output.downgrade());
    }
}

impl ImageCopyCaptureHandler for State {
    fn image_copy_capture_state(&mut self) -> &mut ImageCopyCaptureState {
        &mut self.capture.copy
    }

    fn capture_constraints(&mut self, source: &ImageCaptureSource) -> Option<BufferConstraints> {
        if let Some(ident) = source.user_data().get::<Ident>() {
            // the size the window has now; a window that changes size is asked for again by the shell
            let surface = self.foreign.surface_of(&ident.0)?;
            let (_, _, size) = self.window_to_picture(&surface)?;
            let size: Size<i32, BufferCoords> = (size.w, size.h).into();
            return Some(BufferConstraints { size, shm: vec![wl_shm::Format::Xrgb8888, wl_shm::Format::Argb8888], dma: None });
        }
        let output = source.user_data().get::<WeakOutput>()?.upgrade()?;
        let mode = output.current_mode()?;
        let size: Size<i32, BufferCoords> = (mode.size.w, mode.size.h).into();
        Some(BufferConstraints {
            size,
            shm: vec![wl_shm::Format::Xrgb8888, wl_shm::Format::Argb8888],
            dma: None,
        })
    }

    fn new_session(&mut self, session: Session) {
        self.note_reader(session.client());
        if let Some(session) = self.begin_share(session) {
            self.capture.sessions.push(session);
        }
    }

    fn frame(&mut self, session: &SessionRef, frame: Frame) {
        let Some(frame) = self.share_frame(session, frame) else { return };
        if let Some(ident) = session.source().user_data().get::<Ident>().map(|i| i.0.clone()) {
            self.wanted_window(&ident, frame);
            return;
        }
        let output = session.source().user_data().get::<WeakOutput>().cloned();
        match output {
            // only a real screen is captured: inside a window on another desktop that desktop does it
            Some(output) if self.can_picture(&output) && self.capture.wanted.len() < MOST_WAITING => {
                self.capture.wanted.push(Wanted { output, with_pointer: session.draw_cursor(), frame, window: None });
            }
            _ => frame.fail(CaptureFailureReason::Unknown),
        }
    }

    fn session_destroyed(&mut self, session: SessionRef) {
        self.note_reader(session.client());
        self.end_share(&session);
        self.capture.sessions.retain(|s| **s != session);
        self.capture.copy.cleanup();
    }

    /// The program dropped a request before the picture was taken.
    fn frame_aborted(&mut self, frame: FrameRef) {
        self.forget_share_frame(&frame);
        self.capture.wanted.retain(|w| w.frame != frame);
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{held_readers, reader_label, readers_text};

    #[test]
    fn our_own_screenshot_connection_is_not_named_after_the_session() {
        let ours = Some("zohara-session".to_owned());
        assert_eq!(reader_label(false, true, false, ours.clone()).as_deref(), Some("Screenshot"));
        assert_eq!(reader_label(false, false, true, ours.clone()).as_deref(), Some("Screen sharing"));
        assert_eq!(reader_label(false, false, false, Some("obs".to_owned())).as_deref(), Some("obs"));
        assert_eq!(reader_label(false, false, false, None).as_deref(), Some("Program"));
        assert_eq!(reader_label(true, false, false, ours), None);
    }

    #[test]
    fn a_short_reading_stays_listed_for_the_hold() {
        let start = Instant::now();
        let mut recent = Vec::new();
        let grim = ["grim".to_owned()];
        assert_eq!(held_readers(&mut recent, &grim, start), grim);
        assert_eq!(held_readers(&mut recent, &[], start + Duration::from_millis(1900)), grim);
        assert!(held_readers(&mut recent, &[], start + Duration::from_secs(2)).is_empty());
        // ever new names do not grow the list
        let many: Vec<String> = (0..40).map(|i| format!("P{i}")).collect();
        assert_eq!(held_readers(&mut recent, &many, start).len(), 16);
    }

    #[test]
    fn the_reader_file_is_one_clean_name_a_line() {
        let names = ["Firefox".to_owned(), "a\"b;c".to_owned(), "Firefox".to_owned(), "\"\"".to_owned()];
        assert_eq!(readers_text(&names), "Firefox\na b c\nProgram\n");
        assert_eq!(readers_text(&[]), "");
    }

    #[test]
    fn the_reader_file_is_bounded() {
        let many: Vec<String> = (0..40).map(|i| format!("P{i}")).collect();
        assert_eq!(readers_text(&many).lines().count(), 16);
        let long = vec!["x".repeat(300)];
        assert_eq!(readers_text(&long).trim_end().chars().count(), 40);
    }
}
