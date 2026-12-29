//! What the charger going and the battery saver do to the light and the power mode, and how it is put back. The
//! compositor says when (`--notice charger ...` and `saver on`); the work runs on one thread of its own, in order.

use std::sync::{OnceLock, mpsc};

use shell_services::{control, system};

use crate::system::Notice;

/// The machine's light and power mode.
trait Hands {
    fn light(&self) -> Option<u8>;
    /// Sets the light and says what it became.
    fn set_light(&mut self, percent: u8) -> Option<u8>;
    fn mode(&self) -> Option<String>;
    fn set_mode(&mut self, mode: &str) -> bool;
    /// The mode to put back, as it outlasts this shell.
    fn kept_mode(&self) -> Option<String>;
    fn keep_mode(&mut self, mode: Option<&str>);
}

struct Real;

impl Hands for Real {
    fn light(&self) -> Option<u8> {
        // without a backlight the compositor dims in software, and says how far
        if system::has_backlight() { system::brightness() } else { control::screen_dim_percent() }
    }

    fn set_light(&mut self, percent: u8) -> Option<u8> {
        if system::has_backlight() {
            return system::set_brightness(percent);
        }
        let percent = percent.clamp(20, 100);
        control::screen_dim(&percent.to_string()).then_some(percent)
    }

    fn mode(&self) -> Option<String> {
        system::power_mode()
    }

    fn set_mode(&mut self, mode: &str) -> bool {
        system::restore_power_mode(mode)
    }

    fn kept_mode(&self) -> Option<String> {
        system::kept_saver_mode()
    }

    fn keep_mode(&mut self, mode: Option<&str>) {
        system::keep_saver_mode(mode);
    }
}

/// A light this changed: what it was, and what it was set to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Dimmed {
    before: u8,
    set: u8,
}

/// What is to be put back when the charger comes.
#[derive(Debug, Default)]
struct Kept {
    unplugged: Option<Dimmed>,
    saver: Option<Dimmed>,
    /// The power mode before the saver changed it.
    mode: Option<String>,
    saving: bool,
}

impl Kept {
    fn act(&mut self, notice: &Notice, hands: &mut impl Hands) {
        match *notice {
            Notice::Charger { on: false, cut, .. } if cut > 0 && self.unplugged.is_none() => {
                self.unplugged = dim(hands, 100 - cut.min(60));
            }
            Notice::Saver { keep } if !self.saving => {
                self.saving = true;
                // where the mode is power-saver already, one kept from before stays
                if let Some(before) = hands.mode().filter(|now| now != "power-saver" && hands.set_mode("power-saver")) {
                    hands.keep_mode(Some(&before));
                    self.mode = Some(before);
                }
                self.saver = dim(hands, keep.min(100));
            }
            Notice::Charger { on: true, .. } => {
                // the saver came last, so it is undone first. The light is read once and set once: the compositor's
                // software light does not read back at once.
                let now = hands.light();
                let mut back = now;
                for dimmed in [self.saver.take(), self.unplugged.take()].into_iter().flatten() {
                    // a light the person has changed since is theirs
                    if back == Some(dimmed.set) {
                        back = Some(dimmed.before);
                    }
                }
                if let Some(back) = back.filter(|_| back != now) {
                    hands.set_light(back);
                }
                if let Some(mode) = self.mode.take()
                    && hands.mode().as_deref() == Some("power-saver")
                {
                    hands.set_mode(&mode);
                }
                hands.keep_mode(None);
                self.saving = false;
            }
            _ => {}
        }
    }
}

/// Takes the light down to `keep` percent of what it is.
fn dim(hands: &mut impl Hands, keep: u8) -> Option<Dimmed> {
    let before = hands.light()?;
    let target = (u16::from(before) * u16::from(keep) / 100) as u8;
    let set = hands.set_light(target)?;
    Some(Dimmed { before, set })
}

/// As the shell starts: a power mode the saver left behind is put back when the saver is over. No notice comes for that,
/// because the charger was there before the session was.
pub fn start() {
    if Real.kept_mode().is_some() && system::saver_is_over() {
        act(&Notice::Charger { on: true, percent: 0, cut: 0, quiet: true });
    }
}

/// Hands a notice to the thread that acts on it. Other notices are not for here.
pub fn act(notice: &Notice) {
    static QUEUE: OnceLock<mpsc::Sender<Notice>> = OnceLock::new();
    if !matches!(notice, Notice::Charger { .. } | Notice::Saver { .. }) {
        return;
    }
    let queue = QUEUE.get_or_init(|| {
        let (send, receive) = mpsc::channel::<Notice>();
        std::thread::spawn(move || {
            // a shell that restarted while the saver was on still knows the mode from before
            let mut kept = Kept { mode: Real.kept_mode(), ..Kept::default() };
            for notice in receive {
                kept.act(&notice, &mut Real);
            }
        });
        send
    });
    let _ = queue.send(notice.clone());
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        light: Option<u8>,
        mode: Option<&'static str>,
        kept: Option<String>,
    }

    impl Hands for Fake {
        fn light(&self) -> Option<u8> {
            self.light
        }
        fn set_light(&mut self, percent: u8) -> Option<u8> {
            self.light = self.light.map(|_| percent);
            self.light
        }
        fn mode(&self) -> Option<String> {
            self.mode.map(str::to_owned)
        }
        fn set_mode(&mut self, mode: &str) -> bool {
            self.mode = ["power-saver", "balanced", "performance"].into_iter().find(|m| *m == mode);
            true
        }
        fn kept_mode(&self) -> Option<String> {
            self.kept.clone()
        }
        fn keep_mode(&mut self, mode: Option<&str>) {
            self.kept = mode.map(str::to_owned);
        }
    }

    /// The compositor's software light: what is set is read back only a moment later.
    struct Later {
        shown: u8,
        asked: u8,
    }

    impl Hands for Later {
        fn light(&self) -> Option<u8> {
            Some(self.shown)
        }
        fn set_light(&mut self, percent: u8) -> Option<u8> {
            self.asked = percent;
            Some(percent)
        }
        fn mode(&self) -> Option<String> {
            None
        }
        fn set_mode(&mut self, _: &str) -> bool {
            false
        }
        fn kept_mode(&self) -> Option<String> {
            None
        }
        fn keep_mode(&mut self, _: Option<&str>) {}
    }

    const OFF: Notice = Notice::Charger { on: false, percent: 50, cut: 30, quiet: false };
    const ON: Notice = Notice::Charger { on: true, percent: 50, cut: 0, quiet: false };
    const SAVE: Notice = Notice::Saver { keep: 70 };

    #[test]
    fn the_charger_puts_back_what_the_saver_and_the_unplugging_took() {
        let (mut kept, mut hands) = (Kept::default(), Fake { light: Some(100), mode: Some("performance"), kept: None });
        kept.act(&OFF, &mut hands);
        assert_eq!(hands.light, Some(70));
        kept.act(&SAVE, &mut hands);
        assert_eq!((hands.light, hands.mode), (Some(49), Some("power-saver")));
        kept.act(&SAVE, &mut hands);
        kept.act(&OFF, &mut hands);
        assert_eq!(hands.light, Some(49), "twice keeps the first 'before'");
        kept.act(&ON, &mut hands);
        assert_eq!((hands.light, hands.mode), (Some(100), Some("performance")));
        kept.act(&ON, &mut hands);
        assert_eq!(hands.light, Some(100));
    }

    #[test]
    fn both_dimmings_are_undone_when_the_light_reads_back_late() {
        let (mut kept, mut hands) = (Kept::default(), Later { shown: 100, asked: 100 });
        for notice in [OFF, SAVE, ON] {
            kept.act(&notice, &mut hands);
            // the next notice comes long after
            if notice != ON {
                hands.shown = hands.asked;
            }
        }
        assert_eq!(hands.asked, 100);
    }

    #[test]
    fn what_the_person_changed_stays() {
        let (mut kept, mut hands) = (Kept::default(), Fake { light: Some(80), mode: Some("balanced"), kept: None });
        kept.act(&SAVE, &mut hands);
        hands.light = Some(90);
        hands.mode = Some("performance");
        kept.act(&ON, &mut hands);
        assert_eq!((hands.light, hands.mode), (Some(90), Some("performance")));
    }

    #[test]
    fn a_shell_that_restarts_while_saving_still_puts_the_mode_back() {
        let (mut kept, mut hands) = (Kept::default(), Fake { light: None, mode: Some("balanced"), kept: None });
        kept.act(&SAVE, &mut hands);
        assert_eq!((hands.mode, hands.kept.as_deref()), (Some("power-saver"), Some("balanced")));
        // the new shell starts from what was kept, and may be told of the saver again
        let mut again = Kept { mode: hands.kept_mode(), ..Kept::default() };
        again.act(&SAVE, &mut hands);
        again.act(&ON, &mut hands);
        assert_eq!((hands.mode, hands.kept), (Some("balanced"), None));
    }

    #[test]
    fn a_saver_chosen_by_hand_is_left_and_no_light_or_modes_are_no_fault() {
        let (mut kept, mut hands) = (Kept::default(), Fake { light: Some(80), mode: Some("power-saver"), kept: None });
        kept.act(&SAVE, &mut hands);
        kept.act(&ON, &mut hands);
        assert_eq!((hands.light, hands.mode), (Some(80), Some("power-saver")));
        let mut bare = Fake { light: None, mode: None, kept: None };
        kept.act(&SAVE, &mut bare);
        kept.act(&ON, &mut bare);
        assert_eq!((bare.light, bare.mode), (None, None));
    }
}
