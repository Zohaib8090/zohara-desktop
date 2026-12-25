//! A full-screen window. It covers the bars: only the overlay layer is drawn over it, and nothing under it.

use smithay::{
    backend::renderer::{
        ImportAll, ImportMem,
        element::{AsRenderElements, surface::WaylandSurfaceRenderElement},
    },
    desktop::Window,
    utils::Scale,
    wayland::shell::wlr_layer::Layer,
};

use super::{Drawn, Elements, Screen};
use crate::state::State;

pub fn draw<R>(renderer: &mut R, state: &State, screen: &Screen, window: &Window, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let scale = Scale::from(screen.scale);
    super::desktop::layers(renderer, state, screen, &[Layer::Overlay], out);
    // the small windows stay over it
    for small in state.space.elements().rev().filter(|w| *w != window && crate::windows::is_pip(w)) {
        let Some(at) = state.space.element_location(small) else { continue };
        let look = crate::animation::Look { alpha: crate::windows::opacity_of(small), ..crate::animation::Look::RESTING };
        super::desktop::push_away(renderer, state, small, screen, at, look, out);
    }
    if let Some(at) = state.space.element_location(window) {
        let at = at - window.geometry().loc - screen.area.loc;
        let parts: Vec<WaylandSurfaceRenderElement<R>> = window.render_elements(renderer, at.to_physical_precise_round(scale), scale, 1.0);
        let first = out.len();
        out.extend(parts.into_iter().map(Elements::Surface));
        if screen.capture && crate::windows::hidden_from_capture(window) {
            super::blank(out, first, screen.scale);
        }
    }
}
