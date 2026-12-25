//! A battery that runs out. While the computer's own battery drains and its level is at or below
//! `[power] critical_battery_percent`, a card says the computer will sleep (or hibernate, or shut down) in 30 seconds.
//! A charger cancels the card. If the battery still drains after the 30 seconds, the action is taken. It acts once: it
//! arms again only after a charger was seen, or the level rose 3 points. A card that went away without the action (a
//! sleep, a charger) leaves it armed. Idle inhibitors do not stop it.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use crate::state::State;

/// The card's countdown: the action is taken this long after the card went up, if the battery still drains.
pub const ACT_AFTER: Duration = Duration::from_secs(30);
/// Points the level must rise after an action (or a card) before the machine arms again.
const RISE: u8 = 3;

/// `[power] critical_battery`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CriticalBattery {
    Sleep,
    /// Hibernate when logind says it can, else sleep.
    Hibernate,
    Shutdown,
    Nothing,
}

impl CriticalBattery {
    pub fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "sleep" => Self::Sleep,
            "hibernate" => Self::Hibernate,
            "shutdown" => Self::Shutdown,
            "nothing" => Self::Nothing,
            _ => return None,
        })
    }

    /// The word the card's notice carries.
    pub fn word(self) -> &'static str {
        match self {
            Self::Sleep => "sleep",
            Self::Hibernate => "hibernate",
            Self::Shutdown => "shutdown",
            Self::Nothing => "nothing",
        }
    }
}

/// What the batteries say, read once a second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub percent: u8,
    /// A charger is in, or a battery is charging or full.
    pub charger: bool,
    /// A battery of the computer is discharging and no charger is in.
    pub draining: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Show the card.
    Card,
    /// Take the card away: a charger came, or the battery stopped draining.
    Cancel,
    /// The countdown ended while draining: take the action.
    Act,
}

/// The state between two readings. Pure: the caller gives the time and the reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Machine {
    /// False until the first reading after a start or a wake: that reading is only the baseline.
    fresh: bool,
    armed: bool,
    /// The lowest level since the machine last acted or showed the card: a rise of `RISE` arms it again.
    lowest: u8,
    /// When the card went up, while it is up.
    card_since: Option<Instant>,
}

impl Default for Machine {
    fn default() -> Self {
        Self { fresh: false, armed: true, lowest: 100, card_since: None }
    }
}

impl Machine {
    /// After the computer woke: no card until a fresh reading. What was acted on stays so (no sleeping again at once);
    /// a sleep the machine did not ask for, also in the middle of the countdown, leaves it armed.
    pub fn woke(&mut self) {
        self.fresh = false;
        if self.card_since.take().is_some() {
            self.armed = true;
        }
    }

    /// Takes the card back without acting (the setting changed to "nothing"). True when one was up.
    pub fn stand_down(&mut self) -> bool {
        let shown = self.card_since.take().is_some();
        self.armed |= shown;
        shown
    }

    pub fn step(&mut self, now: Instant, reading: Option<Reading>, limit: u8) -> Option<Verdict> {
        let r = reading?;
        if !self.fresh {
            self.fresh = true;
            return None;
        }
        if r.charger {
            self.armed = true;
            self.lowest = r.percent;
            return self.card_since.take().map(|_| Verdict::Cancel);
        }
        if let Some(since) = self.card_since {
            // a battery that says "unknown" for a moment does not end the countdown; only its end asks again
            if now.duration_since(since) < ACT_AFTER {
                return None;
            }
            self.card_since = None;
            if !r.draining {
                self.armed = true;
                return Some(Verdict::Cancel);
            }
            self.lowest = r.percent;
            return Some(Verdict::Act);
        }
        if !r.draining {
            return None;
        }
        if !self.armed {
            if r.percent < self.lowest.saturating_add(RISE) {
                self.lowest = self.lowest.min(r.percent);
                return None;
            }
            self.armed = true;
        }
        if r.percent > limit {
            return None;
        }
        self.card_since = Some(now);
        self.armed = false;
        self.lowest = r.percent;
        Some(Verdict::Card)
    }
}

/// The folder of the supplies: `ZOHARA_POWER_SUPPLY_DIR` names a stand-in for tests.
pub fn supplies_dir() -> PathBuf {
    std::env::var_os("ZOHARA_POWER_SUPPLY_DIR").map_or_else(|| PathBuf::from("/sys/class/power_supply"), PathBuf::from)
}

/// The computer's own batteries (a mouse's says "Device") and the chargers. `None` without a readable battery level.
pub fn read(dir: &Path) -> Option<Reading> {
    let entries = std::fs::read_dir(dir).ok()?;
    let (mut mains, mut charging, mut discharging, mut batteries) = (false, false, false, 0usize);
    let mut energy = Vec::new();
    let mut capacities = Vec::new();
    for entry in entries.flatten() {
        let read = |name: &str| std::fs::read_to_string(entry.path().join(name)).ok().map(|s| s.trim().to_owned());
        match read("type").as_deref() {
            Some("Mains") => mains |= read("online").as_deref() == Some("1"),
            // an empty battery bay says it is not present: its 0 must not pull the level down
            Some("Battery") if read("scope").as_deref() != Some("Device") && read("present").as_deref() != Some("0") => {
                batteries += 1;
                match read("status").as_deref() {
                    Some("Charging" | "Full") => charging = true,
                    Some("Discharging") => discharging = true,
                    _ => {}
                }
                let now = read("energy_now").and_then(|v| v.parse::<u64>().ok());
                let full = read("energy_full").and_then(|v| v.parse::<u64>().ok());
                if let (Some(now), Some(full)) = (now, full) {
                    energy.push((now, full));
                }
                if let Some(capacity) = read("capacity").and_then(|v| v.parse::<u32>().ok()) {
                    capacities.push(capacity);
                }
            }
            _ => {}
        }
    }
    let percent = if batteries > 0 && energy.len() == batteries {
        let (now, full) = energy.iter().fold((0u64, 0u64), |(n, f), (en, ef)| (n + en, f + ef));
        if full == 0 {
            return None;
        }
        (now.saturating_mul(100) / full).min(100) as u8
    } else if !capacities.is_empty() {
        (capacities.iter().sum::<u32>() / capacities.len() as u32).min(100) as u8
    } else {
        return None;
    };
    // with two batteries one may sit full while the other drains, with no charger anywhere
    let charger = mains || (charging && !discharging);
    Some(Reading { percent, charger, draining: discharging && !charger })
}

impl State {
    /// Called every second: the card, and the action when the battery runs out.
    pub fn critical_battery(&mut self) {
        // a nested compositor leaves the machine's battery to the desktop it is on
        if !self.on_real_screen() {
            return;
        }
        let choice = self.config.power.critical();
        if choice == CriticalBattery::Nothing {
            if self.sleep.critical.stand_down() {
                self.spawn("exec zohara-shell --notice critical-battery off");
            }
            return;
        }
        // the card names what will happen: a machine that cannot hibernate sleeps
        let word = match choice {
            CriticalBattery::Hibernate if !self.sleep.can_hibernate => CriticalBattery::Sleep.word(),
            other => other.word(),
        };
        let reading = read(&supplies_dir());
        let limit = self.config.power.critical_percent();
        match self.sleep.critical.step(Instant::now(), reading, limit) {
            Some(Verdict::Card) => {
                eprintln!("zohara-session: critical battery: card, {word} in {} s", ACT_AFTER.as_secs());
                self.spawn(&format!("exec zohara-shell --notice critical-battery {word} {}", ACT_AFTER.as_secs()));
            }
            Some(Verdict::Cancel) => {
                eprintln!("zohara-session: critical battery: card taken away");
                self.spawn("exec zohara-shell --notice critical-battery off");
            }
            Some(Verdict::Act) => {
                eprintln!("zohara-session: critical battery: acting: {word}");
                self.spawn("exec zohara-shell --notice critical-battery off");
                match choice {
                    CriticalBattery::Sleep => self.suspend(false),
                    CriticalBattery::Hibernate => self.hibernate_or_suspend(),
                    CriticalBattery::Shutdown => self.power_off(),
                    CriticalBattery::Nothing => {}
                }
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: u64) -> Instant {
        // an instant well after any other in these tests, moved by whole seconds
        thread_base() + Duration::from_secs(secs)
    }

    fn thread_base() -> Instant {
        use std::sync::OnceLock;
        static BASE: OnceLock<Instant> = OnceLock::new();
        *BASE.get_or_init(Instant::now)
    }

    fn drain(percent: u8) -> Option<Reading> {
        Some(Reading { percent, charger: false, draining: true })
    }

    fn charging(percent: u8) -> Option<Reading> {
        Some(Reading { percent, charger: true, draining: false })
    }

    /// The first reading is the baseline; then the card; then the action after 30 s.
    #[test]
    fn the_card_then_the_action_once() {
        let mut m = Machine::default();
        assert_eq!(m.step(at(0), drain(10), 3), None, "the first reading is only the baseline");
        assert_eq!(m.step(at(1), drain(10), 3), None, "above the level");
        assert_eq!(m.step(at(2), drain(3), 3), Some(Verdict::Card));
        assert_eq!(m.step(at(3), drain(3), 3), None, "the card stays, no second card");
        assert_eq!(m.step(at(31), drain(3), 3), None, "29 seconds after the card");
        assert_eq!(m.step(at(32), drain(3), 3), Some(Verdict::Act));
        assert_eq!(m.step(at(60), drain(3), 3), None, "acts once");
        assert_eq!(m.step(at(120), drain(2), 3), None, "and not again without a charger or a rise");
    }

    #[test]
    fn a_charger_cancels_the_card_during_the_countdown() {
        let mut m = Machine::default();
        m.step(at(0), drain(10), 3);
        assert_eq!(m.step(at(1), drain(3), 3), Some(Verdict::Card));
        assert_eq!(m.step(at(10), charging(3), 3), Some(Verdict::Cancel));
        assert_eq!(m.step(at(11), charging(3), 3), None, "the card is down once");
        assert_eq!(m.step(at(12), drain(3), 3), Some(Verdict::Card), "unplugged again: armed by the charger");
        assert_eq!(m.step(at(20), drain(3), 3), None, "8 seconds into the new countdown");
        assert_eq!(m.step(at(41), drain(3), 3), None, "29 seconds into it");
        assert_eq!(m.step(at(42), drain(3), 3), Some(Verdict::Act));
    }

    #[test]
    fn a_rise_of_three_points_arms_it_again_and_a_fall_does_not() {
        let mut m = Machine::default();
        m.step(at(0), drain(10), 3);
        assert_eq!(m.step(at(1), drain(3), 3), Some(Verdict::Card));
        assert_eq!(m.step(at(40), drain(3), 3), Some(Verdict::Act));
        assert_eq!(m.step(at(41), drain(2), 3), None, "lower: still disarmed");
        assert_eq!(m.step(at(42), drain(4), 3), None, "only 2 points above the lowest 2");
        assert_eq!(m.step(at(43), drain(5), 3), None, "3 points above the lowest 2: armed, but 5 is above the level");
        assert_eq!(m.step(at(44), drain(3), 3), Some(Verdict::Card), "back at the level: the card again");
    }

    #[test]
    fn a_level_above_the_limit_never_shows_the_card() {
        let mut m = Machine::default();
        m.step(at(0), drain(20), 3);
        for s in 1..60 {
            assert_eq!(m.step(at(s), drain(4), 3), None);
        }
    }

    #[test]
    fn without_a_battery_or_a_reading_nothing_happens() {
        let mut m = Machine::default();
        assert_eq!(m.step(at(0), None, 3), None);
        assert_eq!(m.step(at(1), None, 3), None);
        // a discharging battery that is not drawing from its own power (status Unknown) is not draining
        assert_eq!(m.step(at(2), Some(Reading { percent: 2, charger: false, draining: false }), 3), None);
    }

    #[test]
    fn after_a_wake_the_first_reading_is_only_a_baseline() {
        let mut m = Machine::default();
        m.step(at(0), drain(10), 3);
        m.step(at(1), drain(3), 3);
        assert_eq!(m.step(at(40), drain(3), 3), Some(Verdict::Act));
        m.woke();
        assert_eq!(m.step(at(100), drain(2), 3), None, "no action right after the wake");
        assert_eq!(m.step(at(101), drain(2), 3), None, "still not armed: no rise");
        assert_eq!(m.step(at(102), drain(5), 3), None, "a rise of three arms it, above the level, so nothing yet");
    }

    #[test]
    fn a_sleep_that_was_not_the_battery_s_own_leaves_it_armed() {
        // put to sleep at 10 % and woken after it drained to 3 %
        let mut m = Machine::default();
        m.step(at(0), drain(10), 3);
        m.woke();
        assert_eq!(m.step(at(100), drain(3), 3), None, "the baseline");
        assert_eq!(m.step(at(101), drain(3), 3), Some(Verdict::Card));
        // the lid shut during the countdown
        m.woke();
        assert_eq!(m.step(at(200), drain(3), 3), None);
        assert_eq!(m.step(at(201), drain(3), 3), Some(Verdict::Card), "nothing was acted on");
    }

    #[test]
    fn a_charge_taken_while_asleep_arms_it_again() {
        let mut m = Machine::default();
        m.step(at(0), drain(10), 3);
        m.step(at(1), drain(3), 3);
        assert_eq!(m.step(at(40), drain(3), 3), Some(Verdict::Act));
        m.woke();
        assert_eq!(m.step(at(100), drain(60), 3), None);
        assert_eq!(m.step(at(101), drain(60), 3), None);
        assert_eq!(m.step(at(102), drain(3), 3), Some(Verdict::Card), "run down again");
    }

    #[test]
    fn a_status_unknown_for_a_moment_neither_ends_the_countdown_nor_disarms() {
        let unknown = Some(Reading { percent: 3, charger: false, draining: false });
        let mut m = Machine::default();
        m.step(at(0), drain(10), 3);
        assert_eq!(m.step(at(1), drain(3), 3), Some(Verdict::Card));
        assert_eq!(m.step(at(5), unknown, 3), None);
        assert_eq!(m.step(at(31), drain(3), 3), Some(Verdict::Act));
        // not draining when the time is up: no action, and it is still armed
        let mut m = Machine::default();
        m.step(at(0), drain(10), 3);
        m.step(at(1), drain(3), 3);
        assert_eq!(m.step(at(31), unknown, 3), Some(Verdict::Cancel));
        assert_eq!(m.step(at(32), drain(3), 3), Some(Verdict::Card));
    }

    #[test]
    fn a_setting_changed_to_nothing_takes_the_card_back() {
        let mut m = Machine::default();
        m.step(at(0), drain(10), 3);
        assert!(!m.stand_down());
        m.step(at(1), drain(3), 3);
        assert!(m.stand_down());
        assert!(!m.stand_down());
        assert_eq!(m.step(at(2), drain(3), 3), Some(Verdict::Card), "and it is armed when set again");
    }

    #[test]
    fn the_level_must_be_read_fresh_before_the_card() {
        let mut m = Machine::default();
        assert_eq!(m.step(at(0), drain(2), 3), None, "the first reading of a start is the baseline");
        assert_eq!(m.step(at(1), drain(2), 3), Some(Verdict::Card));
    }

    #[test]
    fn a_level_is_read_from_the_energy_of_both_batteries_or_their_capacity() {
        let dir = std::env::temp_dir().join(format!("zohara-critical-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let put = |name: &str, files: &[(&str, &str)]| {
            // each write is the whole supply: files of an earlier write must not stay
            let _ = std::fs::remove_dir_all(dir.join(name));
            std::fs::create_dir_all(dir.join(name)).unwrap();
            for (file, text) in files {
                std::fs::write(dir.join(name).join(file), format!("{text}\n")).unwrap();
            }
        };
        put("hid-mouse", &[("type", "Battery"), ("scope", "Device"), ("status", "Discharging"), ("capacity", "1")]);
        assert_eq!(read(&dir), None, "only a mouse's battery is no battery");
        put("BAT0", &[("type", "Battery"), ("status", "Discharging"), ("energy_now", "3000"), ("energy_full", "50000"), ("capacity", "50")]);
        assert_eq!(read(&dir), Some(Reading { percent: 6, charger: false, draining: true }), "energy, not capacity");
        put("BAT1", &[("type", "Battery"), ("status", "Discharging"), ("energy_now", "1000"), ("energy_full", "50000"), ("capacity", "2")]);
        assert_eq!(read(&dir).map(|r| r.percent), Some(4), "two batteries summed by energy: 4000 of 100000");
        put("BAT1", &[("type", "Battery"), ("status", "Discharging"), ("capacity", "4")]);
        assert_eq!(read(&dir).map(|r| r.percent), Some(27), "one battery without energy: the capacities are averaged (50 and 4)");
        put("BAT1", &[("type", "Battery"), ("status", "Discharging"), ("capacity", "junk")]);
        assert_eq!(read(&dir).map(|r| r.percent), Some(50), "a junk capacity is ignored: the one readable one");
        put("BAT0", &[("type", "Battery"), ("status", "Discharging"), ("capacity", "junk")]);
        assert_eq!(read(&dir), None, "junk on every battery is no reading");
        put("BAT0", &[("type", "Battery"), ("status", "Discharging"), ("capacity", "40")]);
        put("BAT1", &[("type", "Battery"), ("status", "Full"), ("capacity", "100")]);
        assert_eq!(read(&dir).map(|r| (r.charger, r.draining)), Some((false, true)), "one full while the other drains is no charger");
        put("BAT1", &[("type", "Battery"), ("present", "0"), ("status", "Unknown"), ("capacity", "0")]);
        assert_eq!(read(&dir).map(|r| r.percent), Some(40), "an empty bay does not count");
        put("AC", &[("type", "Mains"), ("online", "1")]);
        assert_eq!(read(&dir).map(|r| (r.charger, r.draining)), Some((true, false)));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(read(&dir), None, "no folder");
    }

    #[test]
    fn the_settings_words_are_parsed() {
        assert_eq!(CriticalBattery::parse("hibernate"), Some(CriticalBattery::Hibernate));
        assert_eq!(CriticalBattery::parse("nothing"), Some(CriticalBattery::Nothing));
        assert_eq!(CriticalBattery::parse("suspend"), None);
        assert_eq!(CriticalBattery::Shutdown.word(), "shutdown");
    }
}
