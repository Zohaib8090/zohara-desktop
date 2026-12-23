//! The lock program's surface. While locked it is the only thing drawn besides the pointer.

use smithay::backend::renderer::{
    ImportAll, ImportMem,
    element::{
        Kind,
        surface::{WaylandSurfaceRenderElement, render_elements_from_surface_tree},
    },
};

use super::{Drawn, Elements, Screen};
use crate::state::State;

pub fn draw<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let Some(surface) = state.lock_surface_on(screen.output) else { return };
    let parts: Vec<WaylandSurfaceRenderElement<R>> =
        render_elements_from_surface_tree(renderer, &surface, (0, 0), screen.scale, 1.0, Kind::Unspecified);
    out.extend(parts.into_iter().map(Elements::Surface));
}
