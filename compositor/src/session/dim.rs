//! Dimming before the screens go off, the lock once they stayed off, and the person's own light where there is no
//! backlight to change. Both dims are one black cover over each screen, drawn in front of everything (and in front of
//! the lock screen); a capture is never covered.

use std::{
    sync::atomic::{AtomicU8, Ordering},
    time::Duration,
};

use smithay::{
    backend::renderer::{
        Color32F,
        element::{Kind, solid::SolidColorRenderElement},
        utils::CommitCounter,
    },
    output::Output,
    utils::Rectangle,
};

use crate::{render::screen_pixels, state::State};

/// The black cover in the last seconds before the screens go off, unless `[power] dim_strength` says otherwise.
pub const IDLE_ALPHA: f32 = 0.5;
/// How dark a dimmed window is, in percent of black over it, unless `[appearance] dim_strength` says otherwise.
const WINDOW_PERCENT: u8 = 40;
static WINDOW: AtomicU8 = AtomicU8::new(WINDOW_PERCENT);

pub fn set_window_strength(strength: Option<f64>) {
    WINDOW.store(strength.map_or(WINDOW_PERCENT, |s| (s * 100.0).round() as u8), Ordering::Relaxed);
}

/// Whole percents: pictures of dimmed buttons and corners are kept by it.
pub fn window_percent() -> u8 {
    WINDOW.load(Ordering::Relaxed)
}
/// The time that cover takes to come, when animations are on. It goes at once.
const FADE: Duration = Duration::from_millis(200);
/// The least light a person can choose in software, in percent. Never fully dark: a black screen looks broken.
pub const LEAST: u8 = 20;
/// One press of the brightness keys, in percent.
pub const STEP: u8 = 10;

/// Where the idle timer has got to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Lit,
    Dimmed,
    Off,
    Lock,
}

/// What the screens do after `idle` without input: `off_after` (0 never) and the dim, `dim_before` seconds before it
/// (0 never, and only when `off_after` is at least twice that). After the screens went off, the lock comes once
/// `lock_delay` more seconds have passed, if `lock_when_idle`. Nothing dims or goes off while `kept_awake`.
pub fn phase(idle: Duration, off_after: u64, dim_before: u64, lock_delay: u64, lock_when_idle: bool, kept_awake: bool) -> Phase {
    if kept_awake || off_after == 0 {
        return Phase::Lit;
    }
    let off = Duration::from_secs(off_after);
    if idle >= off {
        let lock_at = off + Duration::from_secs(lock_delay);
        return if lock_when_idle && idle >= lock_at { Phase::Lock } else { Phase::Off };
    }
    if dimming(off_after, dim_before) && idle >= off - Duration::from_secs(dim_before) {
        Phase::Dimmed
    } else {
        Phase::Lit
    }
}

/// Whether there is a dim before the off at all: it needs an off time at least twice as long.
fn dimming(off_after: u64, dim_before: u64) -> bool {
    dim_before > 0 && off_after >= 2 * dim_before
}

/// How strong the idle dim is `idle` after the last input: it comes over 200 ms when `fade`. It stays past `off_after`
/// until the screens are really off (the off timer looks once a second), so they never light up in full just before.
pub fn idle_dim(idle: Duration, off_after: u64, dim_before: u64, fade: bool) -> f32 {
    if !dimming(off_after, dim_before) {
        return 0.0;
    }
    let Some(into) = idle.checked_sub(Duration::from_secs(off_after - dim_before)) else { return 0.0 };
    let shown = if fade { (into.as_secs_f32() / FADE.as_secs_f32()).min(1.0) } else { 1.0 };
    IDLE_ALPHA * shown
}

/// How the person asks for the light in software: `up` or `down` a step, or a number of percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Up,
    Down,
    Set(u8),
}

impl Ask {
    /// `up`, `down`, or a number from 20 to 100; None for anything else.
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            _ => word.parse::<u8>().ok().filter(|n| usable(*n)).map(Self::Set),
        }
    }
}

pub fn usable(percent: u8) -> bool {
    (LEAST..=100).contains(&percent)
}

/// The light after `ask`, from `now`: a step of 10 clamped to 20 to 100, or the number given.
pub fn next(now: u8, ask: Ask) -> u8 {
    match ask {
        Ask::Up => now.saturating_add(STEP).min(100),
        Ask::Down => now.saturating_sub(STEP).max(LEAST),
        Ask::Set(percent) => percent.clamp(LEAST, 100),
    }
}

/// How dark the cover is: the idle dim and the chosen light (`100 - percent`) together. 0 draws nothing.
pub fn alpha(idle: f32, percent: u8) -> f32 {
    let chosen = f32::from(100 - percent.min(100)) / 100.0;
    1.0 - (1.0 - idle) * (1.0 - chosen)
}

/// The cover for `output`, or None when nothing is dimmed. The id is kept by the state, so an unchanged cover is not drawn
/// again; its commit counter follows the alpha alone.
pub fn cover(state: &State, output: &Output) -> Option<SolidColorRenderElement> {
    let pixels = screen_pixels(output)?;
    let p = &state.config.power;
    let mut idle = idle_dim(state.idle_for(), p.screen_off_after, p.dim_before_off, state.animations_on());
    // this runs for every picture: the windows are only asked when there is a dim to hold back
    if idle > 0.0 && state.kept_awake() {
        idle = 0.0;
    }
    idle *= p.dim_strength.map_or(1.0, |s| s as f32 / IDLE_ALPHA);
    let strength = alpha(idle, state.idle.software_percent);
    if strength <= 0.0 {
        return None;
    }
    Some(SolidColorRenderElement::new(
        state.idle.dim_id.clone(),
        Rectangle::from_size(pixels),
        CommitCounter::from((strength * 1000.0) as usize),
        Color32F::new(0.0, 0.0, 0.0, strength),
        Kind::Unspecified,
    ))
}

impl State {
    /// The brightness keys and the quick settings slider, where there is no backlight: the light the person chose.
    pub fn set_software_dim(&mut self, ask: Ask) {
        self.idle.software_percent = next(self.idle.software_percent, ask);
    }

    /// Called once a second: locks once after the screens went off by idle time and nobody came back within the delay.
    pub fn lock_left_dark(&mut self) {
        // in a window on another desktop that desktop does the locking
        if !self.on_real_screen() {
            return;
        }
        let p = &self.config.power;
        let (off_after, dim_before, lock_delay) = (p.screen_off_after, p.dim_before_off, p.lock_delay);
        if !p.lock_when_idle || self.idle.shut_out() || !self.idle.screens_off || self.idle.locked_this_period || self.lock.locked {
            return;
        }
        let kept = self.kept_awake();
        if phase(self.idle_for(), off_after, dim_before, lock_delay, true, kept) == Phase::Lock {
            // once per idle period: a lock that could not start is not tried again in a loop
            self.idle.locked_this_period = true;
            self.start_locker();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn the_idle_phases_change_at_each_boundary() {
        // off at 12 s, dim from 12 - 5 = 7 s, lock 4 s after the screens went off
        let p = |idle: u64| phase(s(idle), 12, 5, 4, true, false);
        assert_eq!(p(6), Phase::Lit);
        assert_eq!(p(7), Phase::Dimmed);
        assert_eq!(p(11), Phase::Dimmed);
        assert_eq!(p(12), Phase::Off);
        assert_eq!(p(15), Phase::Off);
        assert_eq!(p(16), Phase::Lock);
    }

    #[test]
    fn zero_values_and_the_two_times_rule() {
        assert_eq!(phase(s(10_000), 0, 5, 4, true, false), Phase::Lit, "never off, so never dimmed or locked");
        assert_eq!(phase(s(7), 7, 0, 0, false, false), Phase::Off, "dim 0 is never");
        // 7 is less than twice 5: no dim before the off, as test 18 (screen_off_after 7) relies on
        assert_eq!(phase(s(3), 7, 5, 4, true, false), Phase::Lit);
        assert_eq!(phase(s(5), 10, 5, 0, true, false), Phase::Dimmed, "exactly twice is enough");
        assert_eq!(phase(s(10), 10, 5, 0, true, false), Phase::Lock, "lock delay 0 locks as the screens go off");
    }

    #[test]
    fn nothing_dims_or_goes_off_while_kept_awake_and_lock_can_be_off() {
        assert_eq!(phase(s(100), 12, 5, 4, true, true), Phase::Lit);
        assert_eq!(phase(s(100), 12, 5, 4, false, false), Phase::Off, "lock_when_idle false never locks");
    }

    #[test]
    fn the_person_s_light_steps_by_ten_and_never_goes_dark() {
        assert_eq!(next(100, Ask::Up), 100);
        assert_eq!(next(100, Ask::Down), 90);
        assert_eq!(next(25, Ask::Down), 20);
        assert_eq!(next(95, Ask::Up), 100);
        assert_eq!(next(100, Ask::Set(55)), 55);
    }

    #[test]
    fn requests_are_read_and_bad_numbers_are_refused() {
        assert_eq!(Ask::parse("up"), Some(Ask::Up));
        assert_eq!(Ask::parse("down"), Some(Ask::Down));
        assert_eq!(Ask::parse("55"), Some(Ask::Set(55)));
        assert_eq!(Ask::parse("20"), Some(Ask::Set(20)));
        assert_eq!(Ask::parse("10"), None);
        assert_eq!(Ask::parse("101"), None);
        assert_eq!(Ask::parse("-5"), None);
        assert_eq!(Ask::parse("fifty"), None);
    }

    #[test]
    fn the_cover_is_black_at_the_chosen_strength_and_none_at_full_light() {
        assert_eq!(alpha(0.0, 100), 0.0, "full light and lit draws nothing");
        assert!((alpha(IDLE_ALPHA, 100) - 0.5).abs() < 1e-6);
        assert!((alpha(0.0, 50) - 0.5).abs() < 1e-6);
        // both together: 1 - 0.5 * 0.5
        assert!((alpha(IDLE_ALPHA, 50) - 0.75).abs() < 1e-6);
    }

    #[test]
    fn the_idle_dim_fades_in_and_stays_until_the_screens_are_off() {
        let ms = Duration::from_millis;
        // off at 12 s, dim from 7 s
        let dim = |at: u64, fade: bool| idle_dim(ms(at), 12, 5, fade);
        assert_eq!(dim(6999, true), 0.0);
        assert_eq!(dim(7000, true), 0.0, "the fade starts from nothing");
        assert!((dim(7100, true) - 0.25).abs() < 1e-3);
        assert_eq!(dim(7200, true), IDLE_ALPHA);
        assert_eq!(dim(7000, false), IDLE_ALPHA, "no fade with animations off");
        // the timer that switches the screens off is up to a second late: no flash of full light in between
        assert_eq!(dim(12_000, true), IDLE_ALPHA);
        assert_eq!(dim(12_900, true), IDLE_ALPHA);
        assert_eq!(idle_dim(ms(100_000), 0, 5, true), 0.0, "screens never off");
        assert_eq!(idle_dim(ms(100_000), 7, 5, true), 0.0, "off time less than twice the dim");
        assert_eq!(idle_dim(ms(100_000), 600, 0, true), 0.0, "dim never");
    }
}
