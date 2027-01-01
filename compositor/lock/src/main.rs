// The Wayland part follows the session_lock example of smithay-client-toolkit (MIT, (c) 2018 Victor Berger and others).
//! zohara-lock: Zohara's lock screen (`ext-session-lock`). It covers every screen, takes the password and asks the
//! system's login service (PAM, service `zohara-lock`) whether it is right. It has no other way out: if it dies, the
//! compositor keeps the screens locked and starts it again.

// The desktop's picture reader and what the compositor tells us, shared as files with the compositor.
#[path = "../../src/session/picture.rs"]
#[allow(dead_code)]
mod picture;
#[path = "../../src/session/lock_settings.rs"]
#[allow(dead_code)]
mod lock_settings;

// The shell's key grid and notes format, shared as files: the shell-model crate is not in this workspace (its manifest
// inherits the shell's workspace). Only the parts this program uses are called.
#[path = "../../../crates/shell-model/src/osk.rs"]
#[allow(dead_code)]
mod osk;
#[path = "../../../crates/shell-model/src/lock_notes.rs"]
#[allow(dead_code)]
mod lock_notes;

mod background;
mod draw;
mod entry;
mod keyboard;
mod keys;
mod layout;
mod media;
mod notes;
mod pointing;
mod power;
mod reveal;
mod session;
mod status;
mod switch;
mod user;

use std::{
    path::PathBuf,
    process::ExitCode,
    sync::mpsc::SyncSender,
    time::{Duration, Instant, SystemTime},
};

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
            protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface, wl_touch},
        },
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{Capability, SeatHandler, SeatState},
    session_lock::{SessionLock, SessionLockHandler, SessionLockState, SessionLockSurface, SessionLockSurfaceConfigure},
    shm::{Shm, ShmHandler, slot::SlotPool},
};

use xkbcommon::xkb::Keysym;

use smithay_client_toolkit::reexports::client::protocol::wl_surface::WlSurface;

use entry::{Entry, Key};
use keyboard::{Keyboard, Keys, Pressed};
use keys::{Act, Board};
use layout::{Extras, Layout, Target};
use lock_settings::{LockSettings, Media};
use media::{Control, Playing};
use picture::Picture;
use status::Device;
use pointing::{Pointer, Pointers, Touches};
use power::{Menu, Outcome, Power};
use lock_notes::Shown;
use osk::Page;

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
    touches: Vec<(wl_seat::WlSeat, wl_touch::WlTouch)>,
    pointers: Vec<(wl_seat::WlSeat, wl_pointer::WlPointer)>,
    /// Where the pointer is, when it is on a screen.
    pointer: Option<Pointer>,
    keyboard: Keyboard,
    /// The on-screen keyboard: shown or not, and its page and Shift.
    keys_shown: bool,
    /// The computer has more than one person: the switch user button is there.
    several: bool,
    board: Board,
    power: Power,
    entry: Entry,
    /// The eye of the password field: held, it shows the characters.
    reveal: reveal::Reveal,
    /// The notes the shell writes, as last read, and where they are.
    notes: Shown,
    notes_path: Option<PathBuf>,
    /// What the compositor said of the lock screen, as we started.
    settings: LockSettings,
    /// The softened wallpaper once it is read, and it stretched for each size of screen.
    wallpaper: Option<Picture>,
    stretched: Vec<((i32, i32), Vec<u8>)>,
    /// Battery and network, as last read.
    device: Device,
    /// The player the buttons work, and where presses go.
    playing: Option<Playing>,
    player: Option<SyncSender<Control>>,
    /// Since when the field shakes.
    shaking: Option<Instant>,
    login: String,
    name: String,
    home: String,
    /// The person's picture once it is read (`background::watch_face`).
    face: Option<Vec<u8>>,
    font: Option<FontVec>,
    answers: Sender<Result<(), String>>,
    /// Where the answer to "has the account no password?" goes (`look_at_account`).
    account: Option<Sender<bool>>,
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
        let layout = self.layout(width as f32, height as f32, scale as f32);
        self.stretch_wallpaper(width, height);
        let keyboard_layout = self.keyboard.layout();
        let several = keyboard_layout.as_ref().is_some_and(|(count, _)| *count > 1);
        let layout_name = keyboard_layout.map(|(_, name)| name).unwrap_or_default();
        let corner = status::line(&self.device, (!several && !layout_name.is_empty()).then_some(layout_name.as_str()));
        let background = self.stretched.iter().find(|(size, _)| *size == (width, height)).map(|(_, pixels)| pixels.as_slice());
        let shake = self.shaking.map_or(0.0, |since| draw::shake(since.elapsed().as_secs_f32())) * layout.s;
        // the labels are read before the picture is borrowed from the pool
        let level = self.board.level();
        let labels: Vec<(Act, String)> = layout.keys.iter().map(|(act, _)| (*act, self.key_label(*act, level))).collect();
        let label = |act: Act| labels.iter().find(|(a, _)| *a == act).map(|(_, text)| text.clone()).unwrap_or_default();
        let notes = notes::line(&self.notes);
        let question = match self.power.menu {
            Menu::Asks(choice) => Some(choice.question()),
            _ => None,
        };
        let confirm = match self.power.menu {
            Menu::Asks(choice) => choice.label(),
            _ => "",
        };
        let (buffer, pixels) = match self.pool.create_buffer(width, height, width.saturating_mul(4), wl_shm::Format::Argb8888) {
            Ok(made) => made,
            Err(e) => {
                eprintln!("zohara-lock: could not make a picture: {e}");
                return;
            }
        };
        // the password's own bytes, borrowed for this drawing only, and only while the eye holds them
        let revealed = if layout.eye.is_some() && self.reveal.held() { std::str::from_utf8(self.entry.password()).ok() } else { None };
        let show = draw::Show {
            time: time.map(|t| (t.hour, t.minute)),
            date: time.map(|t| (t.weekday, t.day, t.month)),
            name: &self.name,
            face: self.face.as_deref(),
            characters: self.entry.characters(),
            revealed,
            status: &self.entry.status,
            no_password: self.entry.no_password,
            caps_lock: self.keyboard.caps_lock,
            layout: &layout,
            label: &label,
            shift: self.board.shift,
            altgr: self.board.altgr,
            notes: notes.as_deref(),
            question,
            confirm,
            background,
            shake,
            corner: &corner,
            layout_name: &layout_name,
            message: &self.settings.message,
            playing: self.playing.as_ref(),
        };
        draw::screen(pixels, width, height, self.font.as_ref(), &show);
        let Some(screen) = self.screens.get(which) else { return };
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

    fn layout(&self, width: f32, height: f32, scale: f32) -> Layout {
        let extras = Extras {
            altgr: self.keyboard.keymap().is_some_and(|map| keys::third_level(&map, self.keyboard.typing().layout)),
            layouts: self.keyboard.layout().is_some_and(|(count, _)| count > 1),
            message: !self.settings.message.is_empty(),
            media: self.playing.is_some(),
            title: self.playing.as_ref().is_some_and(|p| !p.title.is_empty()),
            reveal: self.settings.reveal && self.entry.characters() > 0,
            switch: self.several,
        };
        Layout::new(width, height, scale, self.keys_shown.then_some(self.board.page), &self.power, extras)
    }

    /// The wallpaper in this size is made once and kept: every key typed draws the screen again.
    fn stretch_wallpaper(&mut self, width: i32, height: i32) {
        let Some(small) = self.wallpaper.as_ref() else { return };
        if self.stretched.iter().any(|(size, _)| *size == (width, height)) {
            return;
        }
        // sizes of screens that are gone are not kept for ever
        if self.stretched.len() >= self.screens.len().max(1) {
            self.stretched.clear();
        }
        let (Ok(w), Ok(h)) = (usize::try_from(width), usize::try_from(height)) else { return };
        self.stretched.push(((width, height), background::stretch(small, w, h)));
    }

    /// The field shakes: drawn again and again until it is back.
    fn shake(&mut self) {
        if !self.settings.animations || self.shaking.replace(Instant::now()).is_some() {
            return;
        }
        let added = self.handle.insert_source(Timer::immediate(), |_, (), app| {
            app.draw_all();
            if app.shaking.is_some_and(|since| since.elapsed().as_secs_f32() < draw::SHAKE) {
                TimeoutAction::ToDuration(Duration::from_millis(16))
            } else {
                app.shaking = None;
                TimeoutAction::Drop
            }
        });
        if added.is_err() {
            self.shaking = None;
        }
    }

    /// What a key says on its face: the layout's letter, or a word.
    fn key_label(&self, act: Act, level: keys::Level) -> String {
        let word = match act {
            Act::Char(code) => {
                let text = self.keyboard.keymap().map(|map| keys::text(&map, code, level, self.keyboard.typing())).unwrap_or_default();
                return if text.is_empty() { "?".into() } else { text };
            }
            Act::Backspace => "Back",
            Act::Enter => "Enter",
            Act::Space => "Space",
            Act::Shift => "Shift",
            Act::AltGr => "AltGr",
            Act::Page(Page::Letters) => "ABC",
            Act::Page(Page::Symbols) => "123",
            Act::Hide => "Hide",
        };
        word.to_owned()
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
        // Alt+F8: the characters shown or hidden, for the keyboard; Escape also hides them
        if pressed.alt && pressed.sym == Keysym::F8 {
            if self.settings.reveal && self.entry.characters() > 0 && self.reveal.toggle(SystemTime::now()) {
                self.draw_all();
            }
            return;
        }
        if pressed.sym == Keysym::Escape && self.reveal.hide() {
            self.draw_all();
        }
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
        self.send(key);
    }

    /// A key of the password entry. Enter sends the password to be checked.
    fn send(&mut self, key: Key<'_>) {
        // Enter sends the password: the characters go back to dots, and so do they when the field empties
        if matches!(key, Key::Enter) {
            self.reveal.hide();
        }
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
        if self.entry.characters() == 0 {
            self.reveal.hide();
        }
        self.draw_all();
    }

    /// A key of the on-screen keyboard. Its letters go into the entry; nothing about them is kept.
    fn key(&mut self, act: Act) {
        if act == Act::Hide {
            self.keys_shown = false;
            self.board = Board::default();
            return;
        }
        let Some((act, level)) = self.board.press(act) else { return };
        match act {
            Act::Char(code) => {
                let text = self.keyboard.keymap().map(|map| keys::text(&map, code, level, self.keyboard.typing())).unwrap_or_default();
                self.send(Key::Text(&text));
                keys::wipe(text);
            }
            Act::Space => self.send(Key::Text(" ")),
            Act::Backspace => self.send(Key::Backspace),
            Act::Enter => self.send(Key::Enter),
            Act::Shift | Act::AltGr | Act::Page(_) | Act::Hide => {}
        }
    }

    /// Something was pressed on screen `surface` at `x`, `y` (points). What is there acts. A finger on the password field
    /// brings the keyboard; the mouse does not.
    fn tap(&mut self, surface: &WlSurface, x: f64, y: f64, finger: bool) {
        if let Some(target) = self.target_at(surface, x, y) {
            self.act(target, finger);
        }
    }

    /// What is at a point of a screen (`surface`, `x`, `y` in points), if anything.
    fn target_at(&self, surface: &WlSurface, x: f64, y: f64) -> Option<Target> {
        let i = self.screens.iter().position(|s| s.surface.wl_surface() == surface)?;
        let (w, h) = self.screens[i].size?;
        let scale = self.screens[i].scale.clamp(1, 8) as f32;
        let layout = self.layout(w as f32 * scale, h as f32 * scale, scale);
        layout.target_at(x as f32 * scale, y as f32 * scale)
    }

    /// Everything that holds the characters open lets go: a taken back touch, or the keyboard taken away (the
    /// compositor does that when the screens go off).
    fn reveal_off(&mut self) {
        if self.reveal.hide() {
            self.draw_all();
        }
    }

    /// The eye is held down (by the mouse or a finger): the characters show until it is let go.
    fn reveal_begin(&mut self, hold: reveal::Hold) {
        if self.reveal.begin(hold, SystemTime::now()) {
            self.draw_all();
        }
    }

    fn reveal_end(&mut self, hold: reveal::Hold) {
        if self.reveal.end(hold) {
            self.draw_all();
        }
    }

    fn act(&mut self, target: Target, finger: bool) {
        match target {
            Target::Key(act) => self.key(act),
            // nothing to type: the field itself is the button
            Target::Field if self.entry.no_password && self.entry.characters() == 0 => self.send(Key::Enter),
            Target::Field => self.keys_shown |= finger,
            // held down, not clicked: see `reveal_begin` and `reveal_end`
            Target::Reveal => {}
            Target::KeyboardButton => {
                self.keys_shown = !self.keys_shown;
                if !self.keys_shown {
                    self.board = Board::default();
                }
            }
            Target::PowerButton => self.power.toggle(),
            Target::SwitchUser => switch::run(),
            // the compositor changes it, and tells us as it tells any program
            Target::NextLayout => session::next_layout(),
            // never waits: a player that hangs has its presses dropped
            Target::Media(control) => {
                if let Some(player) = &self.player {
                    let _ = player.try_send(control);
                }
            }
            Target::Choice(choice) => {
                if let Outcome::Run(choice) = self.power.pick(choice) {
                    power::run(choice);
                }
            }
            Target::Cancel => {
                self.power.answer(false);
            }
            Target::Confirm => {
                if let Outcome::Run(choice) = self.power.answer(true) {
                    power::run(choice);
                }
            }
        }
        self.draw_all();
    }

    fn pointer_moved(&mut self, surface: Option<WlSurface>, x: f64, y: f64) {
        if let Some(surface) = surface {
            self.pointer = Some(Pointer { surface, x, y });
        } else if let Some(pointer) = self.pointer.as_mut() {
            pointer.x = x;
            pointer.y = y;
        }
    }

    fn pointer_left(&mut self) {
        self.pointer = None;
        self.reveal_end(reveal::Hold::Pointer);
    }

    fn pointer_pressed(&mut self) {
        if let Some(pointer) = self.pointer.clone() {
            if matches!(self.target_at(&pointer.surface, pointer.x, pointer.y), Some(Target::Reveal)) {
                self.reveal_begin(reveal::Hold::Pointer);
            } else {
                self.tap(&pointer.surface, pointer.x, pointer.y, false);
            }
        }
    }

    fn pointer_released(&mut self) {
        self.reveal_end(reveal::Hold::Pointer);
    }

    /// A finger came down on screen `surface` at `x`, `y`: the eye holds the characters, anything else is a tap.
    fn touch_down(&mut self, surface: &WlSurface, x: f64, y: f64, id: i32) {
        if matches!(self.target_at(surface, x, y), Some(Target::Reveal)) {
            self.reveal_begin(reveal::Hold::Finger(id));
        } else {
            self.tap(surface, x, y, true);
        }
    }

    fn touch_up(&mut self, id: i32) {
        self.reveal_end(reveal::Hold::Finger(id));
    }

    /// Once a second: the notes the shell wrote, if they have changed.
    fn look_at_notes(&mut self) {
        let Some(path) = self.notes_path.as_ref() else { return };
        let mode = lock_notes::Mode::parse(&self.settings.notifications).unwrap_or(lock_notes::Mode::Count);
        let now = notes::now(path, mode);
        if now != self.notes {
            self.notes = now;
            self.draw_all();
        }
    }

    fn answered(&mut self, result: Result<(), String>) {
        // a wrong password (or any answer) puts the dots back
        self.reveal.hide();
        if self.entry.answer(result) {
            self.accepted = true;
            self.unlock_when_possible();
        } else if matches!(self.entry.status, entry::Status::Refused(_)) {
            self.look_at_account();
            self.shake();
        }
        self.draw_all();
    }

    /// Asks, on a thread of its own, whether the account has no password. At the start, and again after a refusal.
    fn look_at_account(&self) {
        let Some(say) = self.account.clone() else { return };
        let login = self.login.clone();
        let asked = std::thread::Builder::new().name("account".into()).spawn(move || {
            let _ = say.send(user::has_no_password(&login));
        });
        if let Err(e) = asked {
            eprintln!("zohara-lock: no look at the account: {e}");
        }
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
        match capability {
            Capability::Keyboard if !self.keyboards.iter().any(|(s, _)| *s == seat) => {
                let keyboard = seat.get_keyboard(qh, Keys);
                self.keyboards.push((seat, keyboard));
            }
            Capability::Touch => {
                let touch = seat.get_touch(qh, Touches);
                self.touches.push((seat, touch));
            }
            Capability::Pointer => {
                let pointer = seat.get_pointer(qh, Pointers);
                self.pointers.push((seat, pointer));
            }
            _ => {}
        }
    }

    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: wl_seat::WlSeat, capability: Capability) {
        match capability {
            Capability::Keyboard => self.keyboards.retain(|(s, keyboard)| {
                if *s == seat {
                    keyboard.release();
                }
                *s != seat
            }),
            Capability::Touch => self.touches.retain(|(s, _)| *s != seat),
            Capability::Pointer => self.pointers.retain(|(s, _)| *s != seat),
            _ => {}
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
    let settings = session::settings();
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
        touches: Vec::new(),
        pointers: Vec::new(),
        pointer: None,
        keyboard: Keyboard::new(),
        keys_shown: false,
        several: std::fs::read_to_string("/etc/passwd").is_ok_and(|p| switch::several_people(&p)),
        board: Board::default(),
        power: Power::new(settings.power),
        entry: Entry::new(),
        reveal: reveal::Reveal::default(),
        notes: Shown::Nothing,
        notes_path: notes::path(),
        settings,
        wallpaper: None,
        stretched: Vec::new(),
        device: Device::default(),
        playing: None,
        player: None,
        shaking: None,
        login: user.login,
        name: user.shown,
        home: user.home,
        face: None,
        font: draw::load_font(),
        answers,
        account: None,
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
    // the screen is asked to lock first; what is only nice to have comes after, from threads of its own
    start_extras(&mut app);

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
            if app.reveal.expire(SystemTime::now()) {
                app.draw_all();
            }
            app.look_at_notes();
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

/// The wallpaper, the battery and network, and the player's buttons: each read in a thread that the lock never waits
/// for. One that cannot be started is left out: it must never end the lock program.
fn start_extras(app: &mut App) {
    let handle = app.handle.clone();
    let without = |what: &str, e: &dyn std::fmt::Display| eprintln!("zohara-lock: no {what}: {e}");

    let (say, told) = channel();
    let heard = handle.insert_source(told, |event, (), app: &mut App| {
        if let Event::Msg(no_password) = event {
            app.entry.no_password = no_password;
            app.draw_all();
        }
    });
    match heard {
        Ok(_) => {
            app.account = Some(say);
            app.look_at_account();
        }
        Err(e) => without("look at the account", &e),
    }

    let (picture, read) = channel();
    let heard = handle.insert_source(read, |event, (), app: &mut App| {
        if let Event::Msg(picture) = event {
            app.wallpaper = Some(picture);
            app.stretched.clear();
            app.draw_all();
        }
    });
    match heard {
        Ok(_) => background::watch(&app.settings.wallpaper, picture),
        Err(e) => without("wallpaper", &e),
    }

    let (face, read) = channel();
    let heard = handle.insert_source(read, |event, (), app: &mut App| {
        if let Event::Msg(face) = event {
            app.face = Some(face);
            app.draw_all();
        }
    });
    match heard {
        Ok(_) => background::watch_face(&app.login, &app.home, face),
        Err(e) => without("picture of the person", &e),
    }

    let (changes, told) = channel();
    let heard = handle.insert_source(told, |event, (), app: &mut App| {
        if let Event::Msg(device) = event {
            app.device = device;
            app.draw_all();
        }
    });
    match heard {
        Ok(_) => status::watch(changes),
        Err(e) => without("battery or network", &e),
    }

    if app.settings.media != Media::Off {
        let (changes, told) = channel();
        let heard = handle.insert_source(told, |event, (), app: &mut App| {
            if let Event::Msg(playing) = event {
                app.playing = playing;
                app.draw_all();
            }
        });
        match heard {
            Ok(_) => app.player = Some(media::watch(app.settings.media == Media::Full, changes)),
            Err(e) => without("media buttons", &e),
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
