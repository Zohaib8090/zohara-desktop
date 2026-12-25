//! Shaking a dragged window's title bar: the pointer swings from side to side, and the other windows of the desktop go
//! down. Shaking again brings them back (`windows.rs`, `shake_window`). Only the sideways movement counts.
use std::time::{Duration, Instant};

/// The swings must come within this time of each other.
const WINDOW: Duration = Duration::from_millis(900);
/// Each swing goes at least this far (logical pixels) before it turns.
const MIN_SWING: f64 = 60.0;
/// Direction changes needed: three turns make a shake (four swings).
const TURNS: usize = 3;

#[derive(Default)]
pub struct Shake {
    /// The sideways positions of the pointer in the last `WINDOW`.
    points: Vec<(Instant, f64)>,
}

impl Shake {
    /// Forgets the movement, when a drag ends.
    pub fn clear(&mut self) {
        self.points.clear();
    }

    /// Notes where the pointer is. True when it has just shaken; the movement is forgotten then, so one shake gives
    /// one answer.
    pub fn push(&mut self, now: Instant, x: f64) -> bool {
        self.points.retain(|(t, _)| now.duration_since(*t) <= WINDOW);
        self.points.push((now, x));
        let xs: Vec<f64> = self.points.iter().map(|(_, x)| *x).collect();
        if turns(&xs, MIN_SWING) >= TURNS {
            self.points.clear();
            return true;
        }
        false
    }
}

/// How many times the movement turns back: each turn is a swing of at least `min` from the last turn, the other way.
pub fn turns(xs: &[f64], min: f64) -> usize {
    let Some((&first, rest)) = xs.split_first() else { return 0 };
    let mut pivot = first;
    let mut dir = 0.0_f64;
    let mut count = 0;
    for &x in rest {
        if dir == 0.0 {
            if (x - pivot).abs() >= min {
                dir = (x - pivot).signum();
                pivot = x;
            }
        } else if (x - pivot) * dir > 0.0 {
            // still going the same way: the far end moves on
            pivot = x;
        } else if (pivot - x) * dir >= min {
            count += 1;
            dir = -dir;
            pivot = x;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sideways_swing_is_counted_at_each_turn() {
        assert_eq!(turns(&[0.0, 100.0], 60.0), 0, "one swing is not a turn");
        assert_eq!(turns(&[0.0, 100.0, 0.0], 60.0), 1);
        assert_eq!(turns(&[0.0, 100.0, 0.0, 100.0, 0.0], 60.0), 3);
    }

    #[test]
    fn small_wobbles_and_steady_movement_are_not_a_shake() {
        assert_eq!(turns(&[0.0, 30.0, 0.0, 30.0, 0.0, 30.0, 0.0], 60.0), 0);
        assert_eq!(turns(&[0.0, 50.0, 100.0, 150.0, 200.0], 60.0), 0);
        assert_eq!(turns(&[], 60.0), 0);
    }

    #[test]
    fn a_shake_is_seen_once_and_only_when_quick() {
        let t0 = Instant::now();
        let mut shake = Shake::default();
        let swings = [0.0, 120.0, 0.0, 120.0, 0.0];
        let mut seen = 0;
        for (i, x) in swings.iter().enumerate() {
            if shake.push(t0 + Duration::from_millis(60 * i as u64), *x) {
                seen += 1;
            }
        }
        assert_eq!(seen, 1);
        // the same swings spread over several seconds are not a shake
        let mut slow = Shake::default();
        let seen_slow = swings.iter().enumerate().filter(|(i, x)| slow.push(t0 + Duration::from_millis(600 * *i as u64), **x)).count();
        assert_eq!(seen_slow, 0);
    }
}
