//! The pointer, and whatever is being dragged with it or with a finger.

use smithay::{
    backend::renderer::{
        ImportAll, ImportMem,
        element::{
            Kind,
            memory::MemoryRenderBufferRenderElement,
            surface::{WaylandSurfaceRenderElement, render_elements_from_surface_tree},
        },
    },
    input::pointer::{CursorImageStatus, CursorImageSurfaceData},
    utils::{Logical, Point},
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland::compositor::with_states,
};

use super::{Drawn, Elements, Screen};
use crate::state::State;

/// Draws the pointer, then what is dragged. Returns how many of the parts pushed are the pointer itself.
pub fn draw<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>) -> usize
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let (geo, scale) = (screen.area, screen.scale);
    let on_screen = |at: Point<f64, Logical>| geo.to_f64().contains(at);
    // a capture gets no picture a hidden window's program hangs on the pointer: it may show what is in the window
    let secret = |surface: &WlSurface| screen.capture && state.of_hidden_program(surface);
    if !state.idle.pointer_hidden && on_screen(state.pointer_location) {
        let at = (state.pointer_location - geo.loc.to_f64()).to_physical(scale);
        match &state.cursor_status {
            CursorImageStatus::Hidden => {}
            CursorImageStatus::Named(icon) => {
                let picture = state.cursors.borrow_mut().get(*icon, scale.ceil() as i32);
                // the tip is counted in the picture's own pixels, which the screen may show larger or smaller
                let at = at - picture.tip.to_f64().upscale(scale / f64::from(picture.scale));
                if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(renderer, at, &picture.buffer, None, None, None, Kind::Cursor) {
                    out.push(e.into());
                }
            }
            CursorImageStatus::Surface(surface) if !secret(surface) => {
                let tip = with_states(surface, |s| s.data_map.get::<CursorImageSurfaceData>().map(|a| a.lock().unwrap().hotspot)).unwrap_or_default();
                let at = (at - tip.to_f64().to_physical(scale)).to_i32_round();
                let parts: Vec<WaylandSurfaceRenderElement<R>> = render_elements_from_surface_tree(renderer, surface, at, scale, 1.0, Kind::Cursor);
                // the pointer is drawn above the drag picture
                out.extend(parts.into_iter().map(Elements::Surface));
            }
            CursorImageStatus::Surface(_) => {}
        }
    }
    let pointer = out.len();
    if let Some(icon) = state.drag_icon.as_ref().filter(|i| !secret(&i.surface)) {
        if on_screen(icon.at) {
            let at = (icon.at + icon.offset.to_f64() - geo.loc.to_f64()).to_physical(scale).to_i32_round();
            let parts: Vec<WaylandSurfaceRenderElement<R>> = render_elements_from_surface_tree(renderer, &icon.surface, at, scale, 1.0, Kind::Unspecified);
            out.extend(parts.into_iter().map(Elements::Surface));
        }
    }
    pointer
}
