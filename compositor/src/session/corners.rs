//! The four outer corners of the whole arrangement of screens. A corner counts only when a screen has the corner point of
//! the arrangement: where the screens do not meet a corner of their bounding box, there is no corner there. Pushing the
//! pointer into one does the action of `[corners]` once, and the pointer must leave the corner before it counts again.

use smithay::utils::{Logical, Point, Rectangle};

/// Which outer corner the pointer is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Whether a screen has the pixel at (x, y).
fn covers(screens: &[Rectangle<i32, Logical>], x: i32, y: i32) -> bool {
    screens.iter().any(|r| x >= r.loc.x && x < r.loc.x + r.size.w && y >= r.loc.y && y < r.loc.y + r.size.h)
}

/// The corner of the arrangement the pointer is in, if it is in one. The corner pixel is reached when the pointer is
/// pushed against the edges; a pixel of slack covers a position that is not whole.
pub fn spot_at(at: Point<f64, Logical>, screens: &[Rectangle<i32, Logical>]) -> Option<Spot> {
    let first = screens.first()?;
    let (mut left, mut top, mut right, mut bottom) = (first.loc.x, first.loc.y, first.loc.x + first.size.w, first.loc.y + first.size.h);
    for r in screens {
        left = left.min(r.loc.x);
        top = top.min(r.loc.y);
        right = right.max(r.loc.x + r.size.w);
        bottom = bottom.max(r.loc.y + r.size.h);
    }
    let (x, y) = (right - 1, bottom - 1);
    let near = |ex: i32, ey: i32| (at.x - f64::from(ex)).abs() < 1.0 && (at.y - f64::from(ey)).abs() < 1.0;
    let found = [
        (Spot::TopLeft, left, top),
        (Spot::TopRight, x, top),
        (Spot::BottomLeft, left, y),
        (Spot::BottomRight, x, y),
    ];
    found
        .into_iter()
        .find(|&(_, ex, ey)| near(ex, ey) && covers(screens, ex, ey))
        .map(|(spot, _, _)| spot)
}

/// Remembers the corner the pointer was in, so that a corner acts once per visit.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Watch {
    inside: Option<Spot>,
}

impl Watch {
    /// The corner the pointer has just come into, or None. A visit that is refused still counts as a visit.
    pub fn enter(&mut self, now: Option<Spot>) -> Option<Spot> {
        let fresh = now.filter(|s| self.inside != Some(*s));
        self.inside = now;
        fresh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    fn at(x: f64, y: f64) -> Point<f64, Logical> {
        (x, y).into()
    }

    #[test]
    fn one_screen_has_four_corners() {
        let one = [screen(0, 0, 1280, 800)];
        assert_eq!(spot_at(at(0.0, 0.0), &one), Some(Spot::TopLeft));
        assert_eq!(spot_at(at(1279.0, 0.0), &one), Some(Spot::TopRight));
        assert_eq!(spot_at(at(0.0, 799.0), &one), Some(Spot::BottomLeft));
        assert_eq!(spot_at(at(1279.0, 799.0), &one), Some(Spot::BottomRight));
        assert_eq!(spot_at(at(0.4, 0.6), &one), Some(Spot::TopLeft), "a position that is not whole");
    }

    #[test]
    fn the_middle_of_an_edge_is_no_corner() {
        let one = [screen(0, 0, 1280, 800)];
        assert_eq!(spot_at(at(2.0, 0.0), &one), None);
        assert_eq!(spot_at(at(640.0, 400.0), &one), None);
        assert_eq!(spot_at(at(-3.0, 0.0), &one), None, "off the screens");
    }

    #[test]
    fn a_corner_where_two_screens_meet_is_no_corner() {
        // the second screen sits lower right: the top right corner of the whole is not on any screen
        let two = [screen(0, 0, 1280, 800), screen(1280, 800, 1280, 800)];
        assert_eq!(spot_at(at(0.0, 0.0), &two), Some(Spot::TopLeft));
        assert_eq!(spot_at(at(2559.0, 0.0), &two), None);
        assert_eq!(spot_at(at(0.0, 799.0), &two), None, "the arrangement goes on below the first screen");
        assert_eq!(spot_at(at(0.0, 1599.0), &two), None, "no screen has this corner");
        assert_eq!(spot_at(at(2559.0, 1599.0), &two), Some(Spot::BottomRight));
    }

    #[test]
    fn side_by_side_screens_have_outer_corners_only() {
        let two = [screen(0, 0, 1280, 800), screen(1280, 0, 1920, 1080)];
        assert_eq!(spot_at(at(3199.0, 0.0), &two), Some(Spot::TopRight));
        assert_eq!(spot_at(at(1279.0, 0.0), &two), None, "the join between two screens");
        assert_eq!(spot_at(at(1280.0, 0.0), &two), None);
        assert_eq!(spot_at(at(1279.0, 799.0), &two), None);
    }

    #[test]
    fn no_screens_no_corner() {
        assert_eq!(spot_at(at(0.0, 0.0), &[]), None);
    }

    #[test]
    fn a_corner_acts_once_per_visit() {
        let mut watch = Watch::default();
        assert_eq!(watch.enter(Some(Spot::TopLeft)), Some(Spot::TopLeft));
        assert_eq!(watch.enter(Some(Spot::TopLeft)), None, "still in it");
        assert_eq!(watch.enter(None), None);
        assert_eq!(watch.enter(Some(Spot::TopLeft)), Some(Spot::TopLeft), "a new visit");
    }

    #[test]
    fn a_refused_visit_still_counts() {
        let mut watch = Watch::default();
        // the pointer came in while a button was held: the caller ignores the result
        let _ = watch.enter(Some(Spot::BottomRight));
        assert_eq!(watch.enter(Some(Spot::BottomRight)), None, "released inside: no second go");
    }
}
