//! Putting the accessibility decisions (`access.rs`) to work: a real keyboard's keys go through the filters before the
//! desktop sees them, mouse keys move the pointer, and the shell is told which modifiers sticky keys holds. Virtual
//! keyboards (an on-screen one) are not filtered.
//!
//! Nothing here runs inside a grab or `focus_changed`: it asks the keyboard for its state.

use std::time::Duration;

use smithay::{
    backend::input::{ButtonState, InputTime, KeyState},
    input::keyboard::{FilterResult, Keycode, Keysym},
    reexports::calloop::timer::{TimeoutAction, Timer},
    utils::{Point, SERIAL_COUNTER},
};

use crate::{
    access::{self, Button, Change, Feed, Kind, Mouse, Pointer, Zoom},
    access_memory::Pick,
    config::Action,
    state::State,
};

/// The pointer's button numbers, as the kernel has them.
fn button_code(button: Button) -> u32 {
    match button {
        Button::Left => 0x110,
        Button::Right => 0x111,
        Button::Middle => 0x112,
    }
}

impl State {
    fn millis(&self) -> u64 {
        u64::try_from(self.start_time.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// The key's own keysym in the layout in use, without Shift or the other modifiers.
    fn raw_sym(&mut self, code: Keycode) -> u32 {
        let Some(keyboard) = self.seat.get_keyboard() else { return 0 };
        keyboard.with_xkb_state(self, |context| {
            let xkb = context.xkb().lock().unwrap();
            xkb.raw_syms_for_key_in_layout(code, xkb.active_layout()).first().map_or(0, |s| s.raw())
        })
    }

    /// A key of a real keyboard went down or came up.
    pub(crate) fn physical_key(&mut self, code: Keycode, state: KeyState, time: InputTime) {
        let now = self.millis();
        // the key is read with the person's own keymap, not one a virtual keyboard left behind
        self.restore_keymap();
        // the machine's power button is down for a moment only: slow keys would lose it
        if self.raw_sym(code) == Keysym::XF86_PowerOff.raw() {
            self.keyboard_key(code, state, time);
            return;
        }
        match state {
            KeyState::Pressed => {
                let kind = Kind::of(self.raw_sym(code), self.access.mouse_keys);
                let (feed, wait) = self.keys.press(&self.access, code.raw(), kind, now);
                self.feed_keys(feed, time);
                if let Some(wait) = wait {
                    self.wait_for_slow_key(wait);
                }
            }
            KeyState::Released => {
                self.mouse_keys.release(code.raw());
                let feed = self.keys.release(&self.access, code.raw(), now);
                self.feed_keys(feed, time);
            }
        }
        self.say_held();
    }

    /// The keys that passed the filters, to the shortcuts and the programs.
    fn feed_keys(&mut self, feed: Vec<Feed>, time: InputTime) {
        for key in feed {
            let state = if key.down { KeyState::Pressed } else { KeyState::Released };
            self.keyboard_key(Keycode::new(key.code), state, time);
        }
    }

    /// Lets keys go that the filters held: to the program alone, so that letting go here works no shortcut.
    fn drop_keys(&mut self, feed: Vec<Feed>) {
        if feed.is_empty() {
            return;
        }
        // nor is a Super or Ctrl so let go one that was "pressed alone"
        self.super_alone = Default::default();
        self.locate.ctrl = Default::default();
        let Some(keyboard) = self.seat.get_keyboard() else { return };
        for key in feed {
            keyboard.input::<(), _>(self, Keycode::new(key.code), KeyState::Released, SERIAL_COUNTER.next_serial(), InputTime::now(), |_, _, _| {
                FilterResult::Forward
            });
        }
    }

    fn wait_for_slow_key(&mut self, millis: u64) {
        let added = self.handle.insert_source(Timer::from_duration(Duration::from_millis(millis)), |_, _, state| {
            let now = state.millis();
            let feed = state.keys.due(&state.access, now);
            state.feed_keys(feed, InputTime::now());
            state.say_held();
            TimeoutAction::Drop
        });
        if let Err(e) = added {
            eprintln!("zohara-session: slow keys cannot wait: {e}");
        }
    }

    /// Tells the shell which modifiers are held when that changes. Never while locked: it would tell how a password is
    /// typed. Only the modifiers' names are said.
    pub(crate) fn say_held(&mut self) {
        let held = self.keys.held();
        if let Some(held) = access::to_tell(held, self.held_said, self.lock.locked) {
            self.held_said = held;
            self.spawn(&format!("exec zohara-shell --notice held {}", access::held_words(held)));
        }
    }

    /// A button or the wheel is used, or a finger put down.
    pub(crate) fn keys_used(&mut self) {
        // nor is a Super or Ctrl that is down "pressed alone" any more: a finger too, or a tap after a sticky Super
        // would open the start menu when the tap lets the Super go
        self.super_alone.spoil();
        self.locate.ctrl.spoil();
        self.keys.used();
    }

    /// The last button or finger came up: the click took the latched modifiers.
    pub(crate) fn click_done(&mut self, time: InputTime) {
        let feed = self.keys.clicked();
        self.feed_keys(feed, time);
        self.say_held();
    }

    /// A number pad key with mouse keys on.
    pub(crate) fn pad_key(&mut self, code: u32, key: Mouse) {
        let now = self.millis();
        let steps = self.mouse_keys.press(code, key, self.access.mouse_speed, now);
        self.work_pointer(steps);
        // the pad moves the pointer: it is not one of the keys that hide it
        self.pointer_used();
        if self.mouse_keys.is_moving() && !self.mouse_timer {
            self.start_mouse_timer();
        }
    }

    /// Moves the pointer on while a direction key is held.
    fn start_mouse_timer(&mut self) {
        let every = Duration::from_millis(access::MOUSE_EVERY_MS);
        let added = self.handle.insert_source(Timer::from_duration(every), move |_, _, state| {
            // a release that never came (the keyboard went away) must not leave the pointer running
            let down = state.seat.get_keyboard().map(|k| k.pressed_keys()).unwrap_or_default();
            state.mouse_keys.keep(|code| down.contains(&Keycode::new(code)));
            if !state.access.mouse_keys || !state.mouse_keys.is_moving() {
                state.mouse_timer = false;
                return TimeoutAction::Drop;
            }
            if let Some((x, y)) = state.mouse_keys.tick(state.access.mouse_speed, state.millis()) {
                state.someone_is_here();
                state.work_pointer(vec![Pointer::Move(x, y)]);
                state.pointer_used();
            }
            TimeoutAction::ToDuration(every)
        });
        self.mouse_timer = added.is_ok();
    }

    fn work_pointer(&mut self, steps: Vec<Pointer>) {
        for step in steps {
            let time = InputTime::now();
            match step {
                Pointer::Move(x, y) => {
                    let delta = Point::from((x, y));
                    self.mouse_moved_by(delta, delta, time);
                }
                Pointer::Down(button) => self.pointer_button(button_code(button), ButtonState::Pressed, time),
                Pointer::Up(button) => self.pointer_button(button_code(button), ButtonState::Released, time),
            }
        }
    }

    /// The screen locks or another console takes over: held modifiers, waiting keys and a held button are let go.
    pub(crate) fn let_go_of_keys(&mut self) {
        self.timed_keys.cancel();
        let feed = self.keys.reset();
        self.drop_keys(feed);
        let steps = self.mouse_keys.let_go();
        self.work_pointer(steps);
        self.let_go_of_virtual_buttons();
        self.say_held();
    }

    /// The settings or the control socket switched something: what a filter that is off now held is let go.
    pub(crate) fn access_switched(&mut self) {
        let feed = self.keys.switched(&self.access);
        self.drop_keys(feed);
        if !self.access.mouse_keys {
            let steps = self.mouse_keys.let_go();
            self.work_pointer(steps);
        }
        self.say_held();
    }

    /// A request over the control socket.
    pub(crate) fn access_change(&mut self, change: Change) {
        let pick = match change {
            Change::Switch(which, _) => Pick::Switch(which),
            Change::Colour(_) => Pick::Filter,
            Change::Magnifier(_) => Pick::Magnifier,
        };
        match change {
            Change::Switch(which, on) => {
                self.access.turn(which, on);
                self.access_switched();
            }
            Change::Colour(filter) => self.colour_filter.set(filter.unwrap_or_else(|| self.colour_filter.get().next())),
            Change::Magnifier(Zoom::In) => self.act(Action::MagnifyIn),
            Change::Magnifier(Zoom::Out) => self.act(Action::MagnifyOut),
            Change::Magnifier(Zoom::Off) => self.act(Action::MagnifyReset),
        }
        self.remember_access(pick);
    }
}
