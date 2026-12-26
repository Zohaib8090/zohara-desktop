//! A soft ring under each finger on the screen (`[touchscreen] show_touches`), above the windows. Nothing on a locked
//! screen or in a capture, as with the ring that finds the pointer.

use smithay::{
    backend::renderer::{
        Color32F, ImportAll, ImportMem,
        element::{Id, Kind, solid::SolidColorRenderElement},
        utils::CommitCounter,
    },
    utils::{Logical, Physical, Point, Rectangle, Size},
};

use super::{Drawn, Elements, Screen, rounded::Shade};
use crate::{locate, state::State};

const COLOUR: [f32; 4] = [0.25, 0.45, 0.60, 0.60];
/// The ring's radius and the size of one dot, in points.
const RADIUS: f64 = 30.0;
const DOT: f64 = 6.0;
const DOTS: usize = 32;
/// Fingers that get a ring.
const FINGERS: usize = 10;

/// The ids of the dots. They stay the same from picture to picture, so that a finger at rest is not drawn again and again.
pub struct TouchMarks(Vec<Id>);

impl Default for TouchMarks {
    fn default() -> Self {
        Self((0..FINGERS * DOTS).map(|_| Id::new()).collect())
    }
}

/// The centres of the dots for these fingers, as seen from a screen's corner `origin`. None when the rings are off, the
/// screen is locked or the picture is for a program.
fn rings(fingers: &[Point<f64, Logical>], origin: Point<f64, Logical>, on: bool, locked: bool, capture: bool) -> Vec<(f64, f64)> {
    if !on || locked || capture {
        return Vec::new();
    }
    fingers
        .iter()
        .take(FINGERS)
        .flat_map(|at| locate::dots((at.x - origin.x, at.y - origin.y), RADIUS, DOTS))
        .collect()
}

pub fn draw<R>(state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let fingers: Vec<_> = state.fingers.iter().map(|f| f.1).collect();
    let dots = rings(&fingers, screen.area.loc.to_f64(), state.config.touchscreen.show_touches, state.lock.locked, screen.capture);
    let size = (DOT * screen.scale).round().max(1.0) as i32;
    for ((x, y), id) in dots.into_iter().zip(&state.touch_marks.0) {
        let at = ((x * screen.scale).round() as i32 - size / 2, (y * screen.scale).round() as i32 - size / 2);
        let geometry: Rectangle<i32, Physical> = Rectangle::new(at.into(), Size::from((size, size)));
        // premultiplied, as the renderer takes it
        let [r, g, b, a] = COLOUR;
        out.push(Elements::Solid(SolidColorRenderElement::new(id.clone(), geometry, CommitCounter::default(), Color32F::new(r, g, b, a), Kind::Unspecified)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_finger_has_its_ring_and_none_when_off_locked_or_captured() {
        let fingers = [Point::from((100.0, 200.0)), Point::from((900.0, 200.0))];
        let origin = Point::from((800.0, 0.0));
        let dots = rings(&fingers, origin, true, false, false);
        assert_eq!(dots.len(), 2 * DOTS);
        assert_eq!(dots[0], (-700.0, 200.0 - RADIUS), "from the screen's own corner, starting at the top");
        assert_eq!(dots[DOTS], (100.0, 200.0 - RADIUS));
        for (on, locked, capture) in [(false, false, false), (true, true, false), (true, false, true)] {
            assert!(rings(&fingers, origin, on, locked, capture).is_empty());
        }
        let many = [Point::from((1.0, 1.0)); FINGERS + 3];
        assert_eq!(rings(&many, origin, true, false, false).len(), FINGERS * DOTS);
    }
}
