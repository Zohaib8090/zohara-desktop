//! What shows while a part of the screen is being chosen: the rest is darkened and the choice outlined.

use smithay::{
    backend::renderer::{
        Color32F, ImportAll, ImportMem,
        element::{Kind, solid::SolidColorRenderElement},
    },
    utils::{Logical, Rectangle, Scale},
};

use super::{Drawn, Elements, Screen, rounded::Shade};
use crate::{region, state::State};

pub fn draw<R>(state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let Some(pick) = state.pick.as_ref() else { return };
    let scale = Scale::from(screen.scale);
    let chosen = pick.rect().filter(|r| r.size.w > 0 && r.size.h > 0);
    let mut solid = |index: usize, rect: Rectangle<i32, Logical>, colour: Color32F| {
        let geometry = Rectangle::new(rect.loc - screen.area.loc, rect.size).to_physical_precise_round(scale);
        out.push(Elements::Solid(SolidColorRenderElement::new(pick.ids[index].clone(), geometry, pick.commit, colour, Kind::Unspecified)));
    };
    // the outline is just outside the choice, so it hides none of it
    if let Some(chosen) = chosen {
        let outer = Rectangle::new((chosen.loc.x - 1, chosen.loc.y - 1).into(), (chosen.size.w + 2, chosen.size.h + 2).into());
        for (i, side) in region::around(outer, Some(chosen)).into_iter().enumerate() {
            if let Some(side) = side.intersection(screen.area) {
                solid(4 + i, side, Color32F::new(1.0, 1.0, 1.0, 1.0));
            }
        }
    }
    for (i, part) in region::around(screen.area, chosen).into_iter().enumerate() {
        if part.size.w > 0 && part.size.h > 0 {
            solid(i, part, Color32F::new(0.0, 0.0, 0.0, 0.4));
        }
    }
}
