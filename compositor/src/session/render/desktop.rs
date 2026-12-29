//! The windows with their frames, and the shell's surfaces (bars, menus, dock, notices) in their layers around them.

use std::cell::RefCell;

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            ImportAll, ImportMem,
            element::{
                AsRenderElements, Element, Id, Kind, memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement}, utils::RescaleRenderElement,
                solid::SolidColorRenderElement, surface::WaylandSurfaceRenderElement,
            },
            Color32F,
        },
    },
    desktop::{Window, layer_map_for_output},
    utils::{Logical, Physical, Point, Rectangle, Scale, Transform},
    wayland::shell::wlr_layer::Layer,
};

use super::{Drawn, Elements, Screen, closing::Closing, rounded, shadow};
use crate::{animation, frame, state::State, windows};

/// The plain bar left of a title bar whose window has closed, moved by `by`.
fn solid_bar((id, rect, [r, g, b]): &(Id, Rectangle<i32, Logical>, [u8; 3]), by: Point<i32, Logical>, scale: Scale<f64>, alpha: f32) -> SolidColorRenderElement {
    let geometry = Rectangle::new(rect.loc + by, rect.size).to_physical_precise_round(scale);
    let part = |c: &u8| f32::from(*c) / 255.0 * alpha;
    SolidColorRenderElement::new(id.clone(), geometry, smithay::backend::renderer::utils::CommitCounter::default(), Color32F::new(part(r), part(g), part(b), alpha), Kind::Unspecified)
}

pub fn draw<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    layers(renderer, state, screen, &[Layer::Overlay, Layer::Top], out);
    // the overview covers the windows and the wallpaper, and sits under the bars and notices before it
    crate::frame::draw_overview(renderer, state, screen, out);
    // from the front: each window, then its frame, so that a window in front covers the frames behind it
    let scale = Scale::from(screen.scale);
    // looked for once, not for every window: it is itself a walk over all of them
    let under_pointer = state.frame_at(state.pointer_location);
    // the desktop beside this one, coming in under the fingers
    for (window, at, across) in state.dragged_in(screen.area) {
        let look = animation::Look { alpha: windows::opacity_of(&window), across, ..animation::Look::RESTING };
        push_away(renderer, state, &window, screen, at, look, out);
    }
    // windows on their way out are drawn over the others until they are gone
    let length = animation::duration();
    for gone in &state.leaving {
        let Some(look) = gone.look(length) else { continue };
        // a window that slid off its screen is not seen on the next one
        if gone.sideways.is_some_and(|side| side.screen != screen.area) {
            continue;
        }
        // a desktop sliding away keeps its frames as they are at rest
        if gone.sideways.is_some() {
            let look = animation::Look { alpha: look.alpha * windows::opacity_of(&gone.window), ..look };
            push_away(renderer, state, &gone.window, screen, gone.at, look, out);
            continue;
        }
        let first = out.len();
        let at = gone.at - gone.window.geometry().loc - screen.area.loc + Point::from((look.across, look.down));
        let parts: Vec<WaylandSurfaceRenderElement<R>> =
            gone.window.render_elements(renderer, at.to_physical_precise_round(scale), scale, look.alpha);
        out.extend(parts.into_iter().map(Elements::Surface));
        if screen.capture && windows::hidden_from_capture(&gone.window) {
            super::blank(out, first, screen.scale);
        }
    }
    for closed in &state.closed {
        let Some((place, alpha)) = closed.now(length) else { continue };
        // closed or on another desktop by now; one going to the taskbar is minimised, and still drawn
        if closed.to.as_ref().is_some_and(|s| state.space.element_location(&s.window).is_none() && !state.minimized.contains(&s.window)) {
            continue;
        }
        let at = Rectangle::new(place.loc - screen.area.loc, place.size).to_physical_precise_round(scale);
        // the bar settles with the picture under it
        let down = Point::from((0, place.loc.y - closed.place.loc.y)) - screen.area.loc;
        let first = out.len();
        out.push(Elements::Closing(Closing { id: closed.id.clone(), texture: closed.texture.clone(), src: closed.src, at, transform: closed.transform, alpha: alpha }));
        if screen.capture && closed.hidden {
            super::blank(out, first, screen.scale);
        }
        if let Some(bar) = &closed.bar {
            out.push(Elements::Solid(solid_bar(bar, down, scale, alpha)));
        }
    }
    // the window the switcher peeks at is drawn in front of the others, for its picture only: the stacking is the same
    let mut order: Vec<&smithay::desktop::Window> = state.space.elements().rev().collect();
    if let Some(peeked) = state.switcher.as_ref().and_then(|s| s.peeked()) {
        if let Some(i) = order.iter().position(|w| *w == peeked) {
            let front = order.remove(i);
            order.insert(0, front);
        }
    }
    for (from_front, window) in order.into_iter().enumerate() {
        let Some(at) = state.space.element_location(window) else { continue };
        let Some(mut look) = state.window_look(window, screen.area) else { continue };
        // while a thumbnail is peeked at, the other windows are seen through
        look.alpha *= state.peek_factor_of(window.toplevel().map(|t| t.wl_surface()));
        let size = window.geometry().size;
        let seen = state.stretching(window).filter(|_| size.w > 0 && size.h > 0);
        if let Some(seen) = seen {
            look.across += seen.loc.x - at.x;
            look.down += seen.loc.y - at.y;
        }
        look.alpha *= windows::opacity_of(window);
        let at = at - window.geometry().loc - screen.area.loc + Point::from((look.across, look.down));
        // a parent behind its modal dialog (`dim_parent`) or a window not in use (`dim_inactive`) is dimmed; its frame is
        // dimmed in frame/picture.rs
        if size.w > 0 && size.h > 0 && state.dims(window) {
            let body = Rectangle::new(at + window.geometry().loc, size).to_physical_precise_round(scale);
            // the bottom corners of a window we frame are round (`push_window`), and the dim follows them
            let inner = state.frame_of(window).map_or(0, |layout| state.corner_radius(window, &layout) - layout.border);
            dim(renderer, out, window, body, inner.max(0), screen.scale, look.alpha);
        }
        // a dialog that was rung for by its parent: the ring is drawn over it (before its parts)
        if let (Some(strength), true) = (state.pulse_of(window), size.w > 0 && size.h > 0) {
            let body = Rectangle::new(at + window.geometry().loc, size).to_physical_precise_round(scale);
            ring(out, window, body, strength * look.alpha, scale.x.ceil() as i32);
        }
        let parts: Vec<WaylandSurfaceRenderElement<R>> = window.render_elements(renderer, at.to_physical_precise_round(scale), scale, look.alpha);
        let first = out.len();
        push_window(renderer, state, window, screen, state.frame_of(window).as_ref(), parts, out);
        frame::elements(renderer, state, window, screen, under_pointer.as_ref(), look, out);
        let stretch = |out: &mut Drawn<R>, first: usize| {
            let Some(seen) = seen else { return };
            let by = Scale::from((f64::from(seen.size.w) / f64::from(size.w), f64::from(seen.size.h) / f64::from(size.h)));
            let origin = (seen.loc - screen.area.loc).to_f64().to_physical(scale).to_i32_round();
            let parts: Vec<_> = out.drain(first..).collect();
            out.extend(parts.into_iter().map(|part| stretched(part, origin, by)));
        };
        stretch(out, first);
        if screen.capture && windows::hidden_from_capture(window) {
            super::blank(out, first, screen.scale);
        }
        // behind the window and its frame; after the blanking, which would make it a block larger than the window
        let first = out.len();
        shadow::draw(renderer, state, window, screen, state.frame_of(window).as_ref(), look, out);
        stretch(out, first);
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

/// A window that is not in the space (of the desktop coming in, or of one sliding away), with its frame as at rest.
pub(super) fn push_away<R>(renderer: &mut R, state: &State, window: &Window, screen: &Screen, at: Point<i32, Logical>, look: animation::Look, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let scale = Scale::from(screen.scale);
    let first = out.len();
    let drawn = at - window.geometry().loc - screen.area.loc + Point::from((look.across, look.down));
    let parts: Vec<WaylandSurfaceRenderElement<R>> = window.render_elements(renderer, drawn.to_physical_precise_round(scale), scale, look.alpha);
    let layout = state.frame_at_place(window, at);
    push_window(renderer, state, window, screen, layout.as_ref(), parts, out);
    if let Some(layout) = layout.clone() {
        frame::elements_of(renderer, state, window, screen, layout, None, look, out);
    }
    if screen.capture && windows::hidden_from_capture(window) {
        super::blank(out, first, screen.scale);
    }
    shadow::draw(renderer, state, window, screen, layout.as_ref(), look, out);
}

/// The two round corners of a dim, kept for the radius, pixel size and strength they were drawn with.
type Corners = Option<((i32, i32, u8), [MemoryRenderBuffer; 2])>;

/// What dims one window behind its modal dialog: two rectangles and, under a frame of ours, two round corners.
struct Dim {
    ids: [Id; 2],
    corners: RefCell<Corners>,
}

/// The two rectangles of a dim over `body` with bottom corners of `radius` pixels: all above the corners, and the strip
/// between them.
fn dim_pieces(body: Rectangle<i32, Physical>, radius: i32) -> [Rectangle<i32, Physical>; 2] {
    [
        Rectangle::new(body.loc, (body.size.w, body.size.h - radius).into()),
        Rectangle::new((body.loc.x + radius, body.loc.y + body.size.h - radius).into(), (body.size.w - 2 * radius, radius).into()),
    ]
}

/// A bottom corner of the dim, `side` pixels square: black inside the arc, nothing outside it. Premultiplied, blue first.
fn dim_corner(side: usize, right: bool, percent: u8) -> Vec<u8> {
    let outer = side as f32;
    let mut pixels = vec![0u8; side * side * 4];
    for y in 0..side {
        for x in 0..side {
            let dx = if right { x as f32 + 0.5 } else { outer - (x as f32 + 0.5) };
            let covered = (outer - dx.hypot(y as f32 + 0.5) + 0.5).clamp(0.0, 1.0);
            pixels[(y * side + x) * 4 + 3] = (covered * f32::from(percent) * 2.55).round() as u8;
        }
    }
    pixels
}

/// Darkens `body`, leaving out what is outside its bottom corners (`inner` points round, 0 when square).
fn dim<R>(renderer: &mut R, out: &mut super::Drawn<R>, window: &Window, body: Rectangle<i32, Physical>, inner: i32, scale: f64, alpha: f32)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let radius = ((f64::from(inner) * scale).round() as i32).min(body.size.h).min(body.size.w / 2).max(0);
    let kept = window.user_data().get_or_insert(|| Dim { ids: std::array::from_fn(|_| Id::new()), corners: RefCell::default() });
    let percent = crate::dim::window_percent();
    let colour = Color32F::new(0.0, 0.0, 0.0, f32::from(percent) / 100.0 * alpha);
    // a change of strength (a fade) is a change to draw again
    let strength = smithay::backend::renderer::utils::CommitCounter::from((alpha * 1000.0) as usize * 101 + usize::from(percent));
    for (id, piece) in kept.ids.iter().zip(dim_pieces(body, radius)) {
        if piece.size.w > 0 && piece.size.h > 0 {
            out.push(Elements::Solid(SolidColorRenderElement::new(id.clone(), piece, strength, colour, Kind::Unspecified)));
        }
    }
    if radius == 0 {
        return;
    }
    let key = (inner, scale.ceil() as i32, percent);
    let mut corners = kept.corners.borrow_mut();
    if corners.as_ref().is_none_or(|(old, _)| *old != key) {
        let side = key.0 * key.1;
        let picture = |right| MemoryRenderBuffer::from_slice(&dim_corner(side as usize, right, percent), Fourcc::Argb8888, (side, side), key.1, Transform::Normal, None);
        *corners = Some((key, [picture(false), picture(true)]));
    }
    let Some((_, pictures)) = corners.as_ref() else { return };
    let y = body.loc.y + body.size.h - radius;
    for (picture, x) in pictures.iter().zip([body.loc.x, body.loc.x + body.size.w - radius]) {
        let at = Point::<i32, Physical>::from((x, y)).to_f64();
        if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(renderer, at, picture, Some(alpha), None, None, Kind::Unspecified) {
            out.push(Elements::Picture(e));
        }
    }
}

/// The four bars of the ring round a dialog that was rung for (`pulse_dialog`), kept per window.
struct Ring([Id; 4]);

/// Draws a ring of accent colour just outside `body`, `alpha` solid, in four bars of a few pixels.
fn ring<R>(out: &mut super::Drawn<R>, window: &Window, body: Rectangle<i32, Physical>, alpha: f32, integer: i32)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let width = 3 * integer.max(1);
    let outer = Rectangle::new((body.loc.x - width, body.loc.y - width).into(), (body.size.w + 2 * width, body.size.h + 2 * width).into());
    let bars = [
        Rectangle::new(outer.loc, (outer.size.w, width).into()),
        Rectangle::new((outer.loc.x, outer.loc.y + outer.size.h - width).into(), (outer.size.w, width).into()),
        Rectangle::new(outer.loc, (width, outer.size.h).into()),
        Rectangle::new((outer.loc.x + outer.size.w - width, outer.loc.y).into(), (width, outer.size.h).into()),
    ];
    let ids = window.user_data().get_or_insert(|| Ring(std::array::from_fn(|_| Id::new())));
    // the colour is multiplied by how solid it is; a change of strength is a change to draw again
    let colour = Color32F::new(0.22 * alpha, 0.52 * alpha, 0.89 * alpha, alpha);
    let commit = smithay::backend::renderer::utils::CommitCounter::from((alpha * 1000.0) as usize);
    for (id, bar) in ids.0.iter().zip(bars) {
        out.push(Elements::Solid(SolidColorRenderElement::new(id.clone(), bar, commit, colour, Kind::Unspecified)));
    }
}

/// Part of a window stretched `by` this much from its top left corner, `origin`.
fn stretched<R>(part: Elements<R>, origin: Point<i32, Physical>, by: Scale<f64>) -> Elements<R>
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    match part {
        Elements::Picture(e) => Elements::Wallpaper(RescaleRenderElement::from_element(e, origin, by)),
        Elements::Solid(e) => Elements::StretchedSolid(RescaleRenderElement::from_element(e, origin, by)),
        Elements::Surface(e) => Elements::StretchedSurface(RescaleRenderElement::from_element(e, origin, by)),
        Elements::Rounded(e) => Elements::StretchedRounded(RescaleRenderElement::from_element(e, origin, by)),
        Elements::Shadow(e) => Elements::StretchedShadow(RescaleRenderElement::from_element(e, origin, by)),
        other => other,
    }
}

/// A window's own picture; its bottom corners are rounded when the compositor frames it with round corners.
fn push_window<R>(renderer: &mut R, state: &State, window: &Window, screen: &Screen, layout: Option<&frame::Layout>, parts: Vec<WaylandSurfaceRenderElement<R>>, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let round = layout.and_then(|layout| {
        let inner = state.corner_radius(window, layout) - layout.border;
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
    // first: the map of layers is locked while it is held
    let dialog = state.guarded_dialog();
    let map = layer_map_for_output(screen.output);
    for &layer in wanted {
        for surface in &state.front_to_back(&map, layer) {
            let Some(at) = map.layer_geometry(surface) else { continue };
            if state.barred_by_dialog(dialog.as_ref(), surface) {
                continue;
            }
            // the card of the last picture must not be in this one
            if screen.capture && state.kept_from_pictures(surface) {
                continue;
            }
            // menus, panels and pop-ups come in like windows do; bars and the desktop just are there
            let look = match surface.user_data().get::<animation::Mark>() {
                Some(mark) if layer == Layer::Overlay && state.animations_on() => mark.get().look(animation::duration()),
                _ => animation::Look::RESTING,
            };
            let at = at.loc + Point::from((look.across, look.down));
            let parts: Vec<WaylandSurfaceRenderElement<R>> = surface.render_elements(renderer, at.to_physical_precise_round(scale), scale, look.alpha);
            out.extend(parts.into_iter().map(Elements::Surface));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dim_covers_all_but_the_corner_squares() {
        let body = Rectangle::<i32, Physical>::new((10, 20).into(), (100, 50).into());
        let [above, between] = dim_pieces(body, 8);
        assert_eq!(above, Rectangle::new((10, 20).into(), (100, 42).into()));
        assert_eq!(between, Rectangle::new((18, 62).into(), (84, 8).into()));
        assert_eq!(dim_pieces(body, 0)[0], body);
    }

    #[test]
    fn a_dim_corner_is_round_and_as_dark_as_the_rest() {
        let (left, right) = (dim_corner(8, false, 40), dim_corner(8, true, 40));
        let alpha = |p: &[u8], x: usize, y: usize| p[(y * 8 + x) * 4 + 3];
        assert_eq!(alpha(&left, 7, 0), 102, "inside the arc");
        assert_eq!(alpha(&left, 0, 7), 0, "outside it, the desktop behind stays");
        assert_eq!(alpha(&right, 0, 0), 102);
        assert_eq!(alpha(&right, 7, 7), 0);
    }
}
