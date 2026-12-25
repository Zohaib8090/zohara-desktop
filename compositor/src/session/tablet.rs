//! Tablet mode: when it is on, and what it does to windows.
//!
//! `[tablet] mode` is `auto` (the lid switch that libinput reports as SW_TABLET_MODE), `on` or `off`. A request on the
//! control socket (the quick settings tile) goes before the settings, until the switch moves or the settings change. In
//! tablet mode new normal windows open maximised (dialogs and windows of a fixed size not), title bars and their buttons
//! are larger (`Metrics::for_touch`), and the shell is told, so that the taskbar and quick settings are larger too. When
//! it ends, the windows it maximised go back. The built-in keyboard and touchpad are not handled here: libinput itself
//! sets them aside while the switch says the lid is folded back, and `on` alone never does.

use smithay::{desktop::Window, wayland::compositor::with_states, wayland::shell::xdg::SurfaceCachedState};

use crate::{state::State, windows};

/// What a request on the control socket asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    On,
    Off,
    /// The settings and the lid switch say again.
    Auto,
    Toggle,
}

impl Ask {
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "on" => Some(Self::On),
            "off" => Some(Self::Off),
            "auto" => Some(Self::Auto),
            "toggle" => Some(Self::Toggle),
            _ => None,
        }
    }
}

/// What tablet mode is at the moment.
#[derive(Debug, Default)]
pub struct Tablet {
    /// The device whose switch says the lid is folded back, while it does.
    pub folded: Option<String>,
    /// What a request chose, until the switch moves or the settings change.
    pub hand: Option<bool>,
    pub on: bool,
    /// The file the shell reads, as last written.
    written: Option<String>,
}

impl Tablet {
    pub fn ask(&mut self, ask: Ask) {
        self.hand = match ask {
            Ask::On => Some(true),
            Ask::Off => Some(false),
            Ask::Auto => None,
            Ask::Toggle => Some(!self.on),
        };
    }

    /// The lid switch moved: what was chosen by hand gives way.
    pub fn switched(&mut self, device: String, folded: bool) {
        self.folded = folded.then_some(device);
        self.hand = None;
    }

    /// A device went: if its switch said folded, nothing says so any more.
    pub fn device_gone(&mut self, device: &str) {
        if self.folded.as_deref() == Some(device) {
            self.folded = None;
        }
    }

    /// Whether tablet mode should be on, given the setting.
    pub fn wanted(&self, mode: &str) -> bool {
        self.hand.unwrap_or_else(|| tablet_on(mode, self.folded.is_some()))
    }
}

/// Whether tablet mode is on, given the setting and what the lid switch says.
pub fn tablet_on(mode: &str, switch_folded: bool) -> bool {
    match mode {
        "on" => true,
        "off" => false,
        _ => switch_folded,
    }
}

/// Whether a new window is one to maximise: not a dialog, and not one of a fixed size (a splash, a small tool).
pub fn opens_maximised(dialog: bool, least: (i32, i32), most: (i32, i32)) -> bool {
    let fixed = most.0 > 0 && most.1 > 0 && least == most;
    !dialog && !fixed
}

/// The file the shell reads: whether tablet mode is on, and whether there is a touchscreen.
fn state_text(on: bool, touch: bool) -> String {
    format!("tablet {}\ntouch {}\n", if on { "on" } else { "off" }, if touch { "yes" } else { "no" })
}

impl State {
    /// Called every round: enters or leaves tablet mode, and tells the shell.
    pub fn sync_tablet(&mut self) {
        let wanted = self.tablet.wanted(&self.config.tablet.mode);
        if wanted != self.tablet.on {
            self.tablet.on = wanted;
            eprintln!("zohara-session: tablet mode {}", if wanted { "on" } else { "off" });
            if self.frames.set_tablet(wanted) {
                self.refit();
            }
            if !wanted {
                self.leave_tablet();
            }
        }
        let text = state_text(self.tablet.on, self.text_input.touch_devices > 0);
        if self.tablet.written.as_deref() != Some(text.as_str()) {
            self.write_file("zohara-tablet", &text);
            self.tablet.written = Some(text);
        }
    }

    /// A new window in tablet mode opens maximised. Called before its first configure.
    pub fn maximise_for_tablet(&mut self, window: &Window) {
        if !self.tablet.on || windows::mode(window) != windows::Mode::Normal {
            return;
        }
        let Some(toplevel) = window.toplevel() else { return };
        let (least, most) = with_states(toplevel.wl_surface(), |states| {
            let mut cached = states.cached_state.get::<SurfaceCachedState>();
            let sizes = cached.current();
            ((sizes.min_size.w, sizes.min_size.h), (sizes.max_size.w, sizes.max_size.h))
        });
        if opens_maximised(toplevel.parent().is_some(), least, most) {
            self.maximize(window);
            windows::set_by_tablet(window, true);
        }
    }

    /// The windows tablet mode maximised go back to their earlier size, wherever they are.
    fn leave_tablet(&mut self) {
        let all: Vec<Window> = self.space.elements().chain(self.minimized.iter()).chain(self.parked.iter()).cloned().collect();
        for window in all {
            if windows::take_by_tablet(&window) && windows::is_or_was_maximised(&window) {
                self.unmaximize(&window);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_follows_the_lid_switch_and_on_and_off_do_not() {
        assert!(tablet_on("auto", true));
        assert!(!tablet_on("auto", false));
        assert!(tablet_on("on", false));
        assert!(!tablet_on("off", true));
    }

    #[test]
    fn a_request_goes_before_the_settings_until_the_switch_moves() {
        let mut tablet = Tablet::default();
        assert!(!tablet.wanted("auto"));
        tablet.ask(Ask::Toggle);
        assert!(tablet.wanted("auto") && tablet.wanted("off"));
        tablet.on = true;
        tablet.ask(Ask::Toggle);
        assert!(!tablet.wanted("on"));
        tablet.switched("sw".into(), true);
        assert!(tablet.wanted("auto"), "the switch moved: the hand's choice is gone");
        tablet.ask(Ask::Off);
        assert!(!tablet.wanted("auto"));
        tablet.ask(Ask::Auto);
        assert!(tablet.wanted("auto"));
        tablet.device_gone("another");
        assert!(tablet.wanted("auto"));
        tablet.device_gone("sw");
        assert!(!tablet.wanted("auto"));
    }

    #[test]
    fn dialogs_and_windows_of_a_fixed_size_are_not_maximised() {
        assert!(opens_maximised(false, (0, 0), (0, 0)));
        assert!(opens_maximised(false, (200, 100), (0, 0)));
        assert!(!opens_maximised(true, (0, 0), (0, 0)));
        assert!(!opens_maximised(false, (400, 300), (400, 300)));
    }

    #[test]
    fn the_shell_is_told_both_facts() {
        assert_eq!(state_text(true, false), "tablet on\ntouch no\n");
        assert_eq!(state_text(false, true), "tablet off\ntouch yes\n");
        assert_eq!(Ask::parse("toggle"), Some(Ask::Toggle));
        assert_eq!(Ask::parse("maybe"), None);
    }
}
