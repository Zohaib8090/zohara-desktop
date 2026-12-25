//! The keyboard: the compositor's key map, what each key types (dead keys and compose included) and key repeat.

use std::{
    os::{fd::OwnedFd, unix::fs::FileExt},
    time::Duration,
};

use smithay_client_toolkit::{
    dispatch2::Dispatch2,
    reexports::{
        calloop::{
            RegistrationToken,
            timer::{TimeoutAction, Timer},
        },
        client::{
            Connection, QueueHandle, WEnum,
            protocol::wl_keyboard::{self, KeyState, KeymapFormat, WlKeyboard},
        },
    },
};
use xkbcommon::xkb;

use crate::{App, keys::Typing, lock_settings::one_line};

/// No key map is anywhere near this big.
const MOST_KEYMAP_BYTES: u64 = 4 * 1024 * 1024;

/// A key that was pressed, as the lock screen needs it.
#[derive(Debug, Clone)]
pub struct Pressed {
    pub sym: xkb::Keysym,
    pub text: String,
    pub ctrl: bool,
    pub logo: bool,
    pub alt: bool,
}

/// What was typed is part of a password: it is wiped, not just freed.
impl Drop for Pressed {
    fn drop(&mut self) {
        let mut bytes = std::mem::take(&mut self.text).into_bytes();
        bytes.fill(0);
        std::hint::black_box(&bytes);
    }
}

pub struct Keyboard {
    context: xkb::Context,
    state: Option<xkb::State>,
    compose: Option<xkb::compose::State>,
    /// Keys per second and milliseconds before the first repeat.
    rate: u32,
    delay: u32,
    repeating: Option<(u32, RegistrationToken)>,
    pub caps_lock: bool,
}

impl Keyboard {
    /// The layout in use, as the compositor sent it. None before the first one.
    pub fn keymap(&self) -> Option<xkb::Keymap> {
        self.state.as_ref().map(xkb::State::get_keymap)
    }

    /// The number of the layout in use.
    fn group(&self) -> u32 {
        self.state.as_ref().map_or(0, |s| s.serialize_layout(xkb::STATE_LAYOUT_EFFECTIVE))
    }

    /// What the on-screen keyboard's keys type by.
    pub fn typing(&self) -> Typing {
        Typing { layout: self.group(), caps_lock: self.caps_lock }
    }

    /// How many layouts there are and the name of the one in use. None before the keymap came.
    pub fn layout(&self) -> Option<(u32, String)> {
        let map = self.state.as_ref()?.get_keymap();
        Some((map.num_layouts(), one_line(map.layout_get_name(self.group()), 32)))
    }

    pub fn new() -> Self {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
            .iter()
            .find_map(|v| std::env::var_os(v).filter(|s| !s.is_empty()))
            .unwrap_or_else(|| "C".into());
        let compose = xkb::compose::Table::new_from_locale(&context, &locale, xkb::compose::COMPILE_NO_FLAGS)
            .ok()
            .map(|table| xkb::compose::State::new(&table, xkb::compose::STATE_NO_FLAGS));
        Self { context, state: None, compose, rate: 25, delay: 400, repeating: None, caps_lock: false }
    }

    fn load(&mut self, fd: OwnedFd, size: u32) {
        if u64::from(size) > MOST_KEYMAP_BYTES {
            return;
        }
        // read from the start: the compositor's writing may have left the file's position at the end
        let mut bytes = vec![0; size as usize];
        if std::fs::File::from(fd).read_exact_at(&mut bytes, 0).is_err() {
            return;
        }
        while bytes.last() == Some(&0) {
            bytes.pop();
        }
        let Ok(text) = String::from_utf8(bytes) else { return };
        let map = xkb::Keymap::new_from_string(&self.context, text, xkb::KEYMAP_FORMAT_TEXT_V1, xkb::KEYMAP_COMPILE_NO_FLAGS);
        self.state = map.map(|m| xkb::State::new(&m));
    }

    /// What pressing the key with this Wayland number means; `None` for a key in the middle of a compose sequence.
    fn read(&mut self, key: u32) -> Option<Pressed> {
        let state = self.state.as_ref()?;
        let code = xkb::Keycode::new(key.checked_add(8)?);
        let sym = state.key_get_one_sym(code);
        let mut text = state.key_get_utf8(code);
        let on = |name| state.mod_name_is_active(name, xkb::STATE_MODS_EFFECTIVE);
        let (ctrl, logo, alt) = (on(xkb::MOD_NAME_CTRL), on(xkb::MOD_NAME_LOGO), on(xkb::MOD_NAME_ALT));
        if let Some(compose) = self.compose.as_mut() {
            if compose.feed(sym) == xkb::compose::FeedResult::Accepted {
                match compose.status() {
                    xkb::compose::Status::Composing => return None,
                    xkb::compose::Status::Composed => {
                        text = compose.utf8().unwrap_or_default();
                        compose.reset();
                    }
                    xkb::compose::Status::Cancelled => {
                        compose.reset();
                        return None;
                    }
                    xkb::compose::Status::Nothing => {}
                }
            }
        }
        Some(Pressed { sym, text, ctrl, logo, alt })
    }

    fn repeats(&self, key: u32) -> bool {
        let Some(code) = key.checked_add(8) else { return false };
        self.state.as_ref().is_some_and(|s| s.get_keymap().key_repeats(xkb::Keycode::new(code)))
    }
}

impl App {
    fn stop_repeating(&mut self) {
        if let Some((_, token)) = self.keyboard.repeating.take() {
            self.handle.remove(token);
        }
    }

    fn start_repeating(&mut self, key: u32, pressed: Pressed) {
        self.stop_repeating();
        if self.keyboard.rate == 0 || !self.keyboard.repeats(key) {
            return;
        }
        let every = Duration::from_millis(u64::from(1000 / self.keyboard.rate.clamp(1, 200)));
        let first = Timer::from_duration(Duration::from_millis(u64::from(self.keyboard.delay)));
        let added = self.handle.insert_source(first, move |_, (), app| {
            app.press(&pressed);
            TimeoutAction::ToDuration(every)
        });
        if let Ok(token) = added {
            self.keyboard.repeating = Some((key, token));
        }
    }
}

/// Marks a keyboard object as handled here.
pub struct Keys;

impl Dispatch2<WlKeyboard, App> for Keys {
    fn event(&self, app: &mut App, _: &WlKeyboard, event: wl_keyboard::Event, _: &Connection, _: &QueueHandle<App>) {
        match event {
            wl_keyboard::Event::Keymap { format: WEnum::Value(KeymapFormat::XkbV1), fd, size } => {
                app.keyboard.load(fd, size);
                app.draw_all();
            }
            wl_keyboard::Event::Key { key, state: WEnum::Value(state), .. } => match state {
                KeyState::Pressed => {
                    if let Some(pressed) = app.keyboard.read(key) {
                        app.press(&pressed);
                        // Alt+F8 turns the eye on or off once a press: held, it must not flicker
                        if !(pressed.alt && pressed.sym == xkb::Keysym::F8) {
                            app.start_repeating(key, pressed);
                        }
                    }
                }
                _ => {
                    if app.keyboard.repeating.as_ref().is_some_and(|(k, _)| *k == key) {
                        app.stop_repeating();
                    }
                }
            },
            wl_keyboard::Event::Modifiers { mods_depressed, mods_latched, mods_locked, group, .. } => {
                let before = app.keyboard.typing();
                if let Some(state) = app.keyboard.state.as_mut() {
                    state.update_mask(mods_depressed, mods_latched, mods_locked, 0, 0, group);
                    app.keyboard.caps_lock = state.mod_name_is_active(xkb::MOD_NAME_CAPS, xkb::STATE_MODS_EFFECTIVE);
                }
                // the warning, the layout's name and the letters on the keys follow
                if app.keyboard.typing() != before {
                    app.draw_all();
                }
            }
            // another surface has the keyboard now: a held key's release will not come
            wl_keyboard::Event::Leave { .. } => {
                app.stop_repeating();
                app.reveal_off();
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => {
                app.keyboard.rate = u32::try_from(rate).unwrap_or(0);
                app.keyboard.delay = u32::try_from(delay).unwrap_or(400);
            }
            _ => {}
        }
    }
}
