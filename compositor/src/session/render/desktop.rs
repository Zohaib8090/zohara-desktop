//! The windows with their frames, and the shell's surfaces (bars, menus, dock, notices) in their layers around them.

use smithay::{
    backend::renderer::{
        ImportAll, ImportMem,
        element::{AsRenderElements, Element, Id, Kind, solid::SolidColorRenderElement, surface::WaylandSurfaceRenderElement},
        Color32F,
    },
    desktop::{Window, layer_map_for_output},
    utils::{Point, Rectangle, Scale},
    wayland::shell::wlr_layer::Layer,
};

use super::{Drawn, Elements, Screen, rounded};
use crate::{animation, frame, state::State};

pub fn draw<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    layers(renderer, state, screen, &[Layer::Overlay, Layer::Top], out);
    // from the front: each window, then its frame, so that a window in front covers the frames behind it
    let scale = Scale::from(screen.scale);
    // looked for once, not for every window: it is itself a walk over all of them
    let under_pointer = state.frame_at(state.pointer_location);
    // windows on their way out are drawn over the others until they are gone
    let length = animation::duration();
    for gone in &state.leaving {
        let Some(look) = gone.look(length) else { continue };
        let at = gone.at - gone.window.geometry().loc - screen.area.loc + Point::from((0, look.down));
        let parts: Vec<WaylandSurfaceRenderElement<R>> =
            gone.window.render_elements(renderer, at.to_physical_precise_round(scale), scale, look.alpha);
        out.extend(parts.into_iter().map(Elements::Surface));
    }
    for (from_front, window) in state.space.elements().rev().enumerate() {
        let Some(at) = state.space.element_location(window) else { continue };
        let look = state.window_look(window);
        let at = at - window.geometry().loc - screen.area.loc + Point::from((0, look.down));
        let parts: Vec<WaylandSurfaceRenderElement<R>> = window.render_elements(renderer, at.to_physical_precise_round(scale), scale, look.alpha);
        push_window(renderer, state, window, screen, parts, out);
        frame::elements(renderer, state, window, screen, under_pointer.as_ref(), look, out);
        // behind the window being dragged, over all the others
        if from_front == 0 {
            if let Some(rect) = state.snap_hint.rect {
                let geometry = Rectangle::new(rect.loc - screen.area.loc, rect.size).to_physical_precise_round(scale);
                // the colour is multiplied by how solid it is
                let colour = Color32F::new(0.22 * 0.35, 0.52 * 0.35, 0.89 * 0.35, 0.35);
                out.push(Elements::Solid(SolidColorRenderElement::new(state.snap_hint.id.clone(), geometry, state.snap_hint.commit, colour, Kind::Unspecified)));
            }
        }
    }
    layers(renderer, state, screen, &[Layer::Bottom, Layer::Background], out);
}

/// A window's own picture; its bottom corners are rounded when the compositor frames it with round corners.
fn push_window<R>(renderer: &mut R, state: &State, window: &Window, screen: &Screen, parts: Vec<WaylandSurfaceRenderElement<R>>, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let round = state.frame_of(window).and_then(|layout| {
        let inner = state.corner_radius(&layout) - layout.border;
        let surface = window.toplevel()?.wl_surface();
        let pixels = (f64::from(inner) * screen.scale).round() as i32;
        (pixels > 0).then(|| Id::from_wayland_resource(surface)).map(|id| (id, pixels))
    });
    let shader = round.as_ref().and_then(|_| rounded::program(renderer.gles()));
    for part in parts {
        match (&round, &shader) {
            (Some((id, radius)), Some(program)) if part.id() == id => {
                out.push(Elements::Rounded(rounded::Rounded { inner: part, program: program.clone(), radius: *radius }));
            }
            _ => out.push(Elements::Surface(part)),
        }
    }
}

/// The shell surfaces of these layers, front to back.
pub fn layers<R>(renderer: &mut R, state: &State, screen: &Screen, wanted: &[Layer], out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let scale = Scale::from(screen.scale);
    let map = layer_map_for_output(screen.output);
    for &layer in wanted {
        for surface in map.layers_on(layer).rev() {
            let Some(at) = map.layer_geometry(surface) else { continue };
            // menus, panels and pop-ups come in like windows do; bars and the desktop just are there
            let look = match surface.user_data().get::<animation::Mark>() {
                Some(mark) if layer == Layer::Overlay && state.animations_on() => mark.get().look(animation::duration()),
                _ => animation::Look::RESTING,
            };
            let at = at.loc + Point::from((0, look.down));
            let parts: Vec<WaylandSurfaceRenderElement<R>> = surface.render_elements(renderer, at.to_physical_precise_round(scale), scale, look.alpha);
            out.extend(parts.into_iter().map(Elements::Surface));
        }
    }
}
