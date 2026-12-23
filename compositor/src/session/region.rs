//! Choosing a part of the screen for a picture: drag a rectangle with the pointer or a finger; Escape gives up.

use smithay::{
    backend::{input::TouchSlot, renderer::{element::Id, utils::CommitCounter}},
    input::pointer::{CursorIcon, CursorImageStatus},
    utils::{Logical, Point, Rectangle},
};

use crate::state::State;

/// Smaller than this was a click, not a choice.
const LEAST: i32 = 4;

pub struct Pick {
    /// Where the drag began, and which finger makes it (`None`: the pointer).
    start: Option<(Point<f64, Logical>, Option<TouchSlot>)>,
    end: Point<f64, Logical>,
    /// The four parts of the shade and the four sides of the outline.
    pub ids: [Id; 8],
    pub commit: CommitCounter,
}

impl Pick {
    fn new() -> Self {
        Self { start: None, end: Point::default(), ids: std::array::from_fn(|_| Id::new()), commit: Default::default() }
    }

    pub fn rect(&self) -> Option<Rectangle<i32, Logical>> {
        self.start.map(|(start, _)| between(start, self.end))
    }
}

/// The rectangle with these two corners, in whole points.
fn between(a: Point<f64, Logical>, b: Point<f64, Logical>) -> Rectangle<i32, Logical> {
    // to the nearest point: a place reported a hair past a point must not take in the next one
    let (left, top) = (a.x.min(b.x).round() as i32, a.y.min(b.y).round() as i32);
    let (right, bottom) = (a.x.max(b.x).round() as i32, a.y.max(b.y).round() as i32);
    Rectangle::new((left, top).into(), (right - left, bottom - top).into())
}

/// What of `area` lies around `hole`: above, below, left and right of it. Without a hole the first is all of it.
pub fn around(area: Rectangle<i32, Logical>, hole: Option<Rectangle<i32, Logical>>) -> [Rectangle<i32, Logical>; 4] {
    let part = |x0: i32, y0: i32, x1: i32, y1: i32| Rectangle::new((x0, y0).into(), ((x1 - x0).max(0), (y1 - y0).max(0)).into());
    let (x0, y0, x1, y1) = (area.loc.x, area.loc.y, area.loc.x + area.size.w, area.loc.y + area.size.h);
    let Some(hole) = hole.and_then(|h| h.intersection(area)) else {
        return [area, part(x0, y0, x0, y0), part(x0, y0, x0, y0), part(x0, y0, x0, y0)];
    };
    let (left, top, right, bottom) = (hole.loc.x, hole.loc.y, hole.loc.x + hole.size.w, hole.loc.y + hole.size.h);
    [part(x0, y0, x1, top), part(x0, bottom, x1, y1), part(x0, top, left, bottom), part(right, top, x1, bottom)]
}

impl State {
    pub fn start_pick(&mut self) {
        if self.lock.locked || self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) {
            return;
        }
        self.pick = Some(Pick::new());
        self.cursor_status = CursorImageStatus::Named(CursorIcon::Crosshair);
    }

    /// Takes the shade away; no picture.
    pub fn end_pick(&mut self) {
        if self.pick.take().is_some() {
            self.cursor_status = CursorImageStatus::default_named();
        }
    }

    pub fn pick_begin(&mut self, at: Point<f64, Logical>, finger: Option<TouchSlot>) {
        if let Some(pick) = self.pick.as_mut().filter(|p| p.start.is_none()) {
            pick.start = Some((at, finger));
            pick.end = at;
            pick.commit.increment();
        }
    }

    pub fn pick_move(&mut self, at: Point<f64, Logical>, finger: Option<TouchSlot>) {
        if let Some(pick) = self.pick.as_mut().filter(|p| p.start.is_some_and(|(_, by)| by == finger)) {
            pick.end = at;
            pick.commit.increment();
        }
    }

    /// The pointer button or the finger came up: the picture of what was chosen.
    pub fn pick_done(&mut self, finger: Option<TouchSlot>) {
        let Some(rect) = self.pick.as_ref().filter(|p| p.start.is_some_and(|(_, by)| by == finger)).and_then(Pick::rect) else { return };
        // gone before the picture is taken, so that it is not in it
        self.end_pick();
        if rect.size.w >= LEAST && rect.size.h >= LEAST {
            let (command, names_socket) = self.screenshot_command(Some(rect));
            self.spawn_with_capture(command, names_socket);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn a_drag_in_any_direction_gives_the_same_rectangle() {
        let (a, b) = (Point::from((10.0, 20.0)), Point::from((110.0, 70.0)));
        assert_eq!(between(a, b), rect(10, 20, 100, 50));
        assert_eq!(between(b, a), rect(10, 20, 100, 50));
        assert_eq!(between(Point::from((9.9999, 20.0001)), Point::from((110.0001, 69.9999))), rect(10, 20, 100, 50));
    }

    #[test]
    fn the_shade_covers_everything_but_the_hole() {
        let area = rect(0, 0, 100, 80);
        let parts = around(area, Some(rect(10, 20, 30, 40)));
        let covered: i32 = parts.iter().map(|p| p.size.w * p.size.h).sum();
        assert_eq!(covered, 100 * 80 - 30 * 40);
        assert!(parts.iter().all(|p| p.intersection(rect(10, 20, 30, 40)).is_none_or(|i| i.size.w == 0 || i.size.h == 0)));
        assert_eq!(around(area, None)[0], area);
        // a choice on another screen leaves this one shaded all over
        assert_eq!(around(area, Some(rect(500, 0, 10, 10)))[0], area);
    }
}
