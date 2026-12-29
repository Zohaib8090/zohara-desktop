//! Putting the settings to work, at the start and whenever the file changes.

use std::time::Duration;

use smithay::{
    output::Scale,
    reexports::calloop::timer::{TimeoutAction, Timer},
};

use crate::{config, state::State};

/// How often the file is looked at.
const LOOK: Duration = Duration::from_secs(1);

/// Plasma allows finer steps than a quarter: the nearest size we have.
fn nearest_scale(wanted: f64) -> Option<f64> {
    wanted.is_finite().then(|| ((wanted * 4.0).round() / 4.0).clamp(1.0, 3.0))
}

/// Whole sizes are announced as whole numbers, so programs that know nothing finer draw them exactly.
pub fn output_scale(scale: f64) -> Scale {
    if scale.fract() == 0.0 { Scale::Integer(scale as i32) } else { Scale::Fractional(scale) }
}

impl State {
    pub fn watch_settings(&mut self) {
        // also when there is no settings file to read
        self.say_settings(None);
        self.read_settings();
        self.recall_text_size();
        self.recall_access();
        #[cfg(feature = "drm")]
        self.recall_screens();
        self.start_num_lock();
        // the keys as they are now: no notice of the start, and the first change is named
        self.name_lock_keys();
        let added = self.handle.insert_source(Timer::from_duration(LOOK), |_, _, state| {
            state.read_settings();
            TimeoutAction::ToDuration(LOOK)
        });
        if let Err(e) = added {
            eprintln!("zohara-session: changes to the settings file will not be noticed: {e}");
        }
    }

    fn read_settings(&mut self) {
        match self.config_source.changed() {
            Ok(Some(config)) => {
                // the file says what is wanted again once it says something new about it
                if config.night_light != self.config.night_light {
                    self.night_switched = None;
                    // and the schedule is looked at anew, at once: not a change by the clock
                    self.night_sched = None;
                    self.night_checked = None;
                }
                // the file says what tablet mode is again once it says something new about it
                if config.tablet != self.config.tablet {
                    self.tablet.hand = None;
                }
                // a changed [recording] wins over what was last chosen on the toolbar or in quick settings
                if config.recording != self.config.recording {
                    self.record_settings_changed(&config.recording);
                }
                // the desktops follow the settings, and what was chosen by hand for them when the settings say the same
                if self.layout.source.as_ref() != Some(&config.desktops) {
                    self.apply_desktops(&config.desktops);
                }
                // the filter follows the file when the file's choice changes; a shortcut's choice stays until then
                if config.accessibility.colour_filter != self.config.accessibility.colour_filter {
                    self.colour_filter.set(config.accessibility.colour_filter);
                }
                // a changed settings file says what animations are, and the page's choice gives way
                if (config.appearance.animations != Some(false)) != (self.config.appearance.animations != Some(false)) {
                    self.animations_hand = None;
                }
                let before = std::mem::replace(&mut self.config, config);
                self.access.follow(&before.accessibility, &self.config.accessibility);
                self.access_switched();
                // a choice the file now overrules is not kept for the next start either
                self.settle_access();
                // open windows that a rule now hides are hidden at once
                self.mark_hidden_from_capture();
                self.apply_settings();
                self.say_settings(None);
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("zohara-session: settings not used, the old ones stay. {e}");
                self.say_settings(Some(&e));
            }
        }
    }

    /// The size chosen for everything on screen: `ZOHARA_SCALE` for one start, else the settings, else
    /// `ZOHARA_DEFAULT_SCALE` (which the login script takes from Plasma's screen settings). None when nothing chooses:
    /// then each screen's own DPI decides (see `screens::dpi_scale`).
    pub fn chosen_scale(&self) -> Option<f64> {
        let from = |name: &str| std::env::var(name).ok().and_then(|s| s.parse::<f64>().ok());
        from("ZOHARA_SCALE")
            .filter(|s| config::usable_scale(*s))
            .or_else(|| self.config.display.scale.map(config::Number::value))
            .or_else(|| from("ZOHARA_DEFAULT_SCALE").and_then(nearest_scale))
    }

    pub fn terminal(&self) -> String {
        std::env::var("ZOHARA_TERMINAL").ok().or_else(|| self.config.programs.terminal.clone()).unwrap_or_else(|| "foot".into())
    }

    fn apply_settings(&mut self) {
        // a changed setting shows the pointer again, so that a new hiding time starts from here
        self.pointer_used();
        self.apply_text_size();
        crate::animation::set_speed(self.config.appearance.animation_speed.map(config::Number::value));
        self.cursors.borrow_mut().set_theme(self.config.mouse.pointer_theme.as_deref());
        crate::dim::set_window_strength(self.config.appearance.dim_strength);
        let look = &self.config.appearance;
        crate::animation::set_ways(crate::animation::Ways { open: look.open_animation, close: look.close_animation, minimise: look.minimise_animation.unwrap_or(crate::animation::Way::ToButton) });
        // the keyboard
        let k = self.config.keyboard.clone();
        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard.change_repeat_info(k.repeat_rate, k.repeat_delay);
        self.apply_keyboard_layout();
        self.adopt_window_layout();
        // the screens; a window's place follows through the change of layout
        if !self.on_real_screen() {
            return;
        }
        #[cfg(feature = "drm")]
        {
            self.settings_screens();
            self.pointer_to(self.pointer_location, smithay::backend::input::InputTime::now());
            self.configure_devices();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_borrowed_size_is_rounded_to_a_quarter() {
        for (wanted, got) in [(1.2, 1.25), (1.35, 1.25), (1.7, 1.75), (0.5, 1.0), (4.0, 3.0), (1.5, 1.5)] {
            assert_eq!(nearest_scale(wanted), Some(got), "{wanted}");
        }
        assert_eq!(nearest_scale(f64::NAN), None);
    }
}
