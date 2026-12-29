//! `[desktops] switch_style = "cube"`: changing desktops turns a cube, the desktop left on one face and the one coming on
//! the face beside it. Here is what there is to know without a graphics card; `render/cube.rs` draws it.

use std::{
    f64::consts::{FRAC_PI_2, PI},
    time::{Duration, Instant},
};

/// A turn takes this many times as long as a slide: there is something to see.
pub const LONGER: u32 = 2;

/// How far the cube stands back half way through, as a part of its size.
const BACK: f64 = 0.45;

/// A turn under way, from the desktop left to the one shown.
#[derive(Debug, Clone, Copy)]
pub struct Turn {
    pub from: usize,
    /// The new desktop comes from the right.
    pub right: bool,
    pub since: Instant,
    /// How much of the turn the fingers of a swipe had done already (0 to 1).
    pub start: f64,
}

impl Turn {
    /// How much of the turn is done; `None` once it is over. It starts where the fingers were and slows down at the end.
    pub fn progress(&self, length: Duration) -> Option<f64> {
        let length = length * LONGER;
        let elapsed = self.since.elapsed();
        (elapsed < length).then(|| eased(self.start, elapsed.as_secs_f64() / length.as_secs_f64()))
    }
}

fn eased(start: f64, t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    start + (1.0 - start) * (1.0 - (1.0 - t).powi(3))
}

/// What one picture of the turn looks like: the angle of the face left, of the face coming (both in radians, 0 towards
/// the person, positive to the right), and how much further away the cube is than a screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub left_face: f64,
    pub coming_face: f64,
    pub zoom: f64,
}

pub fn pose(progress: f64, right: bool) -> Pose {
    let p = progress.clamp(0.0, 1.0);
    let way = if right { 1.0 } else { -1.0 };
    Pose { left_face: -way * p * FRAC_PI_2, coming_face: way * (1.0 - p) * FRAC_PI_2, zoom: 1.0 + BACK * (PI * p).sin() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_begins_with_one_face_flat_and_ends_with_the_other() {
        let start = pose(0.0, true);
        assert_eq!((start.left_face, start.coming_face), (0.0, FRAC_PI_2));
        assert!((start.zoom - 1.0).abs() < 1e-9);
        let end = pose(1.0, true);
        assert_eq!((end.left_face, end.coming_face), (-FRAC_PI_2, 0.0));
        assert!((end.zoom - 1.0).abs() < 1e-9);
        assert!(pose(0.5, true).zoom > 1.4);
    }

    #[test]
    fn the_other_way_is_the_mirror() {
        let (right, left) = (pose(0.3, true), pose(0.3, false));
        assert_eq!((right.left_face, right.coming_face), (-left.left_face, -left.coming_face));
    }

    #[test]
    fn springing_back_is_the_same_cube_seen_from_the_other_end() {
        // fingers at 0.3 towards the right, then let go: the face coming becomes the one left
        let (held, back) = (pose(0.3, true), pose(0.7, false));
        assert!((back.left_face - held.coming_face).abs() < 1e-9);
        assert!((back.coming_face - held.left_face).abs() < 1e-9);
    }

    #[test]
    fn a_turn_goes_on_from_where_the_fingers_were() {
        assert_eq!(eased(0.4, 0.0), 0.4);
        assert_eq!(eased(0.4, 1.0), 1.0);
        assert!(eased(0.0, 0.5) > 0.5, "quick at first, slow at the end");
    }
}
