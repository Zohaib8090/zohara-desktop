//! Slowing down the windows nobody can see. A window whose whole area lies inside the opaque part of a full-screen or
//! maximised window above it is hidden, so its program is told to draw its next picture at most once a second. Only
//! the arithmetic is here: `state` finds the windows, their areas and what each declares opaque.

use std::time::Duration;

use smithay::utils::{Logical, Rectangle};

/// How often a hidden window is told to draw.
pub const EVERY: Duration = Duration::from_secs(1);

/// A window above another, as far as hiding goes: whether it fills its screen, how solid it is drawn, and the
/// rectangles it declares opaque, on the desktop. A window that declares nothing opaque hides nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct Cover {
    pub fills: bool,
    pub opacity: f32,
    pub opaque: Vec<Rectangle<i32, Logical>>,
}

/// Whether `area` (the window with its frame and popups) lies wholly inside one rectangle that a cover declares opaque.
/// Only a full-screen or maximised cover that is drawn solid hides. It is conservative: an area that spans two of a
/// cover's rectangles is not hidden.
pub fn hidden(area: Rectangle<i32, Logical>, above: &[Cover]) -> bool {
    above.iter().any(|c| c.fills && c.opacity >= 1.0 && c.opaque.iter().any(|r| r.contains_rect(area)))
}

/// The windows above element `i` of a list that runs from the bottom up, as `Space::elements` lists them.
pub fn above<T>(all: &[T], i: usize) -> &[T] {
    all.get(i + 1..).unwrap_or(&[])
}

/// Whether a window may be told to draw now: always when it is not hidden, else once a second at most.
pub fn due(last: Option<Duration>, now: Duration, hidden: bool) -> bool {
    !hidden || last.is_none_or(|l| now.saturating_sub(l) >= EVERY)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    fn full(opaque: Vec<Rectangle<i32, Logical>>) -> Cover {
        Cover { fills: true, opacity: 1.0, opaque }
    }

    #[test]
    fn a_window_inside_a_solid_full_screen_cover_is_hidden() {
        let cover = [full(vec![rect(0, 0, 1280, 800)])];
        assert!(hidden(rect(100, 100, 400, 300), &cover));
        assert!(hidden(rect(0, 0, 1280, 800), &cover), "the whole cover is inside itself");
    }

    #[test]
    fn one_pixel_outside_the_cover_hides_nothing() {
        let cover = [full(vec![rect(0, 0, 1280, 800)])];
        assert!(!hidden(rect(-1, 100, 400, 300), &cover));
        assert!(!hidden(rect(100, 100, 1181, 300), &cover), "one column past the right edge");
        assert!(!hidden(rect(100, 700, 400, 101), &cover), "one row past the bottom edge");
    }

    #[test]
    fn a_translucent_cover_hides_nothing() {
        let seen_through = Cover { fills: true, opacity: 0.8, opaque: vec![rect(0, 0, 1280, 800)] };
        assert!(!hidden(rect(100, 100, 400, 300), &[seen_through]));
        let undeclared = full(Vec::new());
        assert!(!hidden(rect(100, 100, 400, 300), &[undeclared]), "a program that declares no opaque part is seen through");
    }

    #[test]
    fn a_cover_that_is_not_full_screen_hides_nothing() {
        let floating = Cover { fills: false, opacity: 1.0, opaque: vec![rect(0, 0, 1280, 800)] };
        assert!(!hidden(rect(100, 100, 400, 300), &[floating]));
    }

    #[test]
    fn a_popup_sticking_out_of_the_cover_is_not_hidden() {
        let cover = [full(vec![rect(0, 0, 1280, 800)])];
        // the window's area with a menu that reaches past the cover's edge
        let with_popup = rect(1100, 100, 300, 300);
        assert!(!hidden(with_popup, &cover));
    }

    #[test]
    fn an_area_across_two_of_a_covers_rectangles_is_not_hidden() {
        let cover = [full(vec![rect(0, 0, 640, 800), rect(640, 0, 640, 800)])];
        assert!(!hidden(rect(500, 100, 300, 300), &cover), "conservative: it lies in the union but not in one rectangle");
        assert!(hidden(rect(700, 100, 300, 300), &cover));
    }

    #[test]
    fn only_the_windows_above_can_cover_a_window() {
        let stack = ["bottom", "middle", "top"];
        assert_eq!(above(&stack, 0), &["middle", "top"]);
        assert_eq!(above(&stack, 2), &[] as &[&str]);
        // two solid full-screen windows: the one at 0 lies below the one at 1, so only 1 can hide 0
        let covers = [full(vec![rect(0, 0, 1280, 800)]), full(vec![rect(0, 0, 1280, 800)])];
        let area = rect(100, 100, 400, 300);
        assert!(hidden(area, above(&covers, 0)), "the window at 1 is above the one at 0");
        assert!(!hidden(area, above(&covers, 1)), "the one at 0 is below the one at 1");
    }

    #[test]
    fn a_hidden_window_is_told_to_draw_once_a_second() {
        let t = |ms| Duration::from_millis(ms);
        assert!(due(None, t(0), true), "the first time");
        assert!(due(Some(t(0)), t(5000), false), "never slowed when it is not hidden");
        assert!(!due(Some(t(1000)), t(1500), true));
        assert!(!due(Some(t(1000)), t(1999), true));
        assert!(due(Some(t(1000)), t(2000), true));
    }
}
