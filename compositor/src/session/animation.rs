//! Short movements that show where something came from or went: a new window or menu fades in and rises into place,
//! a minimised window fades out towards the bar. Only the drawing moves: programs and clicks see the final place at once.

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use smithay::{desktop::Window, utils::{Logical, Point}};

use crate::state::State;

/// How long one takes, unless `ZOHARA_ANIMATION_MS` says otherwise (used by tests to catch one in the middle).
const USUAL_MS: u64 = 150;
/// How far a window travels while it appears or leaves, in points.
const RISE: f64 = 14.0;
const SINK: f64 = 40.0;

pub fn duration() -> Duration {
    let set = std::env::var("ZOHARA_ANIMATION_MS").ok().and_then(|v| v.parse().ok());
    Duration::from_millis(set.unwrap_or(USUAL_MS).min(10_000))
}

/// Fast at first and settling at the end. `t` is the part of the time gone, 0 to 1.
fn ease(t: f64) -> f64 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// How something looks at one moment: how solid, and how far below its place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub alpha: f32,
    pub down: i32,
}

impl Look {
    pub const RESTING: Look = Look { alpha: 1.0, down: 0 };

    fn arriving(t: f64) -> Look {
        let p = ease(t);
        Look { alpha: p as f32, down: ((1.0 - p) * RISE).round() as i32 }
    }

    fn leaving(t: f64) -> Look {
        let p = ease(t);
        Look { alpha: (1.0 - p) as f32, down: (p * SINK).round() as i32 }
    }
}

/// Kept with a window or a panel.
#[derive(Debug, Clone, Copy, Default)]
pub enum Arrival {
    #[default]
    Never,
    /// Placed, but with no picture yet: the clock starts at the first one.
    Awaited,
    Since(Instant),
}

pub type Mark = Cell<Arrival>;

impl Arrival {
    pub fn look(self, length: Duration) -> Look {
        match self {
            Arrival::Since(start) if !length.is_zero() && start.elapsed() < length => Look::arriving(start.elapsed().as_secs_f64() / length.as_secs_f64()),
            // not to be seen before it has something to show
            _ => Look::RESTING,
        }
    }
}

/// A window on its way off the screen, and where it was.
pub struct Leaving {
    pub window: Window,
    pub at: Point<i32, Logical>,
    pub since: Instant,
}

impl Leaving {
    /// `None` once it is over.
    pub fn look(&self, length: Duration) -> Option<Look> {
        (self.since.elapsed() < length).then(|| Look::leaving(self.since.elapsed().as_secs_f64() / length.as_secs_f64()))
    }
}

pub fn mark(window: &Window) -> Option<&Mark> {
    window.user_data().insert_if_missing(Mark::default);
    window.user_data().get::<Mark>()
}

impl State {
    pub fn animations_on(&self) -> bool {
        self.config.appearance.animations != Some(false)
    }

    /// A window that will appear once it has a picture.
    pub fn await_arrival(&self, window: &Window) {
        if let Some(mark) = mark(window) {
            mark.set(Arrival::Awaited);
        }
    }

    /// Starts the clock of a window that has been waiting for its first picture.
    pub fn arrive_if_ready(&self, window: &Window) {
        let size = window.geometry().size;
        if let Some(mark) = mark(window).filter(|m| matches!(m.get(), Arrival::Awaited)) {
            if size.w > 0 && size.h > 0 {
                mark.set(Arrival::Since(Instant::now()));
            }
        }
    }

    pub fn arrive_now(&self, window: &Window) {
        if let Some(mark) = mark(window) {
            mark.set(Arrival::Since(Instant::now()));
        }
    }

    pub fn leave(&mut self, window: &Window, at: Point<i32, Logical>) {
        let length = duration();
        self.leaving.retain(|l| l.look(length).is_some() && &l.window != window);
        if self.animations_on() {
            self.leaving.push(Leaving { window: window.clone(), at, since: Instant::now() });
        }
    }

    pub fn window_look(&self, window: &Window) -> Look {
        if !self.animations_on() {
            return Look::RESTING;
        }
        mark(window).map_or(Look::RESTING, |m| m.get().look(duration()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arriving_ends_in_place_and_leaving_ends_unseen() {
        assert_eq!(Look::arriving(0.0), Look { alpha: 0.0, down: 14 });
        assert_eq!(Look::arriving(1.0), Look::RESTING);
        assert_eq!(Look::leaving(0.0), Look::RESTING);
        assert_eq!(Look::leaving(1.0), Look { alpha: 0.0, down: 40 });
        let middle = Look::arriving(0.5);
        assert!(middle.alpha > 0.5 && middle.alpha < 1.0, "fast at first: {middle:?}");
    }

    #[test]
    fn what_never_arrived_rests() {
        assert_eq!(Arrival::Never.look(Duration::from_secs(1)), Look::RESTING);
        assert_eq!(Arrival::Since(Instant::now()).look(Duration::ZERO), Look::RESTING);
    }
}
