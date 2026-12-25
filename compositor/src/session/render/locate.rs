//! The ring round the pointer that finds it (`locate.rs`): small dots on a circle, drawn above the windows and below the
//! pointer. Nothing is drawn on a locked screen or in a capture, and only on the screen the pointer is on.

use std::time::Instant;

use smithay::{
    backend::renderer::{
        Color32F, ImportAll, ImportMem,
        element::{Id, Kind, solid::SolidColorRenderElement},
        utils::CommitCounter,
    },
    utils::{Physical, Rectangle, Size},
};

use super::{Drawn, Elements, Screen, rounded::Shade};
use crate::{locate, state::State};

/// The colour of the ring, and the size of one dot in logical pixels.
const COLOUR: [f32; 3] = [0.25, 0.60, 1.0];
const DOT: f64 = 6.0;

pub fn draw<R>(state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    if state.lock.locked || screen.capture || !screen.area.to_f64().contains(state.pointer_location) {
        return;
    }
    let Some(ring) = state.locate.ring(Instant::now(), state.animations_on()) else { return };
    let scale = screen.scale;
    let centre = state.pointer_location - screen.area.loc.to_f64();
    let size = (DOT * scale).round().max(1.0) as i32;
    for (x, y) in locate::dots((centre.x, centre.y), ring.radius, locate::DOTS) {
        let at = ((x * scale).round() as i32 - size / 2, (y * scale).round() as i32 - size / 2);
        let geometry: Rectangle<i32, Physical> = Rectangle::new(at.into(), Size::from((size, size)));
        let colour = Color32F::new(COLOUR[0], COLOUR[1], COLOUR[2], ring.alpha);
        out.push(Elements::Solid(SolidColorRenderElement::new(Id::new(), geometry, CommitCounter::default(), colour, Kind::Unspecified)));
    }
}
