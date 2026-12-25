//! The on-screen keyboard's keys: the labels of the layout in use, and the keys sent to the program in use.
//!
//! The keys go through the virtual keyboard protocol on the keys connection the compositor made (`shell_parts::guard`,
//! the shell's standard output). The compositor offers that protocol to that connection alone, so no other program of
//! the person, and no other connection of the shell, can send keys. The keyboard sends no keymap of its own: it asks for
//! the compositor's ("no keymap"), so a key types what the same key of the real keyboard types, and nothing about the
//! person's layouts, options or locks changes. The labels are xkb's for the layout the compositor names. Keys sent while
//! the screen is locked are dropped by the compositor.

use std::{
    fs::File,
    os::{
        fd::{AsFd, OwnedFd},
        unix::net::UnixStream,
    },
    time::Instant,
};

use shell_model::osk::Event;
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_registry, wl_seat::WlSeat},
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1, zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};
use xkbcommon::xkb;

/// The longest label a key shows; a layout can name a key with more.
const LABEL_CHARS: usize = 4;

/// One layout's keymap, compiled by xkb from its code ("us", "pk"; empty for the system's own layout) and variant.
pub struct Layout {
    code: String,
    variant: String,
    keymap: xkb::Keymap,
}

impl Layout {
    /// None when xkb cannot build a keymap for that code.
    pub fn new(code: &str, variant: &str) -> Option<Self> {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_names(&context, "", "", code, variant, None, xkb::KEYMAP_COMPILE_NO_FLAGS)?;
        Some(Self { code: code.to_owned(), variant: variant.to_owned(), keymap })
    }

    /// Whether this is the keymap of that code and variant.
    pub fn is(&self, code: &str, variant: &str) -> bool {
        self.code == code && self.variant == variant
    }

    /// Whether the right Alt key of this layout is AltGr, so that there is a third level to type.
    pub fn third_level(&self) -> bool {
        let right_alt = xkb::Keycode::new(shell_model::osk::code::RALT + 8);
        self.keymap.key_get_syms_by_level(right_alt, 0, 0).first().is_some_and(|sym| xkb::keysym_get_name(*sym) == "ISO_Level3_Shift")
    }

    /// What the key of an evdev code types in this layout, unshifted or with Shift, with or without AltGr, as xkb names
    /// it. Empty where the key types nothing (a control character, or no symbol at all). A key with no third level
    /// types with AltGr what it types without it.
    pub fn label(&self, evdev: u32, shifted: bool, altgr: bool) -> String {
        // xkb counts keycodes from 8 above the evdev codes
        let key = xkb::Keycode::new(evdev + 8);
        let level = u32::from(shifted) + 2 * u32::from(altgr);
        let level = if level < self.keymap.num_levels_for_key(key, 0) { level } else { u32::from(shifted) };
        let Some(&sym) = self.keymap.key_get_syms_by_level(key, 0, level).first() else {
            return String::new();
        };
        if let Some(mark) = dead_mark(&xkb::keysym_get_name(sym)) {
            return mark.to_owned();
        }
        let text: String = xkb::keysym_to_utf8(sym).chars().filter(|c| !c.is_control()).take(LABEL_CHARS).collect();
        if text.trim().is_empty() { String::new() } else { text }
    }
}

/// The mark on a dead key (one that waits for a letter), which types nothing by itself.
fn dead_mark(name: &str) -> Option<&'static str> {
    Some(match name {
        "dead_grave" => "`",
        "dead_acute" => "\u{b4}",
        "dead_circumflex" => "^",
        "dead_tilde" => "~",
        "dead_diaeresis" => "\u{a8}",
        "dead_cedilla" => "\u{b8}",
        "dead_abovering" => "\u{b0}",
        "dead_caron" => "\u{2c7}",
        _ => return None,
    })
}

/// The virtual keyboard's client state: nothing is kept, the protocol only takes requests.
#[derive(Default)]
struct Bound;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Bound {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

wayland_client::delegate_noop!(Bound: ignore WlSeat);
wayland_client::delegate_noop!(Bound: ignore ZwpVirtualKeyboardManagerV1);
wayland_client::delegate_noop!(Bound: ignore ZwpVirtualKeyboardV1);

/// The keys connection and the virtual keyboard on it.
pub struct Keys {
    connection: Connection,
    keyboard: ZwpVirtualKeyboardV1,
    start: Instant,
}

impl Keys {
    /// Takes the keys connection and asks for the compositor's keymap. Err says why the keys cannot be used.
    pub fn start(fd: OwnedFd) -> Result<Self, String> {
        let connection = Connection::from_socket(UnixStream::from(fd)).map_err(|e| format!("keys connection: {e}"))?;
        let (globals, mut queue) = registry_queue_init::<Bound>(&connection).map_err(|e| format!("keys registry: {e}"))?;
        let qh = queue.handle();
        let seat: WlSeat = globals.bind(&qh, 1..=9, ()).map_err(|e| format!("keys: no seat: {e}"))?;
        let manager: ZwpVirtualKeyboardManagerV1 =
            globals.bind(&qh, 1..=1, ()).map_err(|e| format!("keys: no virtual keyboard: {e}"))?;
        let keyboard = manager.create_virtual_keyboard(&seat, &qh, ());
        // format 0 is "no keymap": the seat's own is used. The protocol wants a file all the same
        let nothing = File::open("/dev/null").map_err(|e| format!("keys: {e}"))?;
        keyboard.keymap(0, nothing.as_fd(), 0);
        queue.roundtrip(&mut Bound).map_err(|e| format!("keys: {e}"))?;
        Ok(Self { connection, keyboard, start: Instant::now() })
    }

    /// Sends a press's key events to the program in use, in order, and sends them now.
    pub fn send(&mut self, events: &[Event]) {
        // milliseconds since the keys began, as the protocol counts them (wrapping)
        let time = u32::try_from(self.start.elapsed().as_millis() & u128::from(u32::MAX)).unwrap_or(0);
        for event in events {
            // the protocol's key state: 0 released, 1 pressed
            self.keyboard.key(time, event.code, u32::from(event.down));
        }
        let _ = self.connection.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_of_a_layout_are_labelled_by_xkb_and_shift_changes_them() {
        let Some(us) = Layout::new("us", "") else {
            // no xkb in this test environment: nothing to check
            return;
        };
        assert_eq!(us.label(16, false, false), "q");
        assert_eq!(us.label(16, true, false), "Q");
        assert_eq!(us.label(2, false, false), "1");
        assert_eq!(us.label(2, true, false), "!");
        assert_eq!(us.label(28, false, false), "", "enter types no character");
        assert!(us.is("us", ""));
        assert!(!us.is("us", "dvorak"));
        assert!(!us.third_level());
        let german = Layout::new("de", "").expect("xkb has us, so it has de");
        assert!(german.third_level());
        assert_eq!(german.label(16, false, true), "@", "AltGr and q");
        assert_eq!(german.label(16, false, false), "q");
        let dvorak = Layout::new("us", "dvorak").expect("xkb has us, so it has its dvorak");
        assert_eq!(dvorak.label(17, false, false), ",", "the variant changes the labels");
    }
}
