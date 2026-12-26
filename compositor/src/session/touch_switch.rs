//! Switching the touch screen off. The quick settings tile 'Touch screen', the `touchscreen-toggle` shortcut (no key by
//! default) and `touchscreen on|off|toggle` on the control socket choose for this session. `[touchscreen] enabled` in
//! the settings decides at sign-in, and again whenever its value changes (the choice made by hand is then dropped).
//!
//! Off drops every touch from the touch screens: the libinput device is disabled where it can be, and `process_input_event`
//! drops the touches that still come. Touchpad, mouse and pen are never touched. Off is refused when there is no mouse,
//! touchpad or keyboard to use instead, and ignored while tablet mode is on (the screen is the only way to type then);
//! both are decided by `wanted`. The state the shell reads is kept in `zohara-touchscreen` under the runtime directory.

use crate::state::State;

/// Whether touches from the touch screens count: `setting` is `[touchscreen] enabled`, `hand` what was chosen for this
/// session (None: nothing chosen), `tablet` whether tablet mode is on and `has_other_input` whether a mouse, a touchpad
/// or a keyboard is there. Off is ignored in tablet mode and refused without another way to point or type.
pub fn wanted(setting: bool, hand: Option<bool>, tablet: bool, has_other_input: bool) -> bool {
    let on = hand.unwrap_or(setting);
    on || tablet || !has_other_input
}

/// The choice made by hand lasts until the settings' value changes: then the settings decide again.
pub fn hand_after(hand: Option<bool>, seen: Option<bool>, setting: bool) -> Option<bool> {
    match seen {
        Some(before) if before != setting => None,
        _ => hand,
    }
}

/// The file the shell reads: `on yes|no` and `present yes|no`.
pub fn state_text(on: bool, present: bool) -> String {
    let yes_no = |b: bool| if b { "yes" } else { "no" };
    format!("on {}\npresent {}\n", yes_no(on), yes_no(present))
}

/// The touch screen's state for this session.
#[derive(Debug, Default)]
pub struct Touch {
    /// What a request chose, until the settings' value changes.
    pub hand: Option<bool>,
    /// The settings' value the hand choice was made under (None until the first round).
    pub seen: Option<bool>,
    /// Off as it is applied now: touches are dropped and the devices are disabled where they can be.
    pub off: bool,
    /// The state file as last written.
    written: Option<String>,
}

impl State {
    /// Whether the touch screen should be on now, from the settings, the choice by hand, tablet mode and the other inputs.
    pub fn touch_screen_wanted(&self) -> bool {
        wanted(self.config.touchscreen.enabled, self.touch.hand, self.tablet.on, self.touch_has_other_input())
    }

    /// Called every round: applies a change of the state (drops the fingers that are down when it goes off, sets the
    /// devices again) and tells the shell.
    pub fn sync_touchscreen(&mut self) {
        let setting = self.config.touchscreen.enabled;
        self.touch.hand = hand_after(self.touch.hand, self.touch.seen, setting);
        self.touch.seen = Some(setting);
        let off = !self.touch_screen_wanted();
        if off != self.touch.off {
            self.touch.off = off;
            if off {
                // a finger down when it goes off is taken back, as a cancelled touch: no drag and no key is left held
                self.gesture.edge = None;
                self.end_colour_pick();
                self.pick_cancel_touch();
                self.cancel_touches();
            }
            self.configure_devices();
        }
        let text = state_text(!self.touch.off, self.has_touch_screen());
        if self.touch.written.as_deref() != Some(text.as_str()) {
            self.write_file("zohara-touchscreen", &text);
            self.touch.written = Some(text);
        }
    }

    /// The touch screen tile, the shortcut and the control socket: on, off, or the other way round (None). Off is refused
    /// with a card when no mouse, touchpad or keyboard is there; with no touch screen nothing happens.
    pub fn set_touchscreen(&mut self, want: Option<bool>) {
        if !self.has_touch_screen() {
            return;
        }
        let before = self.touch_screen_wanted();
        let want = want.unwrap_or(!before);
        if !want && !self.touch_has_other_input() {
            self.touchscreen_notice("refused");
            return;
        }
        self.touch.hand = Some(want);
        self.sync_touchscreen();
        let after = self.touch_screen_wanted();
        if after != before {
            self.touchscreen_notice(if after { "on" } else { "off" });
        }
    }

    /// The card of a change, when the settings want cards and the screen is not locked.
    fn touchscreen_notice(&mut self, word: &str) {
        if self.config.notices.touchscreen && !self.lock.locked {
            self.spawn(&format!("exec zohara-shell --notice touchscreen {word}"));
        }
    }
}

/// Without a real screen there are no devices of our own: no touch screen to switch.
#[cfg(not(feature = "drm"))]
impl State {
    fn has_touch_screen(&self) -> bool {
        false
    }

    fn touch_has_other_input(&self) -> bool {
        true
    }

    fn configure_devices(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_decide_unless_a_choice_is_made_by_hand() {
        assert!(wanted(true, None, false, true));
        assert!(!wanted(false, None, false, true));
        assert!(wanted(false, Some(true), false, true));
        assert!(!wanted(true, Some(false), false, true));
    }

    #[test]
    fn off_is_ignored_in_tablet_mode_and_refused_without_another_way_to_point_or_type() {
        // tablet mode: the touch screen stays on, whatever was asked
        assert!(wanted(true, Some(false), true, true));
        assert!(wanted(false, None, true, true));
        // no mouse, touchpad or keyboard: refused, so it stays on
        assert!(wanted(true, Some(false), false, false));
        assert!(wanted(false, None, false, false), "a settings value of off is also not allowed with no other input");
        // another input there: off is what it is
        assert!(!wanted(true, Some(false), false, true));
    }

    #[test]
    fn a_hand_choice_is_dropped_when_the_settings_value_changes() {
        assert_eq!(hand_after(Some(false), Some(true), true), Some(false), "same settings value: the choice stays");
        assert_eq!(hand_after(Some(false), Some(true), false), None, "settings changed to off: the settings decide");
        assert_eq!(hand_after(Some(true), Some(false), true), None);
        assert_eq!(hand_after(Some(true), None, true), Some(true), "the first round keeps a choice made before it");
    }

    #[test]
    fn the_state_file_says_on_and_present() {
        assert_eq!(state_text(true, true), "on yes\npresent yes\n");
        assert_eq!(state_text(false, false), "on no\npresent no\n");
    }
}
