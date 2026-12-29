//! Picture-in-picture: a small window kept above the others, on all desktops, in a corner of its screen. A program asks
//! for one by the title browsers give theirs, a window rule by `pip = true`, and a person by the window menu's "Small,
//! in the corner". Dragged and let go it goes to a corner (a flick picks which); pushed past a side of the screen it
//! stays half out. Maximising, snapping or full screen ends it.

use std::time::{Duration, Instant};

use smithay::{
    desktop::Window,
    utils::{Logical, Point, Rectangle, Size},
};

use crate::{
    state::State,
    windows::{self, Mode},
};

/// Between a small window and the edges of its screen.
const MARGIN: i32 = 16;
/// The narrowest a window is made, where the screen has room.
const NARROWEST: i32 = 240;
/// A drag faster than this when let go, in points a second, is a flick.
const FLICK: f64 = 900.0;
/// The moments of a drag a flick's speed is read from.
const RECENT: Duration = Duration::from_millis(100);
/// A drag that rested this long before it was let go is no flick.
const RESTED: Duration = Duration::from_millis(60);

/// The titles browsers give their picture-in-picture windows (Firefox, Chromium).
const ASKED_BY_TITLE: [&str; 2] = ["Picture-in-Picture", "Picture in picture"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Corner {
    pub right: bool,
    pub bottom: bool,
}

/// What is kept about a window while it is small.
#[derive(Debug, Clone)]
pub struct Pip {
    pub corner: Corner,
    /// Half out of the screen, past the side its corner is on.
    pub tucked: bool,
    /// The screen it is on, by name.
    screen: String,
    /// What it goes back to.
    pub before: Rectangle<i32, Logical>,
    was_above: bool,
    was_below: bool,
    was_sticky: bool,
    /// The window's size and its screen's room when it was last placed: a change places it again.
    seen: (Size<i32, Logical>, Rectangle<i32, Logical>),
}

/// The size a window of `current` size is given: a quarter of the room's width in the same proportions, no taller than
/// half of the room.
pub fn small_size(current: Size<i32, Logical>, room: Size<i32, Logical>) -> Size<i32, Logical> {
    let width = (room.w / 4).max(NARROWEST).min(room.w).max(1);
    let (cw, ch) = if current.w > 0 && current.h > 0 { (i64::from(current.w), i64::from(current.h)) } else { (16, 9) };
    let height = (i64::from(width) * ch / cw).max(1);
    let most = i64::from((room.h / 2).max(1));
    if height <= most {
        return Size::from((width, height as i32));
    }
    Size::from((((most * cw / ch).max(1)).min(i64::from(width)) as i32, most as i32))
}

/// Where a small window of `size` stands in `room`: in the corner, or half past its side.
pub fn place(room: Rectangle<i32, Logical>, size: Size<i32, Logical>, corner: Corner, tucked: bool) -> Point<i32, Logical> {
    let right = room.loc.x + room.size.w;
    let x = match (corner.right, tucked) {
        (false, false) => room.loc.x + MARGIN,
        (false, true) => room.loc.x - size.w / 2,
        (true, false) => right - size.w - MARGIN,
        (true, true) => right - size.w / 2,
    };
    let y = if corner.bottom { room.loc.y + room.size.h - size.h - MARGIN } else { room.loc.y + MARGIN };
    Point::from((x, y.max(room.loc.y)))
}

/// Where a small window let go at `rect` with this speed goes: the corner it was flicked to, else the nearest one; and
/// half out when it was pushed more than a quarter past a side of the screen.
pub fn settle(room: Rectangle<i32, Logical>, rect: Rectangle<i32, Logical>, speed: (f64, f64)) -> (Corner, bool) {
    let past_left = room.loc.x - rect.loc.x > rect.size.w / 4;
    let past_right = (rect.loc.x + rect.size.w) - (room.loc.x + room.size.w) > rect.size.w / 4;
    let chosen = |speed: f64, middle: i32, of: i32| if speed.abs() > FLICK { speed > 0.0 } else { middle > of };
    let mut right = chosen(speed.0, rect.loc.x + rect.size.w / 2, room.loc.x + room.size.w / 2);
    let bottom = chosen(speed.1, rect.loc.y + rect.size.h / 2, room.loc.y + room.size.h / 2);
    // pushed out on one side and not flicked back from it
    let tucked = (past_left && speed.0 <= FLICK) || (past_right && speed.0 >= -FLICK);
    if tucked {
        right = past_right;
    }
    (Corner { right, bottom }, tucked)
}

/// The speed of a drag when it is let go at `now`, in points a second, from where it was at the last moments.
pub fn speed(samples: &[(Instant, Point<f64, Logical>)], now: Instant) -> (f64, f64) {
    let Some(&(last_time, last)) = samples.last() else { return (0.0, 0.0) };
    if now.duration_since(last_time) > RESTED {
        return (0.0, 0.0);
    }
    let Some(&(first_time, first)) = samples.iter().find(|(t, _)| now.duration_since(*t) <= RECENT) else { return (0.0, 0.0) };
    let seconds = last_time.duration_since(first_time).as_secs_f64();
    if seconds < 0.005 {
        return (0.0, 0.0);
    }
    ((last.x - first.x) / seconds, (last.y - first.y) / seconds)
}

/// Whether a window with this title, `size` big on a screen with this room, is a program's own picture-in-picture: a big
/// window of that name is left as it is.
pub fn asks(title: &str, size: Size<i32, Logical>, room: Size<i32, Logical>) -> bool {
    ASKED_BY_TITLE.contains(&title) && size.w <= room.w / 2 && size.h <= room.h / 2
}

impl State {
    /// The window menu's entry: small in the corner, or back to what it was.
    pub fn toggle_pip(&mut self, window: &Window) {
        if windows::pip_of(window).is_some() {
            self.leave_pip(window);
        } else {
            self.enter_pip(window);
        }
    }

    /// Makes a window that is shown small, above the others, on all desktops, in the lower right corner. A dialog is left
    /// as it is.
    pub fn enter_pip(&mut self, window: &Window) {
        if windows::pip_of(window).is_some() || window.toplevel().is_none_or(|t| t.parent().is_some()) {
            return;
        }
        let Some(at) = self.space.element_location(window) else { return };
        let Some(output) = self.output_for(window) else { return };
        let now = Rectangle::new(at, window.geometry().size);
        let before = windows::restore_of(window).filter(|r| windows::mode(window) != Mode::Normal && r.size.w > 0 && r.size.h > 0).unwrap_or(now);
        let room = self.insets(window, Mode::Normal).inside(self.usable(&output));
        let size = small_size(before.size, room.size);
        let corner = Corner { right: true, bottom: true };
        let pip = Pip { corner, tucked: false, screen: output.name(), before, was_above: windows::is_above(window), was_below: windows::is_below(window), was_sticky: windows::is_sticky(window), seen: (size, room) };
        windows::set_pip(window, Some(pip));
        self.put_normal(window, size);
        self.set_above(window, true);
        self.set_on_all_desktops(window, true);
        self.space.relocate_element(window, place(room, size, corner, false));
        eprintln!("pip: on {}x{}", size.w, size.h);
    }

    /// Back to the size, place and layer it had.
    pub fn leave_pip(&mut self, window: &Window) {
        let Some(pip) = windows::pip_of(window) else { return };
        self.drop_pip(window, &pip);
        self.put_normal(window, pip.before.size);
        if self.space.element_location(window).is_some() {
            self.space.relocate_element(window, pip.before.loc);
            self.keep_reachable(window);
        }
        eprintln!("pip: off");
    }

    /// Forgets that a window is small; its layer and desktops are as before. Its size and place are the caller's matter.
    fn drop_pip(&mut self, window: &Window, pip: &Pip) {
        windows::set_pip(window, None);
        self.set_above(window, pip.was_above);
        // being small took it out from behind the others
        if pip.was_below {
            self.set_below(window, true);
        }
        self.set_on_all_desktops(window, pip.was_sticky);
    }

    /// Called once a round: a small window that changed size or whose screen changed goes to its corner again, and one
    /// that was maximised, snapped, stretched or made full screen is an ordinary window again.
    pub fn sync_pips(&mut self) {
        let small: Vec<(Window, Pip)> = self.space.elements().filter_map(|w| Some((w.clone(), windows::pip_of(w)?))).collect();
        if small.is_empty() {
            return;
        }
        let held = self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) || self.seat.get_touch().is_some_and(|t| t.is_grabbed());
        for (window, mut pip) in small {
            if windows::mode(&window) != Mode::Normal || windows::stretch_of(&window).is_some() {
                self.drop_pip(&window, &pip);
                windows::keep_restore(&window, pip.before);
                continue;
            }
            if held {
                continue;
            }
            let named = self.space.outputs().find(|o| o.name() == pip.screen).cloned();
            let Some(output) = named.or_else(|| self.output_for(&window)) else { continue };
            let room = self.insets(&window, Mode::Normal).inside(self.usable(&output));
            let size = window.geometry().size;
            if size.w > 0 && size.h > 0 && pip.seen != (size, room) {
                self.space.relocate_element(&window, place(room, size, pip.corner, pip.tucked));
                pip.seen = (size, room);
                pip.screen = output.name();
                windows::set_pip(&window, Some(pip));
            }
        }
    }

    /// A small window is being dragged: where it was lately, for a flick.
    pub fn pip_dragged(&mut self, at: Point<f64, Logical>) {
        let now = Instant::now();
        self.pip_drag.retain(|(t, _)| now.duration_since(*t) <= RECENT);
        self.pip_drag.push((now, at));
    }

    /// A small window was let go at `at`: to a corner, or half out of the screen.
    pub fn pip_dropped(&mut self, window: &Window, at: Point<f64, Logical>) {
        let speed = speed(&std::mem::take(&mut self.pip_drag), Instant::now());
        let (Some(mut pip), Some(location)) = (windows::pip_of(window), self.space.element_location(window)) else { return };
        let Some(output) = self.output_at(at).or_else(|| self.output_for(window)) else { return };
        let room = self.insets(window, Mode::Normal).inside(self.usable(&output));
        let size = window.geometry().size;
        let (corner, mut tucked) = settle(room, Rectangle::new(location, size), speed);
        // past a side with a screen beyond it, the half would not be out of sight
        if let (true, Some(screen)) = (tucked, self.space.output_geometry(&output)) {
            let beyond = if corner.right { screen.loc.x + screen.size.w + 1 } else { screen.loc.x - 1 };
            tucked = self.output_at((f64::from(beyond), at.y).into()).is_none();
        }
        pip.corner = corner;
        pip.tucked = tucked;
        pip.screen = output.name();
        pip.seen = (size, room);
        windows::set_pip(window, Some(pip));
        self.space.relocate_element(window, place(room, size, corner, tucked));
        eprintln!("pip: corner right={} bottom={} half-out={tucked}", corner.right, corner.bottom);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn a_small_window_is_a_quarter_wide_in_its_own_proportions() {
        assert_eq!(small_size((1600, 900).into(), (1280, 752).into()), (320, 180).into());
        assert_eq!(small_size((600, 1200).into(), (1280, 752).into()), (188, 376).into(), "a tall one is half the room high");
        assert_eq!(small_size((0, 0).into(), (1280, 752).into()), (320, 180).into());
        assert_eq!(small_size((800, 600).into(), (600, 800).into()), (240, 180).into(), "not narrower than a video needs");
    }

    #[test]
    fn the_corners_and_the_half_out_places() {
        let room = rect(0, 0, 1280, 752);
        let size: Size<i32, Logical> = (320, 180).into();
        assert_eq!(place(room, size, Corner { right: true, bottom: true }, false), (944, 556).into());
        assert_eq!(place(room, size, Corner { right: false, bottom: false }, false), (16, 16).into());
        assert_eq!(place(room, size, Corner { right: true, bottom: false }, true), (1120, 16).into());
        assert_eq!(place(room, size, Corner { right: false, bottom: true }, true), (-160, 556).into());
    }

    #[test]
    fn let_go_it_goes_to_the_nearest_corner_or_the_one_it_was_flicked_to() {
        let room = rect(0, 0, 1280, 752);
        let at = rect(100, 500, 320, 180);
        let corner = |right, bottom| Corner { right, bottom };
        assert_eq!(settle(room, at, (0.0, 0.0)), (corner(false, true), false));
        assert_eq!(settle(room, at, (2000.0, 0.0)), (corner(true, true), false));
        assert_eq!(settle(room, at, (0.0, -2000.0)), (corner(false, false), false));
        assert_eq!(settle(room, at, (500.0, 500.0)), (corner(false, true), false), "too slow to be a flick");
    }

    #[test]
    fn pushed_past_a_side_it_stays_half_out() {
        let room = rect(0, 0, 1280, 752);
        assert_eq!(settle(room, rect(1100, 100, 320, 180), (0.0, 0.0)), (Corner { right: true, bottom: false }, true));
        assert_eq!(settle(room, rect(-150, 500, 320, 180), (0.0, 0.0)), (Corner { right: false, bottom: true }, true));
        // only a little past: an ordinary corner
        assert_eq!(settle(room, rect(1000, 100, 320, 180), (0.0, 0.0)).1, false);
        // flicked back from the side it hangs over
        assert_eq!(settle(room, rect(1100, 100, 320, 180), (-2000.0, 0.0)), (Corner { right: false, bottom: false }, false));
    }

    #[test]
    fn the_speed_is_that_of_the_last_moments_and_none_after_a_rest() {
        let now = Instant::now();
        let at = |ms: u64, x: f64| (now - Duration::from_millis(ms), Point::<f64, Logical>::from((x, 0.0)));
        assert_eq!(speed(&[], now), (0.0, 0.0));
        let (x, _) = speed(&[at(500, -900.0), at(50, 0.0), at(10, 80.0)], now);
        assert!((x - 2000.0).abs() < 1.0, "{x}");
        assert_eq!(speed(&[at(90, 0.0), at(80, 80.0)], now), (0.0, 0.0), "it rested before it was let go");
    }

    #[test]
    fn a_program_asks_by_its_title_and_only_with_a_small_window() {
        let room: Size<i32, Logical> = (1280, 752).into();
        assert!(asks("Picture-in-Picture", (480, 270).into(), room));
        assert!(asks("Picture in picture", (480, 270).into(), room));
        assert!(!asks("Picture-in-Picture", (1200, 700).into(), room));
        assert!(!asks("My Picture-in-Picture notes", (480, 270).into(), room));
    }
}
