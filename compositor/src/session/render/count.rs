//! The seconds counted before a recording (`record.rs`): a large number in a circle in the middle of what will be
//! recorded, and under it how to give up. Never in a picture or a recording.

use smithay::{
    backend::renderer::{
        ImportAll, ImportMem,
        element::{Kind, memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement}},
    },
    utils::{Logical, Point, Rectangle},
};

use super::{Drawn, Elements, Screen, rounded};
use crate::{frame::size_label, share::Target, state::State};

/// The circle's width and the number's height, in points.
const ACROSS: i32 = 112;
const TEXT: f32 = 60.0;

fn push<R>(renderer: &mut R, out: &mut Drawn<R>, picture: &MemoryRenderBuffer, at: Point<i32, Logical>, screen: &Screen)
where
    R: rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let place = Point::<f64, Logical>::from((f64::from(at.x - screen.area.loc.x), f64::from(at.y - screen.area.loc.y))).to_physical(screen.scale);
    if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(renderer, place, picture, Some(1.0), None, None, Kind::Unspecified) {
        out.push(Elements::Picture(e));
    }
}

/// The middle of what will be recorded, when it is on this screen.
fn middle(state: &State, target: &Target, screen: &Screen) -> Option<Point<i32, Logical>> {
    let centre = |r: Rectangle<i32, Logical>| r.loc + Point::from((r.size.w / 2, r.size.h / 2));
    let on = |name: &str| *name == screen.output.name();
    match target {
        Target::Screen(name) => on(name).then(|| centre(screen.area)),
        Target::Area(name, part) => on(name).then(|| screen.area.loc + centre(*part)),
        Target::Window(ident) => {
            let window = state.foreign.surface_of(ident).and_then(|s| state.window_of(&s))?;
            let at = centre(state.space.element_geometry(&window)?);
            screen.area.contains(at).then_some(at)
        }
    }
}

pub fn draw<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let Some(font) = size_label::font(state) else { return };
    for take in &state.record.takes {
        let Some(left) = take.counting() else { continue };
        let Some(at) = middle(state, &take.target, screen) else { continue };
        let kept = take.count_picture.borrow().as_ref().filter(|k| k.0 == left).map(|k| k.1.clone());
        let picture = kept.unwrap_or_else(|| {
            let (picture, _) = size_label::round(font, &left.to_string(), ACROSS, TEXT, size_label::LABEL, size_label::WORDS);
            *take.count_picture.borrow_mut() = Some((left, picture.clone()));
            picture
        });
        push(renderer, out, &picture, at - Point::from((ACROSS / 2, ACROSS / 2)), screen);
        let (hint, size) = size_label::picture(font, "Esc cancels", size_label::LABEL, size_label::WORDS);
        push(renderer, out, &hint, at + Point::from((-size.w / 2, ACROSS / 2 + 8)), screen);
    }
}
