//! When a picture was really on the screen (`wp-presentation-time`): video players and games use it to keep even time and
//! to keep picture and sound together. A program asks with a commit. The requests in the pictures of a screen are taken
//! when that picture is sent to it (`take_timing`), travel with it, and are answered when the screen says it is shown,
//! with the time the graphics card gives (`Shown::at_flip`). A request whose picture is replaced before it was shown, or
//! whose surface is gone, is answered `discarded` by Smithay; so is one whose picture never reaches the screen.

use std::time::Duration;

use smithay::{
    backend::renderer::element::RenderElementStates,
    desktop::utils::{SurfacePresentationFeedback, surface_presentation_feedback_flags_from_states},
    output::Output,
    reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::Kind,
    utils::{ClockSource, Monotonic},
    wayland::{compositor::with_states, presentation::Refresh},
};

use crate::{barriers::tree_of, state::State};

/// The clock of the times given to programs.
pub const CLOCK: u32 = <Monotonic as ClockSource>::ID as u32;

/// When and how a picture was shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    /// On the monotonic clock.
    pub time: Duration,
    /// The screen's own count of its refreshes; 0 when it has none.
    pub count: u64,
    pub refresh: Refresh,
    pub flags: Kind,
}

impl Shown {
    /// The screen changed to the picture: `event` is the card's time (when it is on the monotonic clock) and count.
    /// Some virtual cards give no time (0): then the time is now, and the program is told that it is not the card's.
    #[cfg_attr(not(feature = "drm"), allow(dead_code))]
    pub fn at_flip(event: Option<(Option<Duration>, u32)>, now: Duration, refresh: Refresh) -> Self {
        let count = event.map_or(0, |(_, count)| u64::from(count));
        match event.and_then(|(time, _)| time).filter(|t| !t.is_zero()) {
            Some(time) => Self { time, count, refresh, flags: Kind::Vsync | Kind::HwClock | Kind::HwCompletion },
            None => Self { time: now, count, refresh, flags: Kind::Vsync },
        }
    }

    /// What was asked about is on the screen already, or there is no telling when the screen changes: now, with no claim
    /// about how exact that is.
    pub fn now(now: Duration, count: u64, refresh: Refresh) -> Self {
        Self { time: now, count, refresh, flags: Kind::empty() }
    }
}

/// The time between two pictures of a screen, from its refresh rate in thousandths of a hertz.
#[cfg_attr(not(feature = "drm"), allow(dead_code))]
pub fn refresh_of(millihertz: i32) -> Refresh {
    match u64::try_from(millihertz) {
        Ok(rate) if rate > 0 => Refresh::Fixed(Duration::from_nanos(1_000_000_000_000 / rate)),
        _ => Refresh::Unknown,
    }
}

/// The requests of one picture. Dropped without an answer they are answered `discarded`.
#[derive(Debug, Default)]
pub struct Timing(Vec<SurfacePresentationFeedback>);

impl Timing {
    pub fn answer(mut self, output: &Output, shown: Shown) {
        for asked in &mut self.0 {
            asked.presented(output, CLOCK, shown.time, shown.refresh, shown.count, shown.flags);
        }
    }
}

impl State {
    pub fn now(&self) -> Duration {
        self.barriers.now().into()
    }

    /// Takes the requests of the surfaces that are in the picture just drawn for `output`. `states` says what is in it;
    /// with `whole` (the colour filter draws the screen as one piece) every surface of the screen counts as drawn.
    /// A window that lies across two screens is answered by the one that has most of it, so that its times come from
    /// one clock. What is covered up is not taken: its request waits, and is discarded by the next commit.
    pub fn take_timing(&self, output: &Output, states: &RenderElementStates, whole: bool) -> Timing {
        let mut surfaces = self.surfaces_on(output);
        if !self.lock.locked && self.space.outputs().nth(1).is_some() {
            for window in self.space.elements_for_output(output) {
                if self.output_for(window).as_ref() == Some(output) {
                    continue;
                }
                if let Some(toplevel) = window.toplevel() {
                    let elsewhere = tree_of(toplevel.wl_surface());
                    surfaces.retain(|s| !elsewhere.contains(s));
                }
            }
        }
        surfaces.retain(|s| whole || states.element_was_presented(s));
        let asked = surfaces.iter().filter_map(|surface| {
            let how = surface_presentation_feedback_flags_from_states(surface, None, states);
            with_states(surface, |s| SurfacePresentationFeedback::from_states(s, how))
        });
        Timing(asked.collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Duration = Duration::from_millis(5000);

    #[test]
    fn a_flip_has_the_cards_time_and_count() {
        let time = Duration::from_micros(4_998_123);
        let shown = Shown::at_flip(Some((Some(time), 77)), NOW, refresh_of(60_000));
        assert_eq!((shown.time, shown.count), (time, 77));
        assert_eq!(shown.flags, Kind::Vsync | Kind::HwClock | Kind::HwCompletion);
    }

    #[test]
    fn a_card_without_a_time_is_not_said_to_have_one() {
        // no time at all, a time on another clock, and the 0 of some virtual cards
        for event in [None, Some((None, 3)), Some((Some(Duration::ZERO), 3))] {
            let shown = Shown::at_flip(event, NOW, Refresh::Unknown);
            assert_eq!(shown.time, NOW);
            assert_eq!(shown.flags, Kind::Vsync);
            assert_eq!(shown.count, if event.is_some() { 3 } else { 0 });
        }
    }

    #[test]
    fn an_unchanged_screen_claims_nothing_about_its_time() {
        let shown = Shown::now(NOW, 9, Refresh::Unknown);
        assert_eq!((shown.time, shown.count, shown.flags), (NOW, 9, Kind::empty()));
    }

    #[test]
    fn the_refresh_time_comes_from_the_rate() {
        assert_eq!(refresh_of(60_000), Refresh::Fixed(Duration::from_nanos(16_666_666)));
        assert_eq!(refresh_of(165_000), Refresh::Fixed(Duration::from_nanos(6_060_606)));
        assert_eq!(refresh_of(0), Refresh::Unknown);
        assert_eq!(refresh_of(-1), Refresh::Unknown);
    }

    #[test]
    fn times_are_on_the_monotonic_clock() {
        // CLOCK_MONOTONIC, which is also the clock of the card's own times
        assert_eq!(CLOCK, 1);
    }
}
