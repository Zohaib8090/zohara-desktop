//! The windows with their frames, and the shell's surfaces (bars, menus, dock, notices) in their layers around them.

use smithay::{
    backend::renderer::{
        ImportAll, ImportMem, Renderer,
        element::{AsRenderElements, surface::WaylandSurfaceRenderElement},
    },
    desktop::layer_map_for_output,
    utils::Scale,
    wayland::shell::wlr_layer::Layer,
};

use super::{Drawn, Elements, Screen};
use crate::{frame, state::State};

pub fn draw<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: Renderer + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    layers(renderer, screen, &[Layer::Overlay, Layer::Top], out);
    // from the front: each window, then its frame, so that a window in front covers the frames behind it
    let scale = Scale::from(screen.scale);
    for window in state.space.elements().rev() {
        let Some(at) = state.space.element_location(window) else { continue };
        let at = at - window.geometry().loc - screen.area.loc;
        let parts: Vec<WaylandSurfaceRenderElement<R>> = window.render_elements(renderer, at.to_physical_precise_round(scale), scale, 1.0);
        out.extend(parts.into_iter().map(Elements::Surface));
        frame::elements(renderer, state, window, screen, out);
    }
    layers(renderer, screen, &[Layer::Bottom, Layer::Background], out);
}

/// The shell surfaces of these layers, front to back.
pub fn layers<R>(renderer: &mut R, screen: &Screen, wanted: &[Layer], out: &mut Drawn<R>)
where
    R: Renderer + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let scale = Scale::from(screen.scale);
    let map = layer_map_for_output(screen.output);
    for &layer in wanted {
        for surface in map.layers_on(layer).rev() {
            let Some(at) = map.layer_geometry(surface) else { continue };
            let parts: Vec<WaylandSurfaceRenderElement<R>> =
                surface.render_elements(renderer, at.loc.to_physical_precise_round(scale), scale, 1.0);
            out.extend(parts.into_iter().map(Elements::Surface));
        }
    }
}
