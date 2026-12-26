//! The power button and the lid: what each setting does. The compositor acts on the power button only while it holds
//! logind's block for it (`sleep.rs`), so logind and the compositor never both act. A press that lights the screens
//! only wakes them.

use crate::state::State;

/// `[power] power_button`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerButton {
    /// Suspend (the lock comes first, as for any sleep).
    Sleep,
    /// Hibernate, or suspend where the machine cannot (the lock comes first).
    Hibernate,
    /// The shell's power menu.
    Menu,
    /// Lock the screen.
    Lock,
    /// Ask logind to power off.
    Shutdown,
    Nothing,
}

impl PowerButton {
    pub fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "sleep" => Self::Sleep,
            "hibernate" => Self::Hibernate,
            "menu" => Self::Menu,
            "lock" => Self::Lock,
            "shutdown" => Self::Shutdown,
            "nothing" => Self::Nothing,
            _ => return None,
        })
    }
}

/// `[power] lid_close`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LidClose {
    /// Suspend, as before (not with a second screen lit).
    Sleep,
    /// Lock, and switch the screens off (not with a second screen lit: the panel goes dark as before).
    Lock,
    Nothing,
}

impl LidClose {
    pub fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "sleep" => Self::Sleep,
            "lock" => Self::Lock,
            "nothing" => Self::Nothing,
            _ => return None,
        })
    }
}

/// What a press of the power button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Sleep,
    Hibernate,
    Menu,
    Lock,
    Shutdown,
    Nothing,
}

/// `woke`: this press lit the screens that were off, so it does nothing else. While locked only the two kinds of sleep are allowed.
pub fn button_effect(choice: PowerButton, locked: bool, woke: bool) -> Effect {
    if woke {
        return Effect::Nothing;
    }
    match (choice, locked) {
        (PowerButton::Sleep, _) => Effect::Sleep,
        (PowerButton::Hibernate, _) => Effect::Hibernate,
        (PowerButton::Menu, false) => Effect::Menu,
        (PowerButton::Lock, false) => Effect::Lock,
        (PowerButton::Shutdown, false) => Effect::Shutdown,
        _ => Effect::Nothing,
    }
}

impl State {
    /// The power button was pressed. Nothing happens unless logind's block for it is ours, nor right after a wake.
    pub fn power_button(&mut self) {
        if !self.holds_power_key() || self.sleeping_or_just_woke() {
            return;
        }
        match button_effect(self.config.power.button(), self.lock.locked, self.idle.woke) {
            Effect::Sleep => self.suspend(false),
            Effect::Hibernate => self.hibernate_or_suspend(),
            Effect::Menu => self.spawn("exec zohara-shell --toggle power-menu"),
            Effect::Lock => self.start_locker(),
            Effect::Shutdown => self.power_off(),
            Effect::Nothing => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_button_setting_has_its_effect_locked_and_unlocked() {
        use Effect as E;
        use PowerButton as B;
        let table = [
            (B::Sleep, false, E::Sleep),
            (B::Sleep, true, E::Sleep),
            (B::Hibernate, false, E::Hibernate),
            (B::Hibernate, true, E::Hibernate),
            (B::Menu, false, E::Menu),
            (B::Menu, true, E::Nothing),
            (B::Lock, false, E::Lock),
            (B::Lock, true, E::Nothing),
            (B::Shutdown, false, E::Shutdown),
            (B::Shutdown, true, E::Nothing),
            (B::Nothing, false, E::Nothing),
            (B::Nothing, true, E::Nothing),
        ];
        for (choice, locked, effect) in table {
            assert_eq!(button_effect(choice, locked, false), effect, "{choice:?} locked={locked}");
        }
    }

    #[test]
    fn a_press_that_woke_the_screens_only_wakes_them() {
        for choice in [PowerButton::Sleep, PowerButton::Hibernate, PowerButton::Menu, PowerButton::Lock, PowerButton::Shutdown, PowerButton::Nothing] {
            assert_eq!(button_effect(choice, false, true), Effect::Nothing, "{choice:?}");
            assert_eq!(button_effect(choice, true, true), Effect::Nothing, "{choice:?} locked");
        }
    }

    #[test]
    fn the_words_are_the_ones_the_settings_file_names() {
        assert_eq!(PowerButton::parse("shutdown"), Some(PowerButton::Shutdown));
        assert_eq!(PowerButton::parse("hibernate"), Some(PowerButton::Hibernate));
        assert_eq!(PowerButton::parse("off"), None);
        assert_eq!(LidClose::parse("lock"), Some(LidClose::Lock));
        assert_eq!(LidClose::parse("menu"), None, "the power button's word is not the lid's");
    }
}
