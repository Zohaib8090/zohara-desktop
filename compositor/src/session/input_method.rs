//! Typing done by another program: an input method (`fcitx5`, say) or an on-screen keyboard. Programs with a text box
//! speak `text-input-v3`; the input method speaks `input-method-v2` and may also use `virtual-keyboard-v1`.
//!
//! Such a program can read and write everything typed, so only one the compositor started for it
//! (`ZOHARA_INPUT_METHOD`) is offered those two protocols, or all with `ZOHARA_ALLOW_INPUT_METHOD=1`. While the screen
//! is locked it gets nothing and can do nothing: no text box is in focus for it (`cut_off_typing`), its hold on the
//! keyboard is undone before a key is read (`input.rs`) and its virtual keys are dropped.

use smithay::{
    backend::input::{Event, InputEvent, KeyState, KeyboardKeyEvent},
    desktop::{PopupKind, PopupManager},
    input::keyboard::{FilterResult, KeymapFile, KeymapFileId, XkbConfig, xkb},
    reexports::wayland_server::{Client, DisplayHandle, protocol::wl_surface::WlSurface},
    utils::{Logical, Rectangle, SERIAL_COUNTER},
    wayland::{
        input_method::{InputMethodHandler, InputMethodManagerState, InputMethodSeat, PopupSurface},
        seat::WaylandFocus,
        text_input::{TextInputActivation, TextInputManagerState, TextInputSeat},
        virtual_keyboard::{
            VirtualKeyboardBackend, VirtualKeyboardDevice, VirtualKeyboardHandler, VirtualKeyboardManagerState,
            VirtualKeyboardSpecialEvent,
        },
    },
};

use crate::state::{ClientState, State};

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
            _virtual_keyboard: VirtualKeyboardManagerState::new::<State, _>(dh, may_type),
            ours: None,
            foreign: None,
            set_modifiers: false,
            to_start: true,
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
        let mut command = std::process::Command::new(program);
        command.args(words);
        self.spawn_on_own_connection(command, ClientState { input_method: true, ..Default::default() }, false, "start the input method");
    }

    /// The settings' keyboard layout, put on the keyboard.
    pub fn apply_keyboard_layout(&mut self) {
        let k = self.config.keyboard.clone();
        let keyboard = self.seat.get_keyboard().unwrap();
        // an empty layout means the system's own (XKB_DEFAULT_LAYOUT)
        let xkb = XkbConfig {
            layout: &k.layout,
            variant: &k.variant,
            options: (!k.options.is_empty()).then(|| k.options.clone()),
            ..Default::default()
        };
        let id = keymap_id(&xkb);
        match keyboard.set_xkb_config(self, xkb) {
            Ok(()) => {
                self.typing.ours = id;
                self.typing.foreign = None;
                self.typing.set_modifiers = false;
            }
            Err(e) => eprintln!("zohara-session: this keyboard layout is not known, the old one stays: {e}"),
        }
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
            if self.seat.input_method().has_instance() {
                text_input.leave();
            }
            text_input.set_focus(None);
        }
    }

    /// The keycodes of a virtual keyboard mean what its own keymap says.
    fn use_keymap_of(&mut self, device: &VirtualKeyboardDevice) {
        let Some(keymap) = device.keymap() else { return };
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

impl TextInputActivation for State {}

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

#[cfg(test)]
mod tests {
    use super::*;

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
