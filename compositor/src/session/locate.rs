//! Finding the pointer. Ctrl pressed and let go with nothing else in between draws a ring round the pointer that closes in
//! on it (`[accessibility] locate_pointer`). Shaking the pointer quickly (a few quick swings from side to side) makes it
//! larger for as long as the shaking lasts (`shake_pointer`). A drag is never counted as a shake (`pointer_to` leaves
//! grabs and held buttons out). Nothing is done while the screen is locked, and no ring is in a capture. The ring is
//! drawn by `render/locate.rs` and the large pointer by `render.rs`; the decisions are here and tested alone.

use std::time::{Duration, Instant};

use crate::key_hints::Alone;

/// How long the ring takes to close in on the pointer.
pub const CLOSE: Duration = Duration::from_millis(700);
/// How long the pointer stays large after the last shake.
pub const GROW: Duration = Duration::from_millis(1200);
/// How long the pointer takes to reach its full size, and to come back.
const EASE: Duration = Duration::from_millis(300);
/// How many times as large a shaken pointer gets.
pub const LARGEST: f64 = 4.0;
/// The ring's radius in logical pixels at the start and at the end of closing in.
const CLOSE_FROM: f64 = 160.0;
const CLOSE_TO: f64 = 12.0;
/// Dots that make up a ring.
pub const DOTS: usize = 48;

/// What is drawn round the pointer now: its radius in logical pixels and how strong it is (0 to 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ring {
    pub radius: f64,
    pub alpha: f32,
}

/// The ring for Ctrl let go alone, `elapsed` after it began. None when it is over. With `animated` off it stays at its
/// final size for the same time and does not close in.
pub fn closing(elapsed: Duration, animated: bool) -> Option<Ring> {
    if elapsed >= CLOSE {
        return None;
    }
    let t = elapsed.as_secs_f64() / CLOSE.as_secs_f64();
    if !animated {
        return Some(Ring { radius: CLOSE_TO, alpha: 1.0 });
    }
    // closes in quickly at first and slows as it reaches the pointer
    let eased = 1.0 - (1.0 - t) * (1.0 - t);
    Some(Ring { radius: CLOSE_FROM + (CLOSE_TO - CLOSE_FROM) * eased, alpha: (1.0 - t) as f32 })
}

/// How many times as large the pointer is drawn: `since_first` after the shaking began, `since_last` after it was last
/// seen. It grows, stays, and comes back.
pub fn grown(since_first: Duration, since_last: Duration, animated: bool) -> f64 {
    if since_last >= GROW {
        return 1.0;
    }
    if !animated {
        return LARGEST;
    }
    let up = since_first.as_secs_f64() / EASE.as_secs_f64();
    let down = (GROW - since_last).as_secs_f64() / EASE.as_secs_f64();
    1.0 + (LARGEST - 1.0) * up.min(down).min(1.0)
}

/// The centres of the dots that make a ring of `radius` round `centre`, `count` of them, starting at the top.
pub fn dots(centre: (f64, f64), radius: f64, count: usize) -> Vec<(f64, f64)> {
    (0..count)
        .map(|i| {
            let angle = std::f64::consts::TAU * i as f64 / count as f64 - std::f64::consts::FRAC_PI_2;
            (centre.0 + radius * angle.cos(), centre.1 + radius * angle.sin())
        })
        .collect()
}

/// The ring for Ctrl, and the shaking of the pointer.
#[derive(Debug, Default)]
pub struct Locate {
    /// Ctrl pressed and let go alone (the same rule as Super's, see `key_hints`).
    pub ctrl: Alone,
    closing: Option<Instant>,
    /// When the shaking began and when it was last seen.
    shaken: Option<(Instant, Instant)>,
}

impl Locate {
    /// Ctrl was let go alone: the ring closes in now.
    pub fn start_closing(&mut self, now: Instant) {
        self.closing = Some(now);
    }

    /// The pointer was shaken: it grows, or stays large.
    pub fn shook(&mut self, now: Instant) {
        let first = self.shaken.filter(|(_, last)| now.saturating_duration_since(*last) < GROW).map_or(now, |(first, _)| first);
        self.shaken = Some((first, now));
    }

    /// The ring to draw at `now`, if any.
    pub fn ring(&self, now: Instant, animated: bool) -> Option<Ring> {
        self.closing.and_then(|t| closing(now.saturating_duration_since(t), animated))
    }

    /// The size the pointer is drawn at, 1.0 when it is as usual.
    pub fn pointer_size(&self, now: Instant, animated: bool) -> f64 {
        self.shaken.map_or(1.0, |(first, last)| grown(now.saturating_duration_since(first), now.saturating_duration_since(last), animated))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn the_closing_ring_shrinks_to_the_pointer_and_ends() {
        let start = closing(Duration::ZERO, true).unwrap();
        assert_eq!(start.radius, CLOSE_FROM);
        assert_eq!(start.alpha, 1.0);
        let mid = closing(MS(350), true).unwrap();
        assert!(mid.radius < CLOSE_FROM && mid.radius > CLOSE_TO);
        let late = closing(MS(650), true).unwrap();
        assert!(late.radius < mid.radius && late.alpha < mid.alpha);
        assert!(closing(CLOSE, true).is_none(), "over when it reaches the time");
    }

    #[test]
    fn with_animation_off_the_ring_is_still_for_the_same_time() {
        assert_eq!(closing(MS(300), false), Some(Ring { radius: CLOSE_TO, alpha: 1.0 }));
        assert!(closing(CLOSE, false).is_none());
    }

    #[test]
    fn a_shaken_pointer_grows_stays_and_comes_back() {
        let t0 = Instant::now();
        let mut l = Locate::default();
        assert_eq!(l.pointer_size(t0, true), 1.0);
        l.shook(t0);
        let early = l.pointer_size(t0 + MS(100), true);
        assert!(early > 1.0 && early < LARGEST, "{early}");
        assert_eq!(l.pointer_size(t0 + MS(500), true), LARGEST);
        // shaken again: it stays large, and does not start small again
        l.shook(t0 + MS(900));
        assert_eq!(l.pointer_size(t0 + MS(901), true), LARGEST);
        let back = l.pointer_size(t0 + MS(2000), true);
        assert!(back > 1.0 && back < LARGEST, "{back}");
        assert_eq!(l.pointer_size(t0 + MS(2100), true), 1.0);
        assert_eq!(l.pointer_size(t0 + MS(100), false), LARGEST, "reduced animation: full size at once");
    }

    #[test]
    fn a_ring_is_made_of_evenly_spaced_dots() {
        let ring = dots((100.0, 100.0), 50.0, 4);
        assert_eq!(ring.len(), 4);
        let (x, y) = ring[0];
        assert!((x - 100.0).abs() < 1e-9 && (y - 50.0).abs() < 1e-9, "the first dot is at the top");
        for (x, y) in &ring {
            let d = ((x - 100.0).powi(2) + (y - 100.0).powi(2)).sqrt();
            assert!((d - 50.0).abs() < 1e-9);
        }
        assert_eq!(dots((0.0, 0.0), 1.0, DOTS).len(), DOTS);
    }

    #[test]
    fn ctrl_alone_is_the_same_rule_as_super_alone() {
        let mut ctrl = Alone::default();
        ctrl.press();
        assert!(ctrl.release(), "let go alone");
        ctrl.press();
        ctrl.spoil();
        assert!(!ctrl.release(), "a key or a click in between spoils it");
    }
}
