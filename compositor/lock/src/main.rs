// The Wayland part follows the session_lock example of smithay-client-toolkit (MIT, (c) 2018 Victor Berger and others).
//! zohara-lock: Zohara's lock screen (`ext-session-lock`). It covers every screen, takes the password and asks the
//! system's login service (PAM, service `zohara-lock`) whether it is right. It has no other way out: if it dies, the
//! compositor keeps the screens locked and starts it again.

mod draw;
mod entry;
mod keyboard;
mod user;

use std::{process::ExitCode, time::Duration};

use ab_glyph::FontVec;
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    output::{OutputHandler, OutputState},
    reexports::{
        calloop::{
            EventLoop, LoopHandle,
            channel::{Event, Sender, channel},
            timer::{TimeoutAction, Timer},
        },
        calloop_wayland_source::WaylandSource,
        client::{
            Connection, QueueHandle,
            globals::registry_queue_init,
            protocol::{wl_keyboard, wl_output, wl_seat, wl_shm, wl_surface},
        },
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{Capability, SeatHandler, SeatState},
    session_lock::{SessionLock, SessionLockHandler, SessionLockState, SessionLockSurface, SessionLockSurfaceConfigure},
    shm::{Shm, ShmHandler, slot::SlotPool},
};

use xkbcommon::xkb::Keysym;

use entry::{Entry, Key};
use keyboard::{Keyboard, Keys, Pressed};

/// The PAM service whose file says how a password is checked.
const SERVICE: &str = "zohara-lock";
const SERVICE_FILES: [&str; 2] = ["/etc/pam.d/zohara-lock", "/usr/lib/pam.d/zohara-lock"];

/// One screen's lock surface.
struct Screen {
    output: wl_output::WlOutput,
    surface: SessionLockSurface,
    /// In points; nothing is drawn before the compositor has said it.
    size: Option<(u32, u32)>,
    scale: i32,
}

struct App {
    handle: LoopHandle<'static, App>,
    conn: Connection,
    registry: RegistryState,
    compositor: CompositorState,
    outputs: OutputState,
    seats: SeatState,
    shm: Shm,
    pool: SlotPool,
    lock_state: SessionLockState,
    lock: Option<SessionLock>,
    screens: Vec<Screen>,
    keyboards: Vec<(wl_seat::WlSeat, wl_keyboard::WlKeyboard)>,
    keyboard: Keyboard,
    entry: Entry,
    login: String,
    name: String,
    font: Option<FontVec>,
    answers: Sender<Result<(), String>>,
    drawn_minute: Option<u8>,
    stale: bool,
    /// The password was right before the compositor had said "locked": unlock as soon as it does.
    accepted: bool,
    /// Set when the program is to end, with its exit code.
    end: Option<u8>,
}

impl App {
    fn add_screen(&mut self, output: wl_output::WlOutput, qh: &QueueHandle<Self>) {
        let Some(lock) = &self.lock else { return };
        if self.screens.iter().any(|s| s.output == output) {
            return;
        }
        let scale = self.outputs.info(&output).map_or(1, |i| i.scale_factor);
        let surface = lock.create_lock_surface(self.compositor.create_surface(qh), &output, qh);
        self.screens.push(Screen { output, surface, size: None, scale });
    }

    fn draw(&mut self, which: usize) {
        let time = zohara_lock_sys::local_time();
        let Some(screen) = self.screens.get(which) else { return };
        let Some((w, h)) = screen.size else { return };
        let scale = screen.scale.clamp(1, 8);
        let (Ok(w), Ok(h)) = (i32::try_from(w), i32::try_from(h)) else { return };
        let (Some(width), Some(height)) = (w.checked_mul(scale), h.checked_mul(scale)) else { return };
        let (buffer, pixels) = match self.pool.create_buffer(width, height, width.saturating_mul(4), wl_shm::Format::Argb8888) {
            Ok(made) => made,
            Err(e) => {
                eprintln!("zohara-lock: could not make a picture: {e}");
                return;
            }
        };
        let show = draw::Show {
            time: time.map(|t| (t.hour, t.minute)),
            date: time.map(|t| (t.weekday, t.day, t.month)),
            name: &self.name,
            characters: self.entry.characters(),
            status: &self.entry.status,
            caps_lock: self.keyboard.caps_lock,
        };
        draw::screen(pixels, width, height, scale as f32, self.font.as_ref(), &show);
        let surface = screen.surface.wl_surface();
        surface.set_buffer_scale(scale);
        if let Err(e) = buffer.attach_to(surface) {
            eprintln!("zohara-lock: could not show the picture: {e}");
            return;
        }
        surface.damage_buffer(0, 0, width, height);
        surface.commit();
        self.drawn_minute = time.map(|t| t.minute);
    }

    /// Every screen is drawn again at the end of this round, once however many things changed.
    fn draw_all(&mut self) {
        self.stale = true;
    }

    fn draw_stale(&mut self) {
        if std::mem::take(&mut self.stale) {
            for i in 0..self.screens.len() {
                self.draw(i);
            }
        }
    }

    fn press(&mut self, pressed: &Pressed) {
        let ctrl = pressed.ctrl;
        let key = match pressed.sym {
            Keysym::Return | Keysym::KP_Enter => Key::Enter,
            Keysym::BackSpace if ctrl => Key::Clear,
            Keysym::BackSpace => Key::Backspace,
            Keysym::Escape => Key::Clear,
            Keysym::u | Keysym::U if ctrl => Key::Clear,
            _ if ctrl || pressed.logo || pressed.text.is_empty() => return,
            _ => Key::Text(&pressed.text),
        };
        if let Some(password) = self.entry.key(key) {
            let (answers, login) = (self.answers.clone(), self.login.clone());
            // the check can take seconds, so the screen must stay alive meanwhile
            let started = std::thread::Builder::new().name("check".into()).spawn(move || {
                let result = zohara_lock_sys::check_password(SERVICE, &login, password.bytes()).map_err(|refused| {
                    // what the system wants said matters more ("locked for 10 minutes")
                    refused.said.last().cloned().unwrap_or_else(|| "That password is not right".to_string())
                });
                let _ = answers.send(result);
            });
            if let Err(e) = started {
                self.entry.answer(Err(format!("Could not check the password: {e}")));
            }
        }
        self.draw_all();
    }

    fn answered(&mut self, result: Result<(), String>) {
        if self.entry.answer(result) {
            self.accepted = true;
            self.unlock_when_possible();
        }
        self.draw_all();
    }

    /// Unlocking is only possible once the compositor has said "locked"; before that the request would be dropped and
    /// leaving would leave the screen locked.
    fn unlock_when_possible(&mut self) {
        if !self.accepted || !self.lock.as_ref().is_some_and(SessionLock::is_locked) {
            return;
        }
        if let Some(lock) = self.lock.take() {
            lock.unlock();
            // the compositor must have heard it before we go
            match self.conn.roundtrip() {
                Ok(_) => self.end = Some(0),
                Err(e) => {
                    eprintln!("zohara-lock: {e}");
                    self.end = Some(1);
                }
            }
        }
    }
}

impl SessionLockHandler for App {
    fn locked(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {
        self.unlock_when_possible();
    }

    fn finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {
        eprintln!("zohara-lock: the screen could not be locked (is it locked already?)");
        self.end = Some(1);
    }

    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: SessionLockSurface, configure: SessionLockSurfaceConfigure, _: u32) {
        let Some(i) = self.screens.iter().position(|s| s.surface.wl_surface() == surface.wl_surface()) else { return };
        self.screens[i].size = Some(configure.new_size);
        self.draw(i);
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}

    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, capability: Capability) {
        if capability != Capability::Keyboard || self.keyboards.iter().any(|(s, _)| *s == seat) {
            return;
        }
        let keyboard = seat.get_keyboard(qh, Keys);
        self.keyboards.push((seat, keyboard));
    }

    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: wl_seat::WlSeat, capability: Capability) {
        if capability == Capability::Keyboard {
            self.keyboards.retain(|(s, keyboard)| {
                if *s == seat {
                    keyboard.release();
                }
                *s != seat
            });
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, factor: i32) {
        if let Some(i) = self.screens.iter().position(|s| s.surface.wl_surface() == surface) {
            self.screens[i].scale = factor;
            self.draw(i);
        }
    }

    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.add_screen(output, qh);
    }

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.screens.retain(|s| s.output != output);
    }
}

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

impl ShmHandler for App {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

smithay_client_toolkit::delegate_registry!(App);
smithay_client_toolkit::delegate_dispatch2!(App);

fn run() -> Result<u8, String> {
    // before any key is read
    if !zohara_lock_sys::keep_memory_private() {
        eprintln!("zohara-lock: could not keep this program's memory private");
    }
    // Locking with no way to check a password would lock the person out, so that is looked at first.
    if !SERVICE_FILES.iter().any(|f| std::path::Path::new(f).is_file()) {
        return Err(format!("{} is missing: no password could be checked, so the screen is not locked", SERVICE_FILES[0]));
    }
    let user = user::current().ok_or("could not tell whose session this is, so the screen is not locked")?;

    let conn = Connection::connect_to_env().map_err(|e| format!("no compositor: {e}"))?;
    let (globals, queue) = registry_queue_init::<App>(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let mut event_loop: EventLoop<'static, App> = EventLoop::try_new().map_err(|e| e.to_string())?;
    let (answers, heard) = channel();
    let shm = Shm::bind(&globals, &qh).map_err(|e| e.to_string())?;
    let pool = SlotPool::new(1280 * 800 * 4, &shm).map_err(|e| e.to_string())?;
    let mut app = App {
        handle: event_loop.handle(),
        conn: conn.clone(),
        registry: RegistryState::new(&globals),
        compositor: CompositorState::bind(&globals, &qh).map_err(|e| e.to_string())?,
        outputs: OutputState::new(&globals, &qh),
        seats: SeatState::new(&globals, &qh),
        shm,
        pool,
        lock_state: SessionLockState::new(&globals, &qh),
        lock: None,
        screens: Vec::new(),
        keyboards: Vec::new(),
        keyboard: Keyboard::new(),
        entry: Entry::new(),
        login: user.login,
        name: user.shown,
        font: draw::load_font(),
        answers,
        drawn_minute: None,
        stale: false,
        accepted: false,
        end: None,
    };
    app.lock = Some(app.lock_state.lock(&qh).map_err(|_| "this compositor cannot lock the screen")?);
    // screens already there; later ones arrive through `new_output`
    let present: Vec<_> = app.outputs.outputs().collect();
    for output in present {
        app.add_screen(output, &qh);
    }

    event_loop
        .handle()
        .insert_source(heard, |event, (), app| {
            if let Event::Msg(result) = event {
                app.answered(result);
            }
        })
        .map_err(|e| e.to_string())?;
    // the clock
    event_loop
        .handle()
        .insert_source(Timer::from_duration(Duration::from_secs(1)), |_, (), app| {
            if zohara_lock_sys::local_time().map(|t| t.minute) != app.drawn_minute {
                app.draw_all();
            }
            TimeoutAction::ToDuration(Duration::from_secs(1))
        })
        .map_err(|e| e.to_string())?;
    WaylandSource::new(conn, queue).insert(event_loop.handle()).map_err(|e| e.to_string())?;

    loop {
        event_loop.dispatch(None, &mut app).map_err(|e| e.to_string())?;
        app.draw_stale();
        if let Some(code) = app.end {
            return Ok(code);
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("zohara-lock: {e}");
            ExitCode::from(2)
        }
    }
}
