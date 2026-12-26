//! The charger going in and out, and the battery falling to the saver level: the compositor notices (it looks once a
//! second anyway) and tells the shell, which shows the card and changes the light and the power mode.

use crate::{
    critical::{self, Reading},
    state::State,
};

/// A change worth telling, with the battery's level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// The second value: the charger came or went while the machine slept, so it is acted on with no card.
    Plugged(u8, bool),
    Unplugged(u8, bool),
    /// The battery fell to the saver level.
    Save,
}

/// The state between two looks. The first reading is only where it starts, and a new state must be read twice.
#[derive(Debug, Default)]
pub struct PowerWatch {
    charger: Option<bool>,
    changing: bool,
    low: u8,
    saving: bool,
    /// Nothing was read since the last sleep.
    woke: bool,
}

impl PowerWatch {
    /// `limit` is the saver level (0: never).
    pub fn step(&mut self, reading: Option<Reading>, limit: u8) -> Option<Change> {
        let r = reading?;
        let Some(charger) = self.charger else {
            self.charger = Some(r.charger);
            return None;
        };
        if r.charger != charger {
            self.low = 0;
            if !std::mem::replace(&mut self.changing, true) {
                return None;
            }
            self.changing = false;
            self.charger = Some(r.charger);
            let slept = std::mem::take(&mut self.woke);
            if r.charger {
                self.saving = false;
                return Some(Change::Plugged(r.percent, slept));
            }
            return Some(Change::Unplugged(r.percent, slept));
        }
        self.changing = false;
        self.woke = false;
        if self.saving || !r.draining || r.percent > limit || limit == 0 {
            self.low = 0;
            return None;
        }
        self.low += 1;
        if self.low < 2 {
            return None;
        }
        self.saving = true;
        Some(Change::Save)
    }

    /// After a sleep a charger may have come or gone: what the saver and the unplugging took is still put back, but
    /// without a card.
    pub fn woke(&mut self) {
        self.woke = true;
        self.changing = false;
        self.low = 0;
    }
}

impl State {
    /// Called every second.
    pub fn power_events(&mut self) {
        // a nested compositor leaves the machine's battery to the desktop it is on
        if !self.on_real_screen() {
            return;
        }
        let reading = critical::read(&critical::supplies_dir());
        let power = &self.config.power;
        let Some(change) = self.sleep.power_watch.step(reading, power.saver_percent()) else { return };
        let quiet = if self.config.notices.charger { "" } else { " quiet" };
        let hushed = |slept| if slept { " quiet" } else { quiet };
        let words = match change {
            Change::Plugged(percent, slept) => format!("charger on {percent} 0{}", hushed(slept)),
            Change::Unplugged(percent, slept) => format!("charger off {percent} {}{}", power.dim_on_battery.min(60), hushed(slept)),
            Change::Save => format!("saver on {}", power.battery_saver_brightness.clamp(30, 100)),
        };
        eprintln!("zohara-session: power: {words}");
        self.spawn(&format!("exec zohara-shell --notice {words}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn battery(percent: u8) -> Option<Reading> {
        Some(Reading { percent, charger: false, draining: true })
    }

    fn mains(percent: u8) -> Option<Reading> {
        Some(Reading { percent, charger: true, draining: false })
    }

    fn run(watch: &mut PowerWatch, readings: &[Option<Reading>], limit: u8) -> Vec<Change> {
        readings.iter().filter_map(|r| watch.step(*r, limit)).collect()
    }

    #[test]
    fn a_change_is_told_once_it_has_held_two_readings() {
        let mut w = PowerWatch::default();
        assert_eq!(run(&mut w, &[battery(57), battery(57)], 20), [], "the first reading is where it starts");
        assert_eq!(run(&mut w, &[mains(57), mains(57), mains(58)], 20), [Change::Plugged(57, false)]);
        assert_eq!(run(&mut w, &[battery(58), mains(58), battery(58), mains(58)], 20), [], "flapping");
        assert_eq!(run(&mut w, &[battery(58), None, battery(58)], 20), [Change::Unplugged(58, false)]);
    }

    #[test]
    fn the_saver_comes_once_on_the_way_down_and_the_charger_clears_it() {
        let mut w = PowerWatch::default();
        assert_eq!(run(&mut w, &[battery(22), battery(21), battery(20), battery(20), battery(19), battery(3)], 20), [Change::Save]);
        // a level that rises without a charger does not start it again
        assert_eq!(run(&mut w, &[battery(30), battery(19), battery(19)], 20), []);
        assert_eq!(run(&mut w, &[mains(19), mains(19), mains(19)], 20), [Change::Plugged(19, false)]);
        assert_eq!(run(&mut w, &[battery(19), battery(19), battery(19), battery(19)], 20), [Change::Unplugged(19, false), Change::Save]);
    }

    #[test]
    fn off_at_zero_and_nothing_without_a_battery() {
        let mut w = PowerWatch::default();
        assert_eq!(run(&mut w, &[battery(5), battery(5), battery(5)], 0), []);
        assert_eq!(run(&mut w, &[None, None], 20), []);
    }

    #[test]
    fn a_charger_that_came_or_went_during_a_sleep_is_told_without_a_card() {
        let mut w = PowerWatch::default();
        assert_eq!(run(&mut w, &[battery(19), battery(19), battery(19)], 20), [Change::Save]);
        // plugged in while it slept: the saver must still be undone
        w.woke();
        assert_eq!(run(&mut w, &[mains(50), mains(50), mains(50)], 20), [Change::Plugged(50, true)]);
        w.woke();
        assert_eq!(run(&mut w, &[None, battery(60), battery(60)], 20), [Change::Unplugged(60, true)]);
        // nothing changed during the sleep: the next change has its card again
        w.woke();
        assert_eq!(run(&mut w, &[battery(60), mains(60), mains(60)], 20), [Change::Plugged(60, false)]);
    }
}
