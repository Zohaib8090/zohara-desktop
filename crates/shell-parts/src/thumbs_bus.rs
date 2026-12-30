//! The pictures of the windows for the taskbar's thumbnails, made by the compositor through `ext-image-copy-capture` with
//! foreign toplevel sources. The compositor offers those to the shell alone (`compositor/src/session/capture.rs`), so
//! this connection is the only one that can have them. The thread has its own connection: a window's picture is read from
//! a shared memory file of its own, and nothing is copied while no card is open (`watch` and `stop`).
//!
//! The thread is told which windows the bar shows (`watch`); it finds each one's toplevel by program and title (`pair` in
//! `shell-model`), and makes a picture of it once a second for as long as it is watched. Pictures and capture identifiers
//! are published in `Shared`, which the bar reads on the GTK thread.

use std::{
    collections::HashMap,
    fs::File,
    os::{
        fd::{AsFd, OwnedFd},
        unix::fs::FileExt,
    },
    os::unix::net::UnixStream,
    rc::Rc,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{MemfdFlags, ftruncate, memfd_create},
};
use shell_model::thumbs::{self as model, Listed};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_buffer::WlBuffer, wl_registry, wl_shm, wl_shm_pool::WlShmPool},
};
use wayland_protocols::ext::{
    foreign_toplevel_list::v1::client::{
        ext_foreign_toplevel_handle_v1::{self, ExtForeignToplevelHandleV1},
        ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
    },
    image_capture_source::v1::client::{
        ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1,
        ext_image_capture_source_v1::ExtImageCaptureSourceV1,
    },
    image_copy_capture::v1::client::{
        ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1},
        ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
        ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
    },
};

/// Longest title or program name taken from a program: the rest is cut (it is text the program chose).
const MOST_TEXT: usize = 256;

/// Most pictures asked for at once; the others follow in the next rounds.
const MOST_ASKED: usize = 4;

/// One window's picture: opaque BGRA, rows top first.
pub struct Picture {
    pub width: i32,
    pub height: i32,
    pub bgra: Vec<u8>,
}

#[derive(Default)]
struct Shared {
    /// The newest picture of each window of the bar, by its id.
    pictures: HashMap<String, Arc<Picture>>,
    /// The capture identifier of each window of the bar, by its id (what the peek names).
    identifiers: HashMap<String, String>,
}

enum Command {
    Watch(Vec<Listed>),
    Stop,
}

/// The shell's end of the thumbnails: the thread is asked what to watch, and the pictures are read here.
pub struct ThumbBus {
    tx: Sender<Command>,
    shared: Arc<Mutex<Shared>>,
}

impl ThumbBus {
    /// Starts the thread. None when there is no compositor, or it does not offer the capture protocols.
    pub fn start() -> Option<Rc<ThumbBus>> {
        // the compositor's own connection for pictures, not WAYLAND_DISPLAY: only it may ask for them (`guard.rs`)
        let connection = Connection::from_socket(UnixStream::from(crate::guard::take_picture_connection()?)).ok()?;
        let (globals, mut queue) = registry_queue_init::<Capturer>(&connection).ok()?;
        let qh = queue.handle();
        let list: ExtForeignToplevelListV1 = globals.bind(&qh, 1..=1, ()).ok()?;
        let sources: ExtForeignToplevelImageCaptureSourceManagerV1 = globals.bind(&qh, 1..=1, ()).ok()?;
        let copy: ExtImageCopyCaptureManagerV1 = globals.bind(&qh, 1..=1, ()).ok()?;
        let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ()).ok()?;
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let mut capturer = Capturer {
            shared: Arc::clone(&shared),
            toplevels: HashMap::new(),
            sessions: HashMap::new(),
            watched: Vec::new(),
            pairs: Vec::new(),
            last: HashMap::new(),
            dirty: false,
            sources,
            copy,
            shm,
            qh: qh.clone(),
            started: Instant::now(),
            _list: list,
        };
        // the list of toplevels comes in before anything is asked of it
        queue.roundtrip(&mut capturer).ok()?;
        thread::Builder::new()
            .name("zohara-thumbs".into())
            .spawn(move || run(connection, queue, capturer, rx))
            .ok()?;
        Some(Rc::new(ThumbBus { tx, shared }))
    }

    /// Watches these windows of the bar, and makes their pictures once a second. Replaces what was watched.
    pub fn watch(&self, windows: Vec<Listed>) {
        let _ = self.tx.send(Command::Watch(windows));
    }

    /// Stops making pictures: the sessions go, and nothing is copied again until `watch`.
    pub fn stop(&self) {
        let _ = self.tx.send(Command::Stop);
    }

    /// The newest picture of a window of the bar, if one was made.
    pub fn picture(&self, window: &str) -> Option<Arc<Picture>> {
        self.shared.lock().ok()?.pictures.get(window).cloned()
    }

    /// The capture identifier of a window of the bar, if it has one (the compositor's name for its toplevel).
    pub fn identifier(&self, window: &str) -> Option<String> {
        self.shared.lock().ok()?.identifiers.get(window).cloned()
    }
}

/// The thread: events are read as they come, and the pictures due are asked for at most every 200 ms.
fn run(connection: Connection, mut queue: wayland_client::EventQueue<Capturer>, mut capturer: Capturer, rx: Receiver<Command>) {
    loop {
        if queue.dispatch_pending(&mut capturer).is_err() || connection.flush().is_err() {
            break;
        }
        if let Some(guard) = queue.prepare_read() {
            let fd = guard.connection_fd();
            let mut fds = [PollFd::new(&fd, PollFlags::IN)];
            let wait = Timespec { tv_sec: 0, tv_nsec: 200_000_000 };
            if poll(&mut fds, Some(&wait)).is_ok_and(|n| n > 0) && guard.read().is_err() {
                break;
            }
        }
        if queue.dispatch_pending(&mut capturer).is_err() {
            break;
        }
        while let Ok(command) = rx.try_recv() {
            match command {
                Command::Watch(windows) => {
                    capturer.watched = windows;
                    capturer.dirty = true;
                }
                Command::Stop => {
                    capturer.watched.clear();
                    capturer.dirty = true;
                }
            }
        }
        capturer.tick(Instant::now());
        if Arc::strong_count(&capturer.shared) == 1 {
            // the bar is gone: nothing left to make pictures for
            break;
        }
    }
}

/// A toplevel the compositor lists, as far as it has said so.
struct Toplevel {
    handle: ExtForeignToplevelHandleV1,
    identifier: String,
    app_id: String,
    title: String,
    done: bool,
}

/// One capture session of a window: its source, the buffer its pictures are written to, and whether a picture is asked for.
struct Session {
    session: ExtImageCopyCaptureSessionV1,
    source: ExtImageCaptureSourceV1,
    formats: Vec<wl_shm::Format>,
    size: Option<(i32, i32)>,
    buffer: Option<Buffer>,
    asked: Option<ExtImageCopyCaptureFrameV1>,
}

/// The shared memory a picture is written to, read back through its file.
struct Buffer {
    file: File,
    pool: WlShmPool,
    buffer: WlBuffer,
    width: i32,
    height: i32,
    stride: usize,
}

struct Capturer {
    shared: Arc<Mutex<Shared>>,
    /// The toplevels, by the number each handle was given when it was announced.
    toplevels: HashMap<u32, Toplevel>,
    /// The sessions, by the identifier of their window.
    sessions: HashMap<String, Session>,
    watched: Vec<Listed>,
    /// Each watched window's id and the identifier of its toplevel.
    pairs: Vec<(String, String)>,
    last: HashMap<String, Duration>,
    dirty: bool,
    /// kept alive: the compositor's list of toplevels is sent to it
    _list: ExtForeignToplevelListV1,
    sources: ExtForeignToplevelImageCaptureSourceManagerV1,
    copy: ExtImageCopyCaptureManagerV1,
    shm: wl_shm::WlShm,
    qh: QueueHandle<Capturer>,
    started: Instant,
}

impl Capturer {
    /// Makes the pieces the watched windows need, and asks for a picture of each one that is due.
    fn tick(&mut self, now: Instant) {
        let elapsed = now.saturating_duration_since(self.started);
        if self.dirty {
            self.dirty = false;
            self.repair();
        }
        let identifiers: Vec<String> = self.pairs.iter().map(|(_, i)| i.clone()).collect();
        let mut asked = 0;
        for identifier in identifiers {
            if !self.sessions.contains_key(&identifier) {
                self.open(&identifier);
                continue;
            }
            let last = self.last.get(&identifier).copied();
            let ready = self.sessions.get(&identifier).is_some_and(|s| s.buffer.is_some() && s.asked.is_none());
            if ready && asked < MOST_ASKED && model::due(last, elapsed) {
                asked += 1;
                self.ask(&identifier, elapsed);
            }
        }
    }

    /// Pairs the watched windows with the toplevels that are complete, and lets go of what is no longer watched.
    fn repair(&mut self) {
        let toplevels: Vec<(String, Listed)> = self
            .toplevels
            .values()
            .filter(|t| t.done)
            .map(|t| (t.identifier.clone(), Listed { id: String::new(), app_id: t.app_id.clone(), title: t.title.clone() }))
            .collect();
        self.pairs = model::pair(&self.watched, &toplevels);
        let kept: Vec<String> = self.pairs.iter().map(|(_, i)| i.clone()).collect();
        let gone: Vec<String> = self.sessions.keys().filter(|k| !kept.contains(k)).cloned().collect();
        for identifier in gone {
            self.close(&identifier);
        }
        if let Ok(mut shared) = self.shared.lock() {
            shared.identifiers = self.pairs.iter().map(|(w, i)| (w.clone(), i.clone())).collect();
            // a picture is not kept past its card: its window may be kept out of captures by the next opening
            shared.pictures.retain(|w, _| self.pairs.iter().any(|(p, _)| p == w));
        }
    }

    /// Starts a session for the toplevel with this identifier.
    fn open(&mut self, identifier: &str) {
        let Some(handle) = self.toplevels.values().find(|t| t.done && t.identifier == identifier).map(|t| t.handle.clone()) else { return };
        let source = self.sources.create_source(&handle, &self.qh, ());
        let session = self.copy.create_session(&source, Options::empty(), &self.qh, identifier.to_owned());
        self.sessions.insert(identifier.to_owned(), Session { session, source, formats: Vec::new(), size: None, buffer: None, asked: None });
    }

    /// Asks for one picture of a window. The picture comes back as an event.
    fn ask(&mut self, identifier: &str, elapsed: Duration) {
        let Some(session) = self.sessions.get_mut(identifier) else { return };
        let Some(buffer) = session.buffer.as_ref() else { return };
        let frame = session.session.create_frame(&self.qh, identifier.to_owned());
        frame.attach_buffer(&buffer.buffer);
        frame.damage_buffer(0, 0, buffer.width, buffer.height);
        frame.capture();
        session.asked = Some(frame);
        self.last.insert(identifier.to_owned(), elapsed);
    }

    /// Drops a session: its picture is not wanted, or the size changed and a new one is made.
    fn close(&mut self, identifier: &str) {
        if let Some(session) = self.sessions.remove(identifier) {
            if let Some(frame) = session.asked {
                frame.destroy();
            }
            session.session.destroy();
            session.source.destroy();
            if let Some(buffer) = session.buffer {
                buffer.buffer.destroy();
                buffer.pool.destroy();
            }
        }
        self.last.remove(identifier);
        // the pictures of the windows this session was for go too
        let windows: Vec<String> = self.pairs.iter().filter(|(_, i)| i == identifier).map(|(w, _)| w.clone()).collect();
        if let Ok(mut shared) = self.shared.lock() {
            shared.pictures.retain(|w, _| !windows.contains(w));
        }
    }

    /// Makes the buffer for a session whose size and format are known.
    fn make_buffer(&self, width: i32, height: i32, format: wl_shm::Format) -> Option<Buffer> {
        let stride = usize::try_from(width).ok()?.checked_mul(4)?;
        let len = stride.checked_mul(usize::try_from(height).ok()?)?;
        let fd: OwnedFd = memfd_create(c"zohara-thumbnail", MemfdFlags::CLOEXEC).ok()?;
        ftruncate(&fd, u64::try_from(len).ok()?).ok()?;
        let pool = self.shm.create_pool(fd.as_fd(), i32::try_from(len).ok()?, &self.qh, ());
        let buffer = pool.create_buffer(0, width, height, i32::try_from(stride).ok()?, format, &self.qh, ());
        Some(Buffer { file: File::from(fd), pool, buffer, width, height, stride })
    }

    /// A picture came back: it is read from the buffer and published for the window it was asked for.
    fn ready(&mut self, identifier: &str) {
        let Some(session) = self.sessions.get_mut(identifier) else { return };
        if let Some(frame) = session.asked.take() {
            frame.destroy();
        }
        let Some(buffer) = session.buffer.as_ref() else { return };
        let mut bytes = vec![0u8; buffer.stride * usize::try_from(buffer.height).unwrap_or(0)];
        if buffer.file.read_exact_at(&mut bytes, 0).is_err() {
            return;
        }
        let Some(full) = model::opaque_bgra(&bytes, buffer.width, buffer.height, buffer.stride) else { return };
        // made the size the card shows it, here and not on the bar's thread
        let (width, height) = model::fit(buffer.width, buffer.height);
        let Some(bgra) = model::shrink(&full, buffer.width, buffer.height, width, height) else { return };
        let picture = Arc::new(Picture { width, height, bgra });
        let windows: Vec<String> = self.pairs.iter().filter(|(_, i)| i == identifier).map(|(w, _)| w.clone()).collect();
        if let Ok(mut shared) = self.shared.lock() {
            for window in windows {
                shared.pictures.insert(window, Arc::clone(&picture));
            }
        }
    }

    /// The session's constraints are all in: the buffer is made.
    fn constraints_done(&mut self, identifier: &str) {
        let Some(session) = self.sessions.get_mut(identifier) else { return };
        let Some((width, height)) = session.size else { return };
        let format = if session.formats.contains(&wl_shm::Format::Xrgb8888) {
            wl_shm::Format::Xrgb8888
        } else if session.formats.contains(&wl_shm::Format::Argb8888) {
            wl_shm::Format::Argb8888
        } else {
            return;
        };
        if session.buffer.as_ref().is_some_and(|b| (b.width, b.height) == (width, height)) {
            return;
        }
        let made = self.make_buffer(width, height, format);
        if let Some(session) = self.sessions.get_mut(identifier) {
            session.buffer = made;
        }
    }
}

/// Keeps a title or program name to a sane length; the compositor's text is not trusted.
fn bounded(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(MOST_TEXT).collect()
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Capturer {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<ExtForeignToplevelListV1, ()> for Capturer {
    fn event(state: &mut Self, _: &ExtForeignToplevelListV1, event: ext_foreign_toplevel_list_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } = event {
            if let Some(number) = toplevel.data::<u32>().copied() {
                let placed = Toplevel { handle: toplevel, identifier: String::new(), app_id: String::new(), title: String::new(), done: false };
                state.toplevels.insert(number, placed);
            }
        }
    }

    wayland_client::event_created_child!(Capturer, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, next_number()),
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, u32> for Capturer {
    fn event(state: &mut Self, _: &ExtForeignToplevelHandleV1, event: ext_foreign_toplevel_handle_v1::Event, number: &u32, _: &Connection, _: &QueueHandle<Self>) {
        use ext_foreign_toplevel_handle_v1::Event as E;
        match event {
            E::Identifier { identifier } => {
                if let Some(t) = state.toplevels.get_mut(number) {
                    t.identifier = bounded(&identifier);
                }
            }
            E::Title { title } => {
                if let Some(t) = state.toplevels.get_mut(number) {
                    t.title = bounded(&title);
                }
            }
            E::AppId { app_id } => {
                if let Some(t) = state.toplevels.get_mut(number) {
                    t.app_id = bounded(&app_id);
                }
            }
            E::Done => {
                if let Some(t) = state.toplevels.get_mut(number) {
                    t.done = !t.identifier.is_empty();
                }
                state.dirty = true;
            }
            E::Closed => {
                if let Some(t) = state.toplevels.remove(number) {
                    let gone = t.identifier.clone();
                    t.handle.destroy();
                    state.close(&gone);
                }
                state.dirty = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, String> for Capturer {
    fn event(state: &mut Self, _: &ExtImageCopyCaptureSessionV1, event: ext_image_copy_capture_session_v1::Event, identifier: &String, _: &Connection, _: &QueueHandle<Self>) {
        use ext_image_copy_capture_session_v1::Event as E;
        match event {
            E::BufferSize { width, height } => {
                if let Some(s) = state.sessions.get_mut(identifier) {
                    s.size = Some((i32::try_from(width).unwrap_or(0), i32::try_from(height).unwrap_or(0)));
                }
            }
            E::ShmFormat { format } => {
                if let (Some(s), WEnum::Value(format)) = (state.sessions.get_mut(identifier), format) {
                    s.formats.push(format);
                }
            }
            E::Done => state.constraints_done(identifier),
            E::Stopped => state.close(identifier),
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, String> for Capturer {
    fn event(state: &mut Self, _: &ExtImageCopyCaptureFrameV1, event: ext_image_copy_capture_frame_v1::Event, identifier: &String, _: &Connection, _: &QueueHandle<Self>) {
        use ext_image_copy_capture_frame_v1::{Event as E, FailureReason};
        match event {
            E::Ready => state.ready(identifier),
            // a picture refused (the window is minimised, or the screen is locked) keeps the session, and the last picture
            // stays on the card; only a change of the window's size makes a new session needed
            E::Failed { reason } => {
                if reason == WEnum::Value(FailureReason::BufferConstraints) {
                    state.close(identifier);
                } else if let Some(session) = state.sessions.get_mut(identifier) {
                    if let Some(frame) = session.asked.take() {
                        frame.destroy();
                    }
                }
            }
            _ => {}
        }
    }
}

wayland_client::delegate_noop!(Capturer: ExtForeignToplevelImageCaptureSourceManagerV1);
wayland_client::delegate_noop!(Capturer: ExtImageCopyCaptureManagerV1);
wayland_client::delegate_noop!(Capturer: ExtImageCaptureSourceV1);
wayland_client::delegate_noop!(Capturer: ignore wl_shm::WlShm);
wayland_client::delegate_noop!(Capturer: ignore WlShmPool);
wayland_client::delegate_noop!(Capturer: ignore WlBuffer);

/// The number a new toplevel handle is given when it is announced.
fn next_number() -> u32 {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}
