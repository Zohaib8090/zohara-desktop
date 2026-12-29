//! The lock screen (`ext-session-lock`). While locked, only the lock program's surfaces are drawn and only they get the
//! keyboard, pointer and touch. If the lock program dies the screen stays locked and black; the compositor starts it
//! again, and only that one may take over. Ctrl+Alt+Backspace then ends the session. **Waits for the owner's security
//! review.**

use smithay::{
    output::Output,
    reexports::wayland_server::{
        Resource,
        protocol::{wl_output::WlOutput, wl_surface::WlSurface},
    },
    utils::{Logical, Point, SERIAL_COUNTER, Size},
    wayland::session_lock::{LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker},
};
use smithay::reexports::wayland_protocols::ext::session_lock::v1::server::ext_session_lock_v1::ExtSessionLockV1;
use std::time::{Duration, Instant};

use crate::{
    state::{ClientState, State},
    windows,
};

pub(crate) fn on_path(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

pub struct Lock {
    manager: SessionLockManagerState,
    /// Set from the moment a lock is accepted until its program unlocks: everything else is hidden.
    pub locked: bool,
    /// The program that holds the lock.
    owner: Option<ExtSessionLockV1>,
    /// Waiting to be told "locked": until every screen has shown a picture without the windows.
    waiting: Option<SessionLocker>,
    screens_left: Vec<Output>,
    surfaces: Vec<(Output, LockSurface)>,
    /// When the lock program was started again lately.
    revived: Vec<Instant>,
}

impl Lock {
    pub fn new(dh: &smithay::reexports::wayland_server::DisplayHandle) -> Self {
        Self {
            // as on other compositors, any program may ask to lock (not one that came through the X11 satellite)
            manager: SessionLockManagerState::new::<State, _>(dh, crate::x11::may_use),
            locked: false,
            owner: None,
            waiting: None,
            screens_left: Vec::new(),
            surfaces: Vec::new(),
            revived: Vec::new(),
        }
    }
}

impl SessionLockHandler for State {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.lock.manager
    }

    fn lock(&mut self, confirmation: SessionLocker) {
        // one lock at a time. When its program is gone, only a lock program started by us may take over: any other
        // could take the lock and unlock at once
        if self.lock.locked {
            let trusted = confirmation
                .ext_session_lock()
                .client()
                .is_some_and(|c| c.get_data::<ClientState>().is_some_and(|d| d.locker));
            if !self.lock_is_orphaned() || !trusted {
                drop(confirmation); // tells the program it did not get the lock
                return;
            }
        }
        self.let_go_of_everything();
        self.lock.locked = true;
        // a screen a program turned off shows the lock: its picture holds no content
        self.wake_program_offs();
        self.peek = None;
        self.end_pick();
        self.forget_delayed_screenshot();
        // the shell's pickers close: nothing of them stays open over the lock
        self.spawn("exec zohara-shell --toggle close-pickers");
        self.lock.owner = Some(confirmation.ext_session_lock().clone());
        self.lock.surfaces.clear();
        self.lock.waiting = Some(confirmation);
        // screens that are off or not drawn now show nothing already
        // mirrors are not in the space, and they too must show a locked picture
        #[cfg_attr(not(feature = "drm"), allow(unused_mut))]
        let mut lit: Vec<Output> = self.space.outputs().cloned().collect();
        #[cfg(feature = "drm")]
        lit.extend(self.mirror_outputs());
        self.lock.screens_left = lit.into_iter().filter(|o| self.draws(o)).collect();
        self.confirm_lock_if_shown();
    }

    fn unlock(&mut self) {
        self.lock.locked = false;
        self.lock.owner = None;
        self.lock.waiting = None;
        self.lock.screens_left.clear();
        self.lock.surfaces.clear();
        // the shell was told nothing while locked: what was latched, locked or let go at the lock screen is told now
        self.say_held();
        self.focus_top();
        self.pointer_to(self.pointer_location, smithay::backend::input::InputTime::now());
    }

    fn new_surface(&mut self, surface: LockSurface, output: WlOutput) {
        if Some(surface.ext_session_lock()) != self.lock.owner.as_ref() {
            return;
        }
        let Some(output) = Output::from_resource(&output) else { return };
        if let Some(size) = self.lock_size(&output) {
            surface.with_pending_state(|s| s.size = Some(size));
        }
        self.lock.surfaces.retain(|(o, _)| o != &output);
        self.lock.surfaces.push((output, surface));
    }
}

impl State {
    /// Locked, and the program that held the lock is gone.
    pub fn lock_is_orphaned(&self) -> bool {
        self.lock.locked && !self.lock.owner.as_ref().is_some_and(|o| o.is_alive())
    }

    /// Screens go dark while locked: the lock program loses the keyboard for a moment, at which it puts a password its eye
    /// shows back to dots. The round gives the keyboard back (`sync_lock`).
    pub fn hide_shown_password(&mut self) {
        if self.lock.locked {
            self.give_keyboard(None);
        }
    }

    /// Starts the lock program on a connection of its own, which marks it as ours.
    pub fn start_locker(&mut self) {
        let command = std::env::var("ZOHARA_LOCK").ok().filter(|c| !c.trim().is_empty()).unwrap_or_else(|| {
            // our own lock screen; swaylock where that is not installed
            if crate::programs::find("zohara-lock").is_some() { "zohara-lock".into() } else { "swaylock -c 000000".into() }
        });
        let mut words = command.split_whitespace();
        let Some(program) = words.next() else { return };
        // the password is typed into it: a bare name comes from the system's folders, never from the PATH
        let Some(program) = crate::programs::find(program) else {
            eprintln!("zohara-session: the lock program {program} is not there");
            return;
        };
        let mut command = std::process::Command::new(program);
        command.args(words);
        // it gets its own connection and no `WAYLAND_DISPLAY`, but the files of this session are named after the display
        command.env("ZOHARA_LOCK_DISPLAY", &self.socket_name);
        self.sync_lock_settings_file();
        self.spawn_on_own_connection(command, ClientState { locker: true, ..Default::default() }, false, "start the lock program");
    }

    /// Locked, and a picture without the windows is on every screen.
    pub fn lock_is_confirmed(&self) -> bool {
        self.lock.locked && self.lock.waiting.is_none()
    }

    /// Locks with no lock program yet: the screens are black, as when the program dies, and it is started again.
    pub fn lock_without_program(&mut self) {
        if self.lock.locked {
            return;
        }
        self.let_go_of_everything();
        self.lock.locked = true;
        // a screen a program turned off shows the lock: its picture holds no content
        self.wake_program_offs();
        self.peek = None;
        self.end_pick();
        self.lock.owner = None;
        self.lock.waiting = None;
        self.lock.screens_left.clear();
        self.lock.surfaces.clear();
        // one was started a moment ago: give it its time before another
        self.lock.revived.push(Instant::now());
    }

    /// The lock program died: start it again, but not in a tight loop if it cannot stay up.
    fn revive_locker(&mut self) {
        if !self.lock_is_orphaned() {
            return;
        }
        self.lock.revived.retain(|t| t.elapsed() < Duration::from_secs(60));
        if self.lock.revived.len() >= 3 || self.lock.revived.last().is_some_and(|t| t.elapsed() < Duration::from_secs(3)) {
            return;
        }
        self.lock.revived.push(Instant::now());
        self.start_locker();
    }

    /// Whether this screen is being drawn: only then is there something to wait for.
    fn draws(&self, output: &Output) -> bool {
        #[cfg(feature = "drm")]
        if self.drm.is_some() {
            return self.screen_is_drawn(output);
        }
        let _ = output;
        true
    }

    fn lock_size(&self, output: &Output) -> Option<Size<u32, Logical>> {
        let geo = self.space.output_geometry(output)?;
        Some((geo.size.w.max(0) as u32, geo.size.h.max(0) as u32).into())
    }

    /// Menus close and drags end: nothing begun before the lock may carry on behind or over it.
    fn let_go_of_everything(&mut self) {
        self.drop_gesture();
        self.close_window_menu();
        self.desktop_menu.open = None;
        self.close_switcher();
        self.close_overview();
        self.close_layouts();
        self.end_close_pick();
        self.dismiss_popups();
        // after the panels closed, so that a modifier let go here works none of them
        self.let_go_of_keys();
        let keyboard = self.seat.get_keyboard().unwrap();
        if keyboard.is_grabbed() {
            keyboard.unset_grab(self);
        }
        let pointer = self.seat.get_pointer().unwrap();
        if pointer.is_grabbed() {
            pointer.unset_grab(self, SERIAL_COUNTER.next_serial(), smithay::backend::input::InputTime::now());
        }
        let touch = self.seat.get_touch().unwrap();
        if touch.is_grabbed() {
            touch.unset_grab(self);
        }
        // fingers already down are taken back, so their further movement reaches nobody
        self.cancel_touches();
        self.drag_icon = None;
        self.frames.let_go();
        self.cursor_status = smithay::input::pointer::CursorImageStatus::default_named();
        keyboard.set_focus(self, None, SERIAL_COUNTER.next_serial());
        pointer.motion(
            self,
            None,
            &smithay::input::pointer::MotionEvent {
                location: self.pointer_location,
                serial: SERIAL_COUNTER.next_serial(),
                time: smithay::backend::input::InputTime::now(),
            },
        );
        pointer.frame(self);
    }

    /// A screen has shown a picture made while locked, or went dark.
    pub fn lock_shown_on(&mut self, output: &Output) {
        if self.lock.waiting.is_some() {
            self.lock.screens_left.retain(|o| o != output);
            self.confirm_lock_if_shown();
        }
    }

    /// Screens stopped being drawn (switched off, removed, another console in front): nothing of ours shows on them.
    pub fn lock_screens_dark(&mut self) {
        if self.lock.waiting.is_some() {
            self.lock.screens_left.clear();
            self.confirm_lock_if_shown();
        }
    }

    fn confirm_lock_if_shown(&mut self) {
        if self.lock.screens_left.is_empty() {
            if let Some(confirmation) = self.lock.waiting.take() {
                confirmation.lock();
            }
        }
    }

    /// The lock program's surface covering a screen, if it has drawn one.
    pub fn lock_surface_on(&self, output: &Output) -> Option<WlSurface> {
        self.lock
            .surfaces
            .iter()
            .find(|(o, s)| o == output && s.alive() && windows::has_picture(s.wl_surface()))
            .map(|(_, s)| s.wl_surface().clone())
    }

    /// The lock surface under a point and where it starts.
    pub fn lock_surface_under(&self, pos: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        let output = self.space.outputs().find(|o| self.space.output_geometry(o).is_some_and(|g| g.to_f64().contains(pos)))?;
        let at = self.space.output_geometry(output)?.loc;
        let surface = self.lock_surface_on(output)?;
        let (found, offset) = smithay::desktop::utils::under_from_surface_tree(
            &surface,
            pos - at.to_f64(),
            (0, 0),
            smithay::desktop::WindowSurfaceType::ALL,
        )?;
        Some((found, (offset + at).to_f64()))
    }

    /// Called every round: the keyboard stays with the lock program, and its surfaces keep the screens' sizes.
    pub fn sync_lock(&mut self) {
        if !self.lock.locked {
            return;
        }
        self.revive_locker();
        // a screen that is gone takes its lock surface with it
        let outputs: Vec<Output> = self.space.outputs().cloned().collect();
        self.lock.surfaces.retain(|(o, s)| s.alive() && outputs.contains(o));
        for (output, surface) in &self.lock.surfaces {
            let Some(size) = self.lock_size(output) else { continue };
            surface.with_pending_state(|s| s.size = Some(size));
            surface.send_configure();
        }
        // the screen under the pointer first, so that typing goes where the person looks
        let wanted = self
            .space
            .outputs()
            .filter(|o| self.space.output_geometry(o).is_some_and(|g| g.to_f64().contains(self.pointer_location)))
            .chain(self.space.outputs())
            .find_map(|o| self.lock_surface_on(o));
        let keyboard = self.seat.get_keyboard().unwrap();
        if keyboard.current_focus() != wanted {
            keyboard.set_focus(self, wanted, SERIAL_COUNTER.next_serial());
        }
        // no input method for the lock program's password, nor for anything behind it
        self.cut_off_typing();
    }
}
