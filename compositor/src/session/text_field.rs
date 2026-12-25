//! What the on-screen keyboard needs to come by itself (step 2): the text field in focus (`text-input-v3`: an id and
//! whether it takes a secret, a password or a PIN), the last input (a finger, a key or a pointer) and whether a touch
//! screen is there. They are written to `zohara-text-input-<display>` in the runtime directory, a few lines the shell
//! reads (`shell-model/src/osk_auto.rs`). Only the field's number goes out: never what is typed.
//!
//! A key counts when it is typed into a program from a real keyboard (`input.rs`), not a modifier alone, not a shortcut's,
//! and not from the on-screen keyboard (its keys are a virtual keyboard's).

use smithay::{
    backend::input::{Device, DeviceCapability, InputBackend, InputEvent},
    reexports::{
        wayland_protocols::wp::text_input::zv3::server::zwp_text_input_v3::{ContentHint, ContentPurpose},
        wayland_server::{Resource, backend::ObjectId, protocol::wl_surface::WlSurface},
    },
    wayland::{
        input_method::InputMethodSeat,
        text_input::{TextInputActivation, TextInputSeat},
    },
};

use crate::state::State;

/// The last input seen: a finger on a touch screen, a key on a keyboard, or a pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Input {
    Finger,
    Key,
    #[default]
    Pointer,
}

impl Input {
    fn word(self) -> &'static str {
        match self {
            Self::Finger => "finger",
            Self::Key => "key",
            Self::Pointer => "pointer",
        }
    }
}

/// The text field in focus.
pub struct Field {
    /// The surface it is in: once the keyboard is elsewhere the field is gone, whether or not its program says so.
    surface: WlSurface,
    /// Its number, told to the shell. A new one each time a field takes the focus.
    number: u64,
    /// A password or a PIN.
    secret: bool,
}

#[derive(Default)]
pub struct Tracker {
    field: Option<Field>,
    /// The text inputs of the program with the keyboard that were told so.
    told: Vec<ObjectId>,
    /// The number of the last field.
    count: u64,
    pub last_input: Input,
    /// Touch devices plugged in (a touch screen counts; a touchpad does not).
    pub touch_devices: usize,
    /// The text last written, so that the file is written only when it changes.
    pub written: Option<String>,
}

impl Tracker {
    /// Whether the text field in focus takes a password or a PIN.
    pub fn secret(&self) -> bool {
        self.field.as_ref().is_some_and(|f| f.secret)
    }
}

/// The number of a field a program has just enabled. `current` is the field in focus before it: the same surface enabling
/// again (GTK does on a tap) is the same field; anything else is the next number.
pub fn field_number<S: PartialEq>(current: Option<(&S, u64)>, surface: &S, count: &mut u64) -> u64 {
    match current {
        Some((before, number)) if before == surface => number,
        _ => {
            *count += 1;
            *count
        }
    }
}

/// The file's text. `mode` is `[keyboard] on_screen`; `field` is the id and whether it is secret.
pub fn facts_text(mode: &str, touch: bool, last: Input, field: Option<(&str, bool)>) -> String {
    let field = match field {
        Some((id, true)) => format!("field {id} secret"),
        Some((id, false)) => format!("field {id} normal"),
        None => "field none".to_owned(),
    };
    format!("on-screen {mode}\ntouch {}\nlast {}\n{field}\n", if touch { "yes" } else { "no" }, last.word())
}

/// Whether a field takes a secret: a password or a PIN, or one its program marks as hidden or sensitive. Nothing about
/// its keys is shown or logged then.
pub fn is_secret(content: Option<(ContentHint, ContentPurpose)>) -> bool {
    content.is_some_and(|(hint, purpose)| {
        matches!(purpose, ContentPurpose::Password | ContentPurpose::Pin)
            || hint.intersects(ContentHint::HiddenText | ContentHint::SensitiveData)
    })
}

impl TextInputActivation for State {
    fn activated(&mut self, content: Option<(ContentHint, ContentPurpose)>) {
        let Some(surface) = self.seat.text_input().focus() else { return };
        let tracker = &mut self.text_input;
        let current = tracker.field.as_ref().map(|f| (&f.surface, f.number));
        let number = field_number(current, &surface, &mut tracker.count);
        tracker.field = Some(Field { surface, number, secret: is_secret(content) });
    }

    fn deactivated(&mut self) {
        self.text_input.field = None;
    }
}

impl State {
    /// Called for each input event, before it is handled: the last input, and the touch devices plugged in.
    pub fn note_input<I: InputBackend>(&mut self, event: &InputEvent<I>) {
        match event {
            InputEvent::TouchDown { .. } => self.text_input.last_input = Input::Finger,
            InputEvent::PointerMotion { .. }
            | InputEvent::PointerMotionAbsolute { .. }
            | InputEvent::PointerButton { .. }
            | InputEvent::PointerAxis { .. } => self.text_input.last_input = Input::Pointer,
            InputEvent::DeviceAdded { device } if device.has_capability(DeviceCapability::Touch) => self.text_input.touch_devices += 1,
            InputEvent::DeviceRemoved { device } if device.has_capability(DeviceCapability::Touch) => {
                self.text_input.touch_devices = self.text_input.touch_devices.saturating_sub(1);
            }
            _ => {}
        }
    }

    /// The keyboard went to another surface: Smithay has just told every text input its program has.
    pub fn note_told_text_inputs(&mut self) {
        let mut told = Vec::new();
        self.seat.text_input().with_focused_text_input(|input, _| told.push(input.id()));
        self.text_input.told = told;
    }

    /// Tells a text input that was made after its program got the keyboard (a window that opens with the cursor in a
    /// field) that it has the keyboard. Smithay does this only while an input method runs. Each is told once.
    fn tell_new_text_inputs(&mut self) {
        let by_smithay = self.seat.input_method().has_instance();
        let told = &mut self.text_input.told;
        self.seat.text_input().with_focused_text_input(|input, surface| {
            if !told.contains(&input.id()) {
                if !by_smithay {
                    input.enter(surface);
                }
                told.push(input.id());
            }
        });
    }

    /// Called each round: the facts for the shell's on-screen keyboard, written when they change.
    pub fn sync_text_input_file(&mut self) {
        self.tell_new_text_inputs();
        // a program that lost the keyboard cannot take its field back itself: Smithay drops what it then says
        let focus = self.seat.text_input().focus();
        if self.text_input.field.as_ref().is_some_and(|f| focus.as_ref() != Some(&f.surface)) {
            self.text_input.field = None;
        }
        let id = self.text_input.field.as_ref().map(|f| (format!("f{}", f.number), f.secret));
        let field = id.as_ref().map(|(id, secret)| (id.as_str(), *secret));
        let text = facts_text(&self.config.keyboard.on_screen, self.text_input.touch_devices > 0, self.text_input.last_input, field);
        if self.text_input.written.as_deref() != Some(text.as_str()) {
            self.write_file("zohara-text-input", &text);
            self.text_input.written = Some(text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_facts_are_written_one_a_line() {
        assert_eq!(
            facts_text("auto", true, Input::Finger, Some(("s12", false))),
            "on-screen auto\ntouch yes\nlast finger\nfield s12 normal\n"
        );
        assert_eq!(
            facts_text("never", false, Input::Key, Some(("s3", true))),
            "on-screen never\ntouch no\nlast key\nfield s3 secret\n"
        );
        assert_eq!(facts_text("always", false, Input::Pointer, None), "on-screen always\ntouch no\nlast pointer\nfield none\n");
    }

    #[test]
    fn a_password_and_a_pin_are_secret_and_nothing_else_is() {
        assert!(is_secret(Some((ContentHint::None, ContentPurpose::Password))));
        assert!(is_secret(Some((ContentHint::None, ContentPurpose::Pin))));
        assert!(!is_secret(Some((ContentHint::None, ContentPurpose::Normal))));
        assert!(!is_secret(Some((ContentHint::None, ContentPurpose::Email))));
        assert!(!is_secret(None));
        // some programs say so with a hint only
        assert!(is_secret(Some((ContentHint::HiddenText, ContentPurpose::Normal))));
        assert!(is_secret(Some((ContentHint::SensitiveData | ContentHint::Spellcheck, ContentPurpose::Normal))));
        assert!(!is_secret(Some((ContentHint::Spellcheck, ContentPurpose::Normal))));
    }

    #[test]
    fn a_field_keeps_its_number_only_while_it_stays_enabled() {
        let mut count = 0;
        let first = field_number(None, &"one", &mut count);
        assert_eq!(field_number(Some((&"one", first)), &"one", &mut count), first, "enabled again");
        let other = field_number(Some((&"one", first)), &"two", &mut count);
        assert_ne!(other, first);
        assert_ne!(field_number(None, &"two", &mut count), other, "disabled, then a field again");
    }

    #[test]
    fn the_last_input_starts_as_a_pointer() {
        assert_eq!(Input::default(), Input::Pointer);
    }
}
