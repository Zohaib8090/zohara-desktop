//! The magnifier (Super+plus, Super+minus, Super+0): the screen the view is on is drawn larger. The view follows the
//! pointer, and goes to the middle of the window that gets the keyboard. It is "proportional": the point the view is
//! aimed at is drawn where it would be without the magnifier, and the rest grows out from it. So the pointer is drawn
//! where it really is on the screen, every part of the screen can be reached, and a device that names places on the
//! screen (a tablet, a virtual machine's mouse) does not chase its own view. There are `STEPS` steps up to eight times.
//! A step and a jump to another window glide, or happen at once with reduced animation; the pointer is followed at
//! once. Screenshots are never magnified. The decisions are here, apart from the drawing (`render.rs`), so they can be
//! tested alone.

use std::cell::Cell;
use std::time::Instant;

use smithay::utils::{Logical, Physical, Point, Rectangle};

/// How many times the zoom can be pressed up.
pub const STEPS: u8 = 8;
/// The zoom at the last step.
pub const MOST: f64 = 8.0;
/// How quickly the view and the zoom catch up, per second (larger is quicker).
const CATCH_UP: f64 = 8.0;

/// The zoom for a step: 1.0 is off, the last step is `MOST`, and each is the same times the one before.
pub fn factor_of(level: u8) -> f64 {
    MOST.powf(f64::from(level.min(STEPS)) / f64::from(STEPS))
}

/// The top-left corner, in the desktop's logical pixels, of the part of `area` that a view aimed at `centre` shows at
/// `factor`. The aim (kept inside `area`) stays at the same place on the screen.
pub fn view_loc(area: Rectangle<f64, Logical>, centre: Point<f64, Logical>, factor: f64) -> Point<f64, Logical> {
    let out = if factor > 1.0 { 1.0 - 1.0 / factor } else { 0.0 };
    let x = (centre.x - area.loc.x).clamp(0.0, area.size.w.max(0.0));
    let y = (centre.y - area.loc.y).clamp(0.0, area.size.h.max(0.0));
    Point::from((area.loc.x + x * out, area.loc.y + y * out))
}

/// Where the view goes when a window gets the keyboard: its middle, or the pointer when that is on it already (the
/// view may be away at another window).
pub fn look_at(window: Rectangle<f64, Logical>, pointer: Point<f64, Logical>) -> Point<f64, Logical> {
    if window.contains(pointer) {
        return pointer;
    }
    Point::from((window.loc.x + window.size.w / 2.0, window.loc.y + window.size.h / 2.0))
}

/// Which of the screens holds `at`, or else lies nearest to it: that one alone is magnified.
pub fn nearest(areas: &[Rectangle<f64, Logical>], at: Point<f64, Logical>) -> Option<usize> {
    let away = |a: &Rectangle<f64, Logical>| {
        let dx = (a.loc.x - at.x).max(at.x - (a.loc.x + a.size.w)).max(0.0);
        let dy = (a.loc.y - at.y).max(at.y - (a.loc.y + a.size.h)).max(0.0);
        // a point on the shared edge of two screens belongs to the one it is inside
        (dx * dx + dy * dy, !a.contains(at))
    };
    (0..areas.len()).min_by(|&i, &j| away(&areas[i]).partial_cmp(&away(&areas[j])).unwrap_or(std::cmp::Ordering::Equal))
}

/// The origin to give `RescaleRenderElement`, so that a point at `view` (physical pixels, relative to the screen)
/// lands at the screen's corner after the scale. A point `p` then lands at `(p - view) * factor`.
pub fn rescale_origin(view: Point<f64, Physical>, factor: f64) -> Point<i32, Physical> {
    if factor <= 1.0 {
        return Point::from((0, 0));
    }
    let k = factor / (factor - 1.0);
    Point::from(((view.x * k).round() as i32, (view.y * k).round() as i32))
}

/// Two scalings as one: first `inner` times about `a`, then `outer` times about `b`. Used for the grown pointer on a
/// magnified screen.
pub fn both(a: Point<i32, Physical>, inner: f64, b: Point<i32, Physical>, outer: f64) -> (Point<i32, Physical>, f64) {
    let factor = inner * outer;
    if factor <= 1.0 {
        return (a, 1.0);
    }
    // p goes to ((p - a) * inner + a - b) * outer + b, which is (p - o) * factor + o
    let o = |a: i32, b: i32| ((f64::from(a) * (inner - 1.0) * outer + f64::from(b) * (outer - 1.0)) / (factor - 1.0)).round() as i32;
    (Point::from((o(a.x, b.x), o(a.y, b.y))), factor)
}

/// The desktop point that a screen point shows, when the view starts at `view` and the picture is `factor` times
/// larger: `offset` is the screen point, counted from the screen's corner.
pub fn behind(view: Point<f64, Logical>, offset: Point<f64, Logical>, factor: f64) -> Point<f64, Logical> {
    Point::from((view.x + offset.x / factor, view.y + offset.y / factor))
}

/// The part of the way gone after `secs` seconds (1.0 with `reduced`: there at once).
pub fn gone(secs: f64, reduced: bool) -> f64 {
    if reduced { 1.0 } else { 1.0 - (-CATCH_UP * secs.max(0.0)).exp() }
}

/// The magnifier's state. Cells, so that drawing (which only reads the state) can move the view on.
#[derive(Debug, Default)]
pub struct Magnifier {
    level: Cell<u8>,
    /// Where the view is aimed, and where it is now on the way there.
    centre: Cell<Option<Point<f64, Logical>>>,
    shown: Cell<Option<Point<f64, Logical>>>,
    /// The zoom now on the way to the step's (0 before the first use).
    zoom: Cell<f64>,
    last: Cell<Option<Instant>>,
}

impl Magnifier {
    /// Whether a step above none is chosen.
    pub fn on(&self) -> bool {
        self.level.get() > 0
    }

    /// The step chosen: 0 (off) to `STEPS`.
    pub fn level(&self) -> u8 {
        self.level.get()
    }

    /// One step more. Returns false when already at the top.
    pub fn zoom_in(&self) -> bool {
        let level = self.level.get();
        if level >= STEPS {
            return false;
        }
        self.level.set(level + 1);
        true
    }

    /// One step less; at the bottom the magnifier is off.
    pub fn zoom_out(&self) {
        self.level.set(self.level.get().saturating_sub(1));
    }

    /// Back to no zoom.
    pub fn reset(&self) {
        self.level.set(0);
    }

    /// The step set at once, as a kept choice gives it (a step above `STEPS` is `STEPS`).
    pub fn set_level(&self, level: u8) {
        self.level.set(level.min(STEPS));
    }

    /// The pointer is here: the view is there at once, or it would lag behind the hand.
    pub fn follow(&self, at: Point<f64, Logical>) {
        self.centre.set(Some(at));
        self.shown.set(Some(at));
    }

    /// The view goes over to here (the middle of a window that got the keyboard).
    pub fn aim(&self, at: Point<f64, Logical>) {
        self.centre.set(Some(at));
        if self.shown.get().is_none() {
            self.shown.set(Some(at));
        }
    }

    /// Where the view is aimed now and how much it magnifies, moved on from the last time it was asked for. None when
    /// there is nothing to magnify.
    pub fn view(&self, now: Instant, reduced: bool) -> Option<(Point<f64, Logical>, f64)> {
        let (wanted, zoom) = (factor_of(self.level.get()), self.zoom.get().max(1.0));
        if wanted <= 1.0 && zoom <= 1.0 {
            // at rest: the next step starts its glide from the moment it is first drawn
            self.last.set(None);
            return None;
        }
        let target = self.centre.get()?;
        let part = gone(self.last.get().map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f64()), reduced);
        self.last.set(Some(now));
        let from = self.shown.get().unwrap_or(target);
        let shown = Point::from((from.x + (target.x - from.x) * part, from.y + (target.y - from.y) * part));
        let mut next = zoom + (wanted - zoom) * part;
        if (next - wanted).abs() < 0.005 {
            next = wanted;
        }
        self.shown.set(Some(shown));
        self.zoom.set(next);
        (next > 1.0).then_some((shown, next))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    use smithay::utils::Size;

    fn area() -> Rectangle<f64, Logical> {
        Rectangle::new(Point::from((0.0, 0.0)), Size::from((1280.0, 800.0)))
    }

    #[test]
    fn eight_steps_reach_eight_times_and_no_more() {
        let m = Magnifier::default();
        assert!(!m.on());
        assert_eq!(factor_of(0), 1.0);
        for _ in 0..STEPS {
            assert!(m.zoom_in());
        }
        assert!(!m.zoom_in(), "the ninth press does nothing");
        assert!((factor_of(m.level()) - 8.0).abs() < 1e-9);
        assert!((1..=STEPS).all(|n| factor_of(n) > factor_of(n - 1)));
    }

    #[test]
    fn zooming_out_past_the_bottom_turns_it_off() {
        let m = Magnifier::default();
        m.zoom_in();
        m.zoom_in();
        m.zoom_out();
        assert!(m.on());
        m.zoom_out();
        m.zoom_out();
        assert!(!m.on());
        m.zoom_in();
        m.reset();
        assert!(!m.on());
    }

    #[test]
    fn the_point_aimed_at_stays_where_it_is_on_the_screen() {
        for at in [(0.0, 0.0), (300.0, 700.0), (640.0, 400.0), (1279.0, 799.0)] {
            let centre = Point::<f64, Logical>::from(at);
            for factor in [1.0, 2.0, 8.0] {
                let view = view_loc(area(), centre, factor);
                // drawn at (p - view) * factor
                assert!(((centre.x - view.x) * factor - centre.x).abs() < 1e-9, "{at:?} {factor}");
                assert!(((centre.y - view.y) * factor - centre.y).abs() < 1e-9, "{at:?} {factor}");
                // and the view never leaves the screen
                assert!(view.x >= 0.0 && view.y >= 0.0);
                assert!(view.x + 1280.0 / factor <= 1280.0 + 1e-9 && view.y + 800.0 / factor <= 800.0 + 1e-9);
                // so a touch or a click on that place of the picture finds the same point again
                let back = behind(view, centre, factor);
                assert!((back.x - centre.x).abs() < 1e-9 && (back.y - centre.y).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn a_screen_that_starts_away_from_zero_is_kept_in_its_own_place() {
        let second = Rectangle::new(Point::from((1280.0, 0.0)), Size::from((1920.0, 1080.0)));
        assert_eq!(view_loc(second, Point::from((0.0, 10.0)), 2.0), Point::from((1280.0, 5.0)), "an aim outside is pulled in");
    }

    #[test]
    fn a_focused_window_is_looked_at_and_the_pointers_window_from_the_pointer() {
        let window = Rectangle::new(Point::from((100.0, 100.0)), Size::from((200.0, 100.0)));
        assert_eq!(look_at(window, Point::from((900.0, 700.0))), Point::from((200.0, 150.0)));
        assert_eq!(look_at(window, Point::from((110.0, 190.0))), Point::from((110.0, 190.0)), "back to the pointer");
    }

    #[test]
    fn one_screen_alone_is_magnified() {
        let second = Rectangle::new(Point::from((1280.0, 0.0)), Size::from((1920.0, 1080.0)));
        let areas = [area(), second];
        assert_eq!(nearest(&areas, Point::from((10.0, 10.0))), Some(0));
        assert_eq!(nearest(&areas, Point::from((1280.0, 10.0))), Some(1), "the shared edge is the screen it is inside");
        assert_eq!(nearest(&areas, Point::from((1500.0, 900.0))), Some(1));
        assert_eq!(nearest(&areas, Point::from((-50.0, 900.0))), Some(0), "off every screen: the nearest");
        assert_eq!(nearest(&[], Point::from((0.0, 0.0))), None);
    }

    #[test]
    fn the_rescale_origin_puts_the_view_corner_at_the_screen_corner() {
        let factor = 2.5;
        let view = Point::<f64, Physical>::from((300.0, 200.0));
        let o = rescale_origin(view, factor);
        // a point p is drawn at (p - o) * factor + o; the view corner must come out at zero
        let at = |p: f64, o: i32| (p - f64::from(o)) * factor + f64::from(o);
        assert!(at(300.0, o.x).abs() < 1.5, "x: {}", at(300.0, o.x));
        assert!(at(200.0, o.y).abs() < 1.5, "y: {}", at(200.0, o.y));
        // the point one view-width further on lands at the far edge
        let w = 1280.0 / factor;
        assert!((at(300.0 + w, o.x) - 1280.0).abs() < 2.5);
        assert_eq!(rescale_origin(view, 1.0), Point::from((0, 0)), "off: no change");
    }

    #[test]
    fn two_scalings_are_one() {
        let at = |p: f64, o: i32, f: f64| (p - f64::from(o)) * f + f64::from(o);
        let (a, b) = (Point::<i32, Physical>::from((100, 40)), Point::<i32, Physical>::from((700, 500)));
        let (o, f) = both(a, 3.0, b, 2.0);
        assert_eq!(f, 6.0);
        for p in [0.0, 100.0, 130.0] {
            assert!((at(p, o.x, f) - at(at(p, a.x, 3.0), b.x, 2.0)).abs() <= 3.0, "{p}");
        }
        assert_eq!(both(a, 1.0, b, 1.0), (a, 1.0));
        let (o, f) = both(a, 3.0, b, 1.0);
        assert_eq!((o, f), (a, 3.0), "no magnifier: the pointer grows about its tip");
    }

    #[test]
    fn a_touch_on_the_picture_hits_what_is_drawn_there() {
        // the view starts at (100, 50) and is twice as large: the screen's middle shows (100 + 640 / 2, 50 + 400 / 2)
        let at = behind(Point::from((100.0, 50.0)), Point::from((640.0, 400.0)), 2.0);
        assert_eq!(at, Point::from((420.0, 250.0)));
        assert_eq!(behind(Point::from((7.0, 9.0)), Point::from((30.0, 40.0)), 1.0), Point::from((37.0, 49.0)), "off: no change");
    }

    #[test]
    fn a_step_and_a_jump_glide_and_the_pointer_is_followed_at_once() {
        let m = Magnifier::default();
        let t0 = Instant::now();
        let later = |ms| t0 + Duration::from_millis(ms);
        assert!(m.view(t0, false).is_none(), "off");
        m.follow(Point::from((0.0, 0.0)));
        m.zoom_in();
        assert!(m.view(t0, false).is_none(), "the first look has not grown yet");
        let (_, part) = m.view(later(100), false).unwrap();
        assert!(part > 1.0 && part < factor_of(1), "on the way: {part}");
        assert_eq!(m.view(later(3000), false).unwrap().1, factor_of(1));
        // to a window: part way, then there
        m.aim(Point::from((800.0, 400.0)));
        let on_the_way = m.view(later(3100), false).unwrap().0;
        assert!(on_the_way.x > 0.0 && on_the_way.x < 800.0, "{}", on_the_way.x);
        // the pointer: at once
        m.follow(Point::from((300.0, 30.0)));
        assert_eq!(m.view(later(3101), false).unwrap().0, Point::from((300.0, 30.0)));
        // off: it shrinks first, then nothing
        m.reset();
        assert!(m.view(later(3200), false).is_some());
        assert!(m.view(later(9000), false).is_none());
    }

    #[test]
    fn with_reduced_animation_everything_is_at_once() {
        let m = Magnifier::default();
        let t0 = Instant::now();
        m.follow(Point::from((0.0, 0.0)));
        m.zoom_in();
        assert_eq!(m.view(t0, true).unwrap().1, factor_of(1));
        m.aim(Point::from((10.0, 10.0)));
        assert_eq!(m.view(t0, true).unwrap().0, Point::from((10.0, 10.0)));
        m.reset();
        assert!(m.view(t0, true).is_none());
    }
}
