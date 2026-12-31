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

/// The overview's cube (`cube_browse.rs`): every desktop a side of a prism that is turned by hand.
/// Fewer sides than this look flat from the front, so a prism has at least this many; the sides without a desktop of
/// their own are filled by going round again.
const LEAST_SIDES: usize = 6;
/// How far back the overview's cube stands: the front side takes about half the screen, between the strip of desktops
/// and the tray of windows.
pub const AWAY: f64 = 1.9;

/// The angle from one side to the next.
pub fn side(count: usize) -> f64 {
    std::f64::consts::TAU / count.max(LEAST_SIDES) as f64
}

/// From the middle of the prism to the middle of a side that is two units wide.
pub fn depth(count: usize) -> f64 {
    1.0 / (side(count) / 2.0).tan()
}

/// Which desktops are drawn while the prism is at `pos` (in desktops, any number), each with its angle. A desktop is
/// taken the shortest way round, so there is one on both sides of the front one.
pub fn sides(pos: f64, count: usize) -> Vec<(usize, f64)> {
    let n = count.max(1) as f64;
    (0..count.max(1))
        .map(|d| {
            let away = (d as f64 - pos + n / 2.0).rem_euclid(n) - n / 2.0;
            (d, away * side(count))
        })
        .collect()
}

/// The desktop at the front at `pos`.
pub fn front(pos: f64, count: usize) -> usize {
    (pos.round().rem_euclid(count.max(1) as f64)) as usize
}

/// The place nearest to `pos` that has `desktop` at the front.
pub fn nearest(pos: f64, desktop: usize, count: usize) -> f64 {
    let n = count.max(1) as f64;
    desktop as f64 + n * ((pos - desktop as f64) / n).round()
}

/// The overview's cube is seen from a bit above: this many degrees, when it stands all the way back.
pub const TILT: f64 = 25.0;
/// How far dragging up and down may tip it, in degrees more or less than `TILT`.
pub const TIP: (f64, f64) = (-25.0, 20.0);

/// How the overview's cube is looked at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub zoom: f64,
    /// How far down the eye looks, in radians. It goes round the middle of the front side, which stays where it is.
    pub tilt: f64,
    /// The middle of the cube across the screen (0 the screen's, 1 its right edge) and its size: it makes room for the
    /// side panel.
    pub shift: f64,
    pub scale: f64,
}

/// The camera for a cube standing `zoom` back, tipped `tip` degrees by hand, with `panel` of the screen's width taken on
/// the left. A side that fills the screen (zoom 1) is looked at straight, over the whole screen.
pub fn camera(zoom: f64, tip: f64, panel: f64) -> Camera {
    let out = ((zoom - 1.0) / (AWAY - 1.0)).clamp(0.0, 1.0);
    Camera { zoom, tilt: ((TILT + tip.clamp(TIP.0, TIP.1)) * out).to_radians(), shift: panel * out, scale: 1.0 - panel * out }
}

/// Whether the side at `angle` is turned towards the eye.
pub fn seen(angle: f64, depth: f64, tilt: f64) -> bool {
    (depth + 3.0 * tilt.cos()) * angle.cos() > depth
}

/// The desktop whose side is under a point of the screen, `p` from -1 to 1 across and down. The same lines as the shader
/// in `render/cube.rs` follows.
pub fn hit(p: (f64, f64), pos: f64, count: usize, camera: Camera) -> Option<usize> {
    let depth = depth(count);
    let (x, y) = ((p.0 - camera.shift) / camera.scale * camera.zoom, p.1 / camera.scale * camera.zoom);
    let (st, ct) = camera.tilt.sin_cos();
    // the eye, and the way from it through the point
    let (oy, oz) = (-3.0 * st, depth + 3.0 * ct);
    let (dy, dz) = (y * ct + 3.0 * st, y * st - 3.0 * ct);
    sides(pos, count).into_iter().find_map(|(desktop, angle)| {
        let (s, c) = angle.sin_cos();
        let towards = x * s + dz * c;
        if !seen(angle, depth, camera.tilt) || towards >= 0.0 {
            return None;
        }
        let t = (depth - oz * c) / towards;
        let (hx, hy, hz) = (x * t, oy + dy * t, oz + dz * t);
        ((hx * c - hz * s).abs() <= 1.0 && hy.abs() <= 1.0).then_some(desktop)
    })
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

    #[test]
    fn the_overview_cube_has_a_side_each_way_round_the_front_one() {
        let at: Vec<i64> = sides(0.0, 4).iter().map(|(_, a)| (a / side(4)).round() as i64).collect();
        assert_eq!(at, [0, 1, -2, -1]);
        assert_eq!(front(0.4, 4), 0);
        assert_eq!(front(-0.6, 4), 3);
        assert_eq!(front(8.0, 4), 0);
        assert_eq!(nearest(3.9, 0, 4), 4.0);
        assert_eq!(nearest(-0.9, 3, 4), -1.0);
    }

    #[test]
    fn a_point_of_the_screen_finds_the_side_under_it() {
        // the middle is the front side, at its edge the neighbours, and far out nothing
        let flat = camera(AWAY, -TILT, 0.0);
        assert_eq!(flat.tilt, 0.0);
        assert_eq!(hit((0.0, 0.0), 0.0, 4, flat), Some(0));
        assert_eq!(hit((0.0, 0.0), 1.0, 4, flat), Some(1));
        assert_eq!(hit((0.6, 0.0), 0.0, 4, flat), Some(1));
        assert_eq!(hit((-0.6, 0.0), 0.0, 4, flat), Some(3));
        assert_eq!(hit((0.0, 0.95), 0.0, 4, flat), None);
        // standing close, the front side fills the screen, however it was tipped
        assert_eq!(hit((0.99, 0.99), 0.0, 4, camera(1.0, TIP.1, 0.3)), Some(0));
    }

    #[test]
    fn a_tipped_cube_is_hit_where_it_is_seen() {
        let tipped = camera(AWAY, 0.0, 0.0);
        assert!((tipped.tilt - TILT.to_radians()).abs() < 1e-9);
        // the middle of the front side stays in the middle of the screen
        for tip in [TIP.0, 0.0, TIP.1] {
            for count in [2, 4, 16] {
                assert_eq!(hit((0.0, 0.0), 0.0, count, camera(AWAY, tip, 0.0)), Some(0), "{tip} {count}");
            }
        }
        assert_eq!(hit((0.6, 0.0), 0.0, 4, tipped), Some(1));
        assert_eq!(hit((-0.6, 0.0), 0.0, 4, tipped), Some(3));
        // seen from above the near top edge is wide and low, the bottom edge narrow and higher than on a flat cube
        let flat = camera(AWAY, -TILT, 0.0);
        assert_eq!(hit((0.0, 0.48), 0.0, 4, flat), Some(0));
        assert_eq!(hit((0.0, 0.48), 0.0, 4, tipped), None);
        assert_eq!(hit((0.0, -0.54), 0.0, 4, flat), None);
        assert_eq!(hit((0.0, -0.54), 0.0, 4, tipped), Some(0));
        // the tip has limits
        assert_eq!(camera(AWAY, 90.0, 0.0), camera(AWAY, TIP.1, 0.0));
        assert_eq!(camera(AWAY, -90.0, 0.0), flat);
    }

    #[test]
    fn the_cube_moves_over_and_shrinks_for_the_side_panel() {
        let beside = camera(AWAY, 0.0, 0.25);
        assert_eq!((beside.shift, beside.scale), (0.25, 0.75));
        // its front side is in the middle of the room left of the panel, and not under the panel
        assert_eq!(hit((0.25, 0.0), 0.0, 4, beside), Some(0));
        assert_eq!(hit((0.25 - 0.75 * 0.6, 0.0), 0.0, 4, beside), Some(3));
        assert_eq!(hit((0.25 + 0.75 * 0.6, 0.0), 0.0, 4, beside), Some(1));
        let half = camera(1.0 + (AWAY - 1.0) / 2.0, 0.0, 0.2);
        assert!((half.shift - 0.1).abs() < 1e-9 && (half.tilt - (TILT / 2.0).to_radians()).abs() < 1e-9);
    }
}
