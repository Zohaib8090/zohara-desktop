//! Typing done by another program: an input method (`fcitx5`, say) or an on-screen keyboard. Programs with a text box
//! speak `text-input-v3`; the input method speaks `input-method-v2` and may also use `virtual-keyboard-v1`.
//!
//! Such a program can read and write everything typed, so only one the compositor started for it
//! (`ZOHARA_INPUT_METHOD`) is offered those two protocols, or all with `ZOHARA_ALLOW_INPUT_METHOD=1`. While the screen
//! is locked it gets nothing and can do nothing: no text box is in focus for it (`cut_off_typing`), its hold on the
//! keyboard is undone before a key is read (`input.rs`) and its virtual keys are dropped.

use smithay::{
    backend::input::{Event, InputEvent, KeyState, KeyboardKeyEvent},
    desktop::{PopupKind, PopupManager, Window},
    input::keyboard::{FilterResult, KeymapFile, KeymapFileId, Layout, XkbConfig, xkb},
    reexports::wayland_server::{Client, DisplayHandle, protocol::wl_surface::WlSurface},
    utils::{Logical, Rectangle, SERIAL_COUNTER},
    wayland::{
        input_method::{InputMethodHandler, InputMethodManagerState, InputMethodSeat, PopupSurface},
        seat::WaylandFocus,
        text_input::{TextInputManagerState, TextInputSeat},
        virtual_keyboard::{
            VirtualKeyboardBackend, VirtualKeyboardDevice, VirtualKeyboardHandler, VirtualKeyboardManagerState,
            VirtualKeyboardSpecialEvent,
        },
    },
};

use std::{cell::Cell, sync::atomic::Ordering};

use crate::{config::Keyboard, state::{ClientState, State}};

pub struct Typing {
    // kept so that what they announce stays announced
    _text_input: TextInputManagerState,
    _input_method: InputMethodManagerState,
    _virtual_keyboard: VirtualKeyboardManagerState,
    /// The person's own keymap.
    ours: Option<KeymapFileId>,
    /// A virtual keyboard's keymap is in use; a real key brings ours back.
    foreign: Option<KeymapFileId>,
    /// A virtual keyboard set the modifiers itself: they are cleared when it goes.
    set_modifiers: bool,
    /// `ZOHARA_INPUT_METHOD` has not been started yet.
    pub to_start: bool,
    /// With `[keyboard] per_window`, the window that has the keyboard: the layout in use is saved for it when it goes.
    layout_window: Option<Window>,
}

fn allowed(by_environment: bool, started_for_it: bool) -> bool {
    by_environment || started_for_it
}

fn may_type(client: &Client) -> bool {
    crate::x11::may_use(client)
        && allowed(
            std::env::var_os("ZOHARA_ALLOW_INPUT_METHOD").is_some_and(|v| v == "1"),
            client.get_data::<ClientState>().is_some_and(|c| c.input_method),
        )
}

/// The virtual keyboard: what may type, the shell's keyboard connection (the on-screen keyboard sends the keys of a
/// press through it), and Zohara Extensions as the compositor started it. The shell's other connections, and every other
/// program, do not get it.
fn may_send_keys(client: &Client) -> bool {
    may_type(client)
        || (crate::x11::may_use(client)
            && client.get_data::<ClientState>().is_some_and(|c| c.keys.load(Ordering::Relaxed) || c.extensions))
}

/// The settings' keyboard as xkb takes it.
fn layout_config(k: &Keyboard) -> XkbConfig<'_> {
    // an empty layout means the system's own (XKB_DEFAULT_LAYOUT)
    XkbConfig { layout: &k.layout, variant: &k.variant, options: (!k.options.is_empty()).then(|| k.options.clone()), ..Default::default() }
}

/// The bit of Num Lock in the keymap these settings give. None when the keymap has no Num Lock.
fn num_lock_bit(k: &Keyboard) -> Option<u32> {
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let c = layout_config(k);
    let keymap = xkb::Keymap::new_from_names(&context, c.rules, c.model, c.layout, c.variant, c.options.clone(), xkb::KEYMAP_COMPILE_NO_FLAGS)?;
    match keymap.mod_get_index(&xkb::MOD_NAME_NUM) {
        xkb::MOD_INVALID => None,
        index => 1u32.checked_shl(index),
    }
}

/// The layout after `now` in a keymap with `count` layouts, going round. None when there is no other one to go to.
fn next_layout_index(now: u32, count: u32) -> Option<u32> {
    (count > 1).then(|| (now + 1) % count)
}

/// The locked modifiers with Num Lock (its bit) turned on or off.
fn with_num_lock(locked: u32, bit: u32, on: bool) -> u32 {
    if on { locked | bit } else { locked & !bit }
}

/// Which keymap these settings give, to know it again when a virtual keyboard sends the same.
fn keymap_id(config: &XkbConfig<'_>) -> Option<KeymapFileId> {
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    xkb::Keymap::new_from_names(&context, config.rules, config.model, config.layout, config.variant, config.options.clone(), xkb::KEYMAP_COMPILE_NO_FLAGS)
        .map(|k| KeymapFile::new(&k).id())
}

impl Typing {
    pub fn new(dh: &DisplayHandle) -> Self {
        Self {
            _text_input: TextInputManagerState::new::<State>(dh),
            _input_method: InputMethodManagerState::new::<State, _>(dh, may_type),
            _virtual_keyboard: VirtualKeyboardManagerState::new::<State, _>(dh, may_send_keys),
            ours: None,
            foreign: None,
            set_modifiers: false,
            to_start: true,
            layout_window: None,
        }
    }
}

impl State {
    /// Starts `ZOHARA_INPUT_METHOD` (`fcitx5`, say): one program with its arguments, on a connection that may type.
    /// It cannot be set in the settings file, which any program of this person could write.
    pub fn start_input_method(&mut self) {
        self.typing.to_start = false;
        let command = std::env::var("ZOHARA_INPUT_METHOD").unwrap_or_default();
        let mut words = command.split_whitespace();
        let Some(program) = words.next() else { return };
        // it may type into every program: a bare name comes from the system's folders, never from the PATH
        let Some(program) = crate::programs::find(program) else {
            eprintln!("zohara-session: no input method: {program} is not in the system's folders (give a whole path)");
            return;
        };
        let mut command = std::process::Command::new(program);
        command.args(words);
        self.spawn_on_own_connection(command, ClientState { input_method: true, ..Default::default() }, false, "start the input method");
    }

    /// The settings' keyboard layout, put on the keyboard.
    pub fn apply_keyboard_layout(&mut self) {
        let k = self.config.keyboard.clone();
        let keyboard = self.seat.get_keyboard().unwrap();
        let num_lock = keyboard.modifier_state().num_lock;
        let xkb = layout_config(&k);
        let id = keymap_id(&xkb);
        match keyboard.set_xkb_config(self, xkb) {
            Ok(()) => {
                self.typing.ours = id;
                self.typing.foreign = None;
                self.typing.set_modifiers = false;
                // a new keymap starts with Num Lock off: it stays as it was
                if num_lock {
                    self.set_num_lock(true);
                }
            }
            Err(e) => eprintln!("zohara-session: this keyboard layout is not known, the old one stays: {e}"),
        }
    }

    /// The number of keyboard layouts, the place of the one in use and its full name. None without a keyboard.
    pub fn layout_in_use(&mut self) -> Option<(usize, usize, String)> {
        let keyboard = self.seat.get_keyboard()?;
        Some(keyboard.with_xkb_state(self, |context| {
            let xkb = context.xkb().lock().unwrap();
            let active = xkb.active_layout();
            (xkb.layouts().count(), active.0 as usize, xkb.layout_name(active).to_owned())
        }))
    }

    /// The next keyboard layout of the keymap. With one layout (or none) nothing happens.
    pub fn next_layout(&mut self) {
        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard.with_xkb_state(self, |mut context| {
            let (now, count) = {
                let xkb = context.xkb().lock().unwrap();
                (xkb.active_layout().0, xkb.layouts().count() as u32)
            };
            if let Some(next) = next_layout_index(now, count) {
                context.set_layout(Layout(next));
            }
        });
    }

    /// The window that has the keyboard, itself (not through a menu or a panel).
    fn keyboard_window(&self) -> Option<Window> {
        let surface = self.seat.get_keyboard()?.current_focus()?;
        self.window_of(&surface)
    }

    /// The settings were read: with `per_window` on, the layout in use is that of the window with the keyboard, so that
    /// turning it on does not lose the choice made there; with it off, no window is followed.
    pub fn adopt_window_layout(&mut self) {
        if !self.config.keyboard.per_window {
            self.typing.layout_window = None;
        } else if let Some(window) = self.keyboard_window().filter(|_| !self.lock.locked) {
            self.typing.layout_window = Some(window);
        }
    }

    /// `[keyboard] per_window`: the window that lost the keyboard keeps the layout it was typed in, and the one that got it
    /// has its own again. A panel, a bar or the bare desktop is not a window: nothing changes while one has the keyboard,
    /// so a layout chosen there (a click on the bar's) stays with the window. The lock screen puts the window's layout by.
    /// Run after the focus change, as the keyboard is locked during it.
    pub fn follow_window_layout(&mut self) {
        if !self.config.keyboard.per_window {
            return;
        }
        let Some(keyboard) = self.seat.get_keyboard() else { return };
        let Some(now) = layout_change(self.lock.locked, self.keyboard_window(), self.typing.layout_window.as_ref()) else { return };
        self.restore_keymap();
        let Some((count, active, _)) = self.layout_in_use() else { return };
        if let Some(old) = self.typing.layout_window.take() {
            old.user_data().insert_if_missing(|| Cell::new(0u32));
            if let Some(kept) = old.user_data().get::<Cell<u32>>() {
                kept.set(active as u32);
            }
        }
        let Some(window) = now else { return };
        let wanted = saved_layout(window.user_data().get::<Cell<u32>>().map(Cell::get), count);
        self.typing.layout_window = Some(window);
        if wanted as usize != active {
            keyboard.with_xkb_state(self, |mut context| context.set_layout(Layout(wanted)));
            // a layout that follows the window is not news: no card for it
            if let Some((_, _, name)) = self.layout_in_use() {
                if let Some(seen) = self.key_seen.as_mut() {
                    seen.layout = name;
                }
            }
        }
    }

    /// Num Lock as the settings ask for it when the session starts. Left out: as it is. Later changes wait for the next
    /// start.
    pub fn start_num_lock(&mut self) {
        if let Some(on) = self.config.keyboard.num_lock {
            self.set_num_lock(on);
        }
    }

    /// Num Lock on or off. A keymap without Num Lock is left alone.
    pub fn set_num_lock(&mut self, on: bool) {
        let Some(bit) = num_lock_bit(&self.config.keyboard) else { return };
        let keyboard = self.seat.get_keyboard().unwrap();
        let mods = keyboard.modifier_state().serialized;
        let locked = with_num_lock(mods.locked, bit, on);
        // the effective layout is kept as the locked one: the depressed and latched layouts are not held at start
        keyboard.with_xkb_state(self, |mut context| context.set_modifier_mask(mods.depressed, mods.latched, locked, mods.layout_effective));
    }

    /// A real key is coming: it is read with the person's own keymap.
    pub fn restore_keymap(&mut self) {
        if self.typing.foreign.is_some() {
            self.apply_keyboard_layout();
        }
    }

    /// No text box is anyone's to type into (the screen is locked).
    pub fn cut_off_typing(&mut self) {
        let text_input = self.seat.text_input();
        if text_input.focus().is_some() {
            if self.seat.input_method().has_instance() || text_input.compositor_input_method() {
                text_input.leave();
            }
            text_input.set_focus(None);
        }
    }

    /// The keycodes of a virtual keyboard mean what its own keymap says.
    fn use_keymap_of(&mut self, device: &VirtualKeyboardDevice) {
        // "no keymap" (our on-screen keyboard): the person's own, also after another virtual keyboard's
        let Some(keymap) = device.keymap() else {
            self.restore_keymap();
            return;
        };
        let id = keymap.id();
        if self.typing.foreign.or(self.typing.ours) == Some(id) {
            return;
        }
        let keyboard = self.seat.get_keyboard().unwrap();
        match keyboard.set_keymap_from_keymap_file(self, keymap) {
            Ok(()) => self.typing.foreign = (self.typing.ours != Some(id)).then_some(id),
            Err(e) => eprintln!("zohara-session: a virtual keyboard's keymap was not usable: {e}"),
        }
    }

    /// A key from a virtual keyboard. It goes to the program in use and never works the compositor's own shortcuts.
    fn virtual_key(&mut self, device: VirtualKeyboardDevice, code: smithay::backend::input::Keycode, key_state: KeyState, time: smithay::backend::input::InputTime) {
        let keyboard = self.seat.get_keyboard().unwrap();
        let serial = SERIAL_COUNTER.next_serial();
        // behind the lock and behind the window menu nothing new is typed; letting go is noted and not passed on
        if self.lock.locked || self.window_menu.is_some() {
            if key_state == KeyState::Released {
                keyboard.input_from_source(device.source(), self, code, key_state, serial, time, |_, _, _| FilterResult::Intercept(()));
            }
            return;
        }
        self.use_keymap_of(&device);
        // the on-screen keyboard's keys can have a sound; those an extension presses, or an input method hands back, have not
        if device.client().is_some_and(|c| c.get_data::<ClientState>().is_some_and(|d| d.keys.load(Ordering::Relaxed))) {
            self.say_key(code, key_state, true);
        }
        // an input method holding the keyboard hands back the keys it does not want: not to itself again
        let holder = self.seat.input_method().keyboard_grab_client();
        if holder.is_some() && holder == device.client() {
            keyboard.input_forward_bypassing_grab(self, code, key_state, serial, time, true);
        } else {
            keyboard.input_from_source(device.source(), self, code, key_state, serial, time, |_, _, _| FilterResult::<()>::Forward);
        }
    }
}

impl VirtualKeyboardHandler for State {
    fn process_virtual_keyboard_event(&mut self, event: InputEvent<VirtualKeyboardBackend>) {
        match event {
            InputEvent::Keyboard { event } => self.virtual_key(event.device(), event.key_code(), event.state(), Event::time(&event)),
            InputEvent::Special(VirtualKeyboardSpecialEvent::Modifiers { device, mods_depressed, mods_latched, mods_locked, group }) => {
                if self.lock.locked {
                    return;
                }
                self.use_keymap_of(&device);
                self.typing.set_modifiers = true;
                let keyboard = self.seat.get_keyboard().unwrap();
                keyboard.with_xkb_state(self, |mut context| context.set_modifier_mask(mods_depressed, mods_latched, mods_locked, group));
            }
            InputEvent::DeviceRemoved { .. } => {
                if self.typing.set_modifiers {
                    self.apply_keyboard_layout();
                }
            }
            _ => {}
        }
    }
}

impl InputMethodHandler for State {
    fn new_popup(&mut self, surface: PopupSurface) {
        if let Err(e) = self.popups.track_popup(PopupKind::from(surface)) {
            eprintln!("zohara-session: the input method's window could not be shown: {e}");
        }
    }

    fn dismiss_popup(&mut self, surface: PopupSurface) {
        if let Some(parent) = surface.get_parent().map(|p| p.surface.clone()) {
            let _ = PopupManager::dismiss_popup(&parent, &PopupKind::from(surface));
        }
    }

    /// The text cursor moved: the list of words goes under it, not over it.
    fn popup_repositioned(&mut self, surface: PopupSurface) {
        let cursor = surface.text_input_rectangle();
        surface.set_location((cursor.loc.x, cursor.loc.y + cursor.size.h).into());
    }

    fn parent_geometry(&self, parent: &WlSurface) -> Rectangle<i32, Logical> {
        self.space
            .elements()
            .find(|w| w.wl_surface().as_deref() == Some(parent))
            .map(|w| w.geometry())
            .unwrap_or_default()
    }
}

/// What a focus change does: the window the layouts are followed to now (None under the lock screen), or nothing to do.
fn layout_change<W: PartialEq>(locked: bool, focused: Option<W>, followed: Option<&W>) -> Option<Option<W>> {
    let now = match (locked, focused) {
        (true, _) => None,
        (false, Some(window)) => Some(window),
        (false, None) => return None,
    };
    (now.as_ref() != followed).then_some(now)
}

/// The layout a window had, or the first: for a new window, or when there are fewer layouts now.
fn saved_layout(saved: Option<u32>, count: usize) -> u32 {
    saved.filter(|i| (*i as usize) < count).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_changes_no_windows_layout_and_the_lock_screen_puts_it_by() {
        assert_eq!(layout_change(false, Some(1), None), Some(Some(1)));
        assert_eq!(layout_change(false, Some(1), Some(&1)), None, "back from a panel");
        assert_eq!(layout_change(false, None, Some(&1)), None, "a panel, a bar, the desktop");
        assert_eq!(layout_change(false, Some(2), Some(&1)), Some(Some(2)));
        assert_eq!(layout_change(true, Some(1), Some(&1)), Some(None), "locked");
        assert_eq!(layout_change(true, None::<i32>, None), None);
    }

    #[test]
    fn a_new_window_has_the_first_layout_and_so_has_one_whose_layout_is_gone() {
        assert_eq!(saved_layout(None, 2), 0);
        assert_eq!(saved_layout(Some(1), 2), 1);
        assert_eq!(saved_layout(Some(2), 2), 0);
        assert_eq!(saved_layout(Some(1), 1), 0);
    }

    #[test]
    fn num_lock_bit_is_switched_alone() {
        assert_eq!(with_num_lock(0, 0x10, true), 0x10);
        assert_eq!(with_num_lock(0x10 | 0x2, 0x10, false), 0x2);
        assert_eq!(with_num_lock(0x2, 0x10, false), 0x2);
        assert_eq!(with_num_lock(0x10, 0x10, true), 0x10);
    }

    #[test]
    fn the_next_layout_goes_round_and_needs_two() {
        assert_eq!(next_layout_index(0, 0), None);
        assert_eq!(next_layout_index(0, 1), None);
        assert_eq!(next_layout_index(0, 2), Some(1));
        assert_eq!(next_layout_index(1, 2), Some(0));
        assert_eq!(next_layout_index(2, 3), Some(0));
    }

    #[test]
    fn the_keymap_of_the_settings_has_num_lock() {
        let k = Keyboard { layout: "us".into(), ..Default::default() };
        assert!(num_lock_bit(&k).is_some_and(|b| b.count_ones() == 1));
    }

    #[test]
    fn only_allowed_programs_may_type() {
        assert!(!allowed(false, false));
        assert!(allowed(true, false));
        assert!(allowed(false, true));
    }

    #[test]
    fn our_keymap_is_recognised_again() {
        let config = XkbConfig { layout: "us", ..Default::default() };
        let id = keymap_id(&config).unwrap();
        assert_eq!(keymap_id(&config), Some(id));
        assert_ne!(keymap_id(&XkbConfig { layout: "de", ..Default::default() }), Some(id));
    }
}
