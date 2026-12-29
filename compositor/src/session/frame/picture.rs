//! What a window frame looks like: plain rectangles for the bar and the border, and small pictures drawn here for the
//! buttons and the title.

use std::{cell::RefCell, collections::HashMap};

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            Color32F, ImportAll, ImportMem,
            element::{Id, Kind, memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement}, solid::SolidColorRenderElement},
            utils::CommitCounter,
        },
    },
    desktop::Window,
    utils::{Logical, Physical, Point, Rectangle, Transform},
    wayland::{compositor::with_states, shell::xdg::XdgToplevelSurfaceData},
};

use super::{Button, Layout, Metrics, Part};
use crate::{
    render::{Drawn, Elements, Screen},
    state::State,
    windows,
};

/// Tried in this order.
const FONTS: [&str; 6] = [
    "/usr/share/fonts/inter/InterVariable.ttf",
    "/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/gnu-free/FreeSans.otf",
];
/// A title longer than this is cut before it is measured.
const MOST_LETTERS: usize = 200;

pub(super) type Rgb = [u8; 3];

struct Colours {
    bar: Rgb,
    border: Rgb,
    text: Rgb,
    text_alpha: f32,
}

/// A colour in the shade a dimmed window has: black at `percent` per cent over it, the same as the body's dim.
pub(super) fn dimmed_rgb(c: Rgb, percent: u8) -> Rgb {
    c.map(|v| shade(v, percent))
}

fn shade(v: u8, percent: u8) -> u8 {
    (u16::from(v) * u16::from(100 - percent.min(100)) / 100) as u8
}

/// The same shade for pixels that are premultiplied, blue first: the colour channels are shaded, the alpha stays.
pub(super) fn darken_pixels(pixels: &mut [u8], percent: u8) {
    for px in pixels.chunks_exact_mut(4) {
        for c in &mut px[..3] {
            *c = shade(*c, percent);
        }
    }
}

fn colours(light: bool, active: bool) -> Colours {
    let (bar, border, text) = match (light, active) {
        (false, true) => ([38, 40, 58], [70, 74, 104], [255, 255, 255]),
        (false, false) => ([29, 31, 41], [50, 52, 66], [255, 255, 255]),
        (true, true) => ([232, 234, 240], [180, 185, 200], [24, 24, 28]),
        (true, false) => ([244, 245, 248], [208, 211, 220], [24, 24, 28]),
    };
    Colours { bar, border, text, text_alpha: if active { 1.0 } else { 0.55 } }
}

impl Colours {
    /// The bar, border and text as they are behind a modal dialog: one even shade, so the corners match the bar.
    fn dimmed(self, percent: u8) -> Colours {
        let shade = |c| dimmed_rgb(c, percent);
        Colours { bar: shade(self.bar), border: shade(self.border), text: shade(self.text), ..self }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ButtonKey {
    /// The button's name in the table.
    button: &'static str,
    under_pointer: bool,
    light: bool,
    /// Behind a modal dialog, or not in use: how dark, in percent; 0 for not dimmed.
    dim: u8,
    pixels: i32,
    scale: i32,
}

/// Pictures shared by all frames.
pub struct Pictures {
    pub(super) font: Option<FontVec>,
    buttons: RefCell<HashMap<ButtonKey, MemoryRenderBuffer>>,
}

impl Pictures {
    pub fn new() -> Self {
        let font = FONTS.iter().find_map(|path| std::fs::read(path).ok().and_then(|bytes| FontVec::try_from_vec(bytes).ok()));
        if font.is_none() {
            eprintln!("zohara-session: no font found, window titles are not shown");
        }
        Self { font, buttons: RefCell::default() }
    }

    fn button(&self, button: &Button, key: ButtonKey) -> MemoryRenderBuffer {
        let mut cache = self.buttons.borrow_mut();
        // sizes come and go as the preset changes
        if cache.len() > 64 {
            cache.clear();
        }
        cache
            .entry(key)
            .or_insert_with(|| {
                let side = key.pixels * key.scale;
                let mut pixels = draw_button(button, key.under_pointer, key.light, side);
                if key.dim > 0 {
                    darken_pixels(&mut pixels, key.dim);
                }
                MemoryRenderBuffer::from_slice(&pixels, Fourcc::Argb8888, (side, side), key.scale, Transform::Normal, None)
            })
            .clone()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TitleKey {
    title: String,
    width: i32,
    height: i32,
    text: i32,
    offset: i32,
    scale: i32,
    colour: [u8; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CornerKey {
    /// Of the outer edge, in points.
    radius: i32,
    border: i32,
    scale: i32,
    bar: Rgb,
    edge: Rgb,
}

/// One corner of a frame (0 top left, 1 top right, 2 bottom left, 3 bottom right): the border follows the arc; inside
/// it the top corners have the title bar's colour and the bottom ones let the program's picture show.
fn corner_pixels(key: &CornerKey, which: usize) -> Vec<u8> {
    let size = (key.radius * key.scale) as usize;
    let outer = size as f32;
    let inner = ((key.radius - key.border) * key.scale).max(0) as f32;
    let top = which < 2;
    let mut pixels = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            // from the centre of the arc, outwards
            let dx = if which % 2 == 0 { outer - (x as f32 + 0.5) } else { x as f32 + 0.5 };
            let dy = if top { outer - (y as f32 + 0.5) } else { y as f32 + 0.5 };
            let d = dx.hypot(dy);
            let covered = (outer - d + 0.5).clamp(0.0, 1.0);
            let within = (inner - d + 0.5).clamp(0.0, 1.0);
            let bar = if top { within } else { 0.0 };
            let edge = covered - within;
            let at = (y * size + x) * 4;
            // blue, green, red, then how solid: already multiplied
            for (k, c) in [2, 1, 0].into_iter().enumerate() {
                pixels[at + k] = (f32::from(key.edge[c]) * edge + f32::from(key.bar[c]) * bar).round() as u8;
            }
            pixels[at + 3] = ((edge + bar) * 255.0).round() as u8;
        }
    }
    pixels
}

fn corner_picture(key: &CornerKey, which: usize) -> MemoryRenderBuffer {
    let size = key.radius * key.scale;
    MemoryRenderBuffer::from_slice(&corner_pixels(key, which), Fourcc::Argb8888, (size, size), key.scale, Transform::Normal, None)
}

/// What is kept for one window's frame, so that only what changes is drawn again.
struct Kept {
    /// Bar, left, right, bottom, top, and the part of the bar between the round corners.
    ids: [Id; 6],
    /// The four round corners, for the radius, border, colours and pixel size they were drawn with.
    corners: Option<(CornerKey, [MemoryRenderBuffer; 4])>,
    commit: CommitCounter,
    colours: (Rgb, Rgb),
    /// Where the title bar was drawn last: a closing program may give up its frame before it closes.
    bar_at: Option<Rectangle<i32, Logical>>,
    /// How solid the frame was drawn last, as bits, to notice a change.
    alpha: u32,
    title: Option<(TitleKey, MemoryRenderBuffer)>,
}

impl Default for Kept {
    fn default() -> Self {
        Self { ids: std::array::from_fn(|_| Id::new()), commit: CommitCounter::default(), alpha: 0, bar_at: None,
            colours: Default::default(), title: None, corners: None }
    }
}

impl State {
    /// Where this window's title bar was last drawn, if it has had one.
    pub fn last_title_bar(&self, window: &Window) -> Option<Rectangle<i32, Logical>> {
        window.user_data().get::<RefCell<Kept>>()?.borrow().bar_at
    }

    /// The colour of the title bar of a window that is not in front.
    pub fn title_colour(&self) -> [u8; 3] {
        colours(self.frames.metrics.light, false).bar
    }
}

/// The frame of one window on one screen, front to back. `under_pointer` is the frame part the pointer is on, if any.
pub fn elements<R>(renderer: &mut R, state: &State, window: &Window, screen: &Screen, under_pointer: Option<&(Window, Part)>, look: crate::animation::Look, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let Some(layout) = state.frame_of(window) else { return };
    elements_of(renderer, state, window, screen, layout, under_pointer, look, out);
}

/// The frame laid out as `layout`, front to back. Its pictures are the ones kept for the window.
pub fn elements_of<R>(renderer: &mut R, state: &State, window: &Window, screen: &Screen, layout: Layout, under_pointer: Option<&(Window, Part)>, look: crate::animation::Look, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let metrics = state.frames.metrics;
    let active = window
        .toplevel()
        .is_some_and(|t| state.seat.get_keyboard().is_some_and(|k| k.current_focus().as_ref() == Some(t.wl_surface())));
    // a flashed title bar (the program rang the bell) shows the other colours for a moment
    let colour = colours(metrics.light, active != state.bell_flashing(window));
    // a dimmed window is dimmed as a whole, title bar and border too
    let dim = if state.dims(window) { crate::dim::window_percent() } else { 0 };
    let colour = if dim > 0 { colour.dimmed(dim) } else { colour };
    let scale = screen.scale;
    // both corners are rounded to pixels on their own, so neighbouring rectangles leave no gap at 125 per cent
    let pixel = |x: i32, y: i32| -> Point<i32, Physical> {
        (Point::<f64, Logical>::from((f64::from(x + look.across - screen.area.loc.x), f64::from(y + look.down - screen.area.loc.y))).to_physical(scale)).to_i32_round()
    };
    let integer = scale.ceil() as i32;

    window.user_data().insert_if_missing(RefCell::<Kept>::default);
    let Some(kept) = window.user_data().get::<RefCell<Kept>>() else { return };
    let mut kept = kept.borrow_mut();
    kept.bar_at = Some(layout.title);
    if kept.colours != (colour.bar, colour.border) || kept.alpha != look.alpha.to_bits() {
        kept.colours = (colour.bar, colour.border);
        kept.alpha = look.alpha.to_bits();
        kept.commit.increment();
    }

    for &(button, area) in &layout.buttons {
        let lit = under_pointer.is_some_and(|(w, part)| w == window && *part == Part::Button(button));
        let key = ButtonKey { button: button.name, under_pointer: lit, light: metrics.light, dim, pixels: area.size.w.max(1), scale: integer };
        let picture = state.frames.pictures.button(button, key);
        let at = pixel(area.loc.x, area.loc.y).to_f64();
        if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(renderer, at, &picture, Some(look.alpha), None, None, Kind::Unspecified) {
            out.push(Elements::Picture(e));
        }
    }

    if let (Some(font), Some(title)) = (state.frames.pictures.font.as_ref(), title_of(window)) {
        if let Some(key) = title_key(&metrics, &layout, title, integer, &colour) {
            if kept.title.as_ref().is_none_or(|(old, _)| *old != key) {
                let size = (key.width * key.scale, key.height * key.scale);
                let pixels = draw_title(font, &key);
                let buffer = MemoryRenderBuffer::from_slice(&pixels, Fourcc::Argb8888, size, key.scale, Transform::Normal, None);
                kept.title = Some((key, buffer));
            }
            if let Some((_, buffer)) = &kept.title {
                let x = layout.title.loc.x + room_for_title(&layout).0;
                let at = pixel(x, layout.title.loc.y).to_f64();
                if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(renderer, at, buffer, Some(look.alpha), None, None, Kind::Unspecified) {
                    out.push(Elements::Picture(e));
                }
            }
        }
    }

    // the colour is multiplied by how solid it is, as the renderer expects
    let a = look.alpha;
    let rgb = |c: Rgb| Color32F::new(f32::from(c[0]) / 255.0 * a, f32::from(c[1]) / 255.0 * a, f32::from(c[2]) / 255.0 * a, a);
    let b = layout.border;
    let (t, c) = (layout.title, layout.client);
    let outer = Rectangle::<i32, Logical>::new((t.loc.x - b, t.loc.y - b).into(), (t.size.w + 2 * b, t.size.h + c.size.h + 2 * b).into());
    let r = state.corner_radius(window, &layout);
    // inside the border
    let inner = (r - b).max(0);
    let rects: [(Rectangle<i32, Logical>, Rgb); 6] = [
        (Rectangle::new((t.loc.x, t.loc.y + inner).into(), (t.size.w, t.size.h - inner).into()), colour.bar),
        (Rectangle::new((outer.loc.x, outer.loc.y + r).into(), (b, outer.size.h - 2 * r).into()), colour.border),
        (Rectangle::new((t.loc.x + t.size.w, outer.loc.y + r).into(), (b, outer.size.h - 2 * r).into()), colour.border),
        (Rectangle::new((outer.loc.x + r, c.loc.y + c.size.h).into(), (outer.size.w - 2 * r, b).into()), colour.border),
        (Rectangle::new((outer.loc.x + r, outer.loc.y).into(), (outer.size.w - 2 * r, b).into()), colour.border),
        (Rectangle::new((outer.loc.x + r, t.loc.y).into(), (outer.size.w - 2 * r, inner).into()), colour.bar),
    ];
    if r > 0 {
        let key = CornerKey { radius: r, border: b, scale: integer, bar: colour.bar, edge: colour.border };
        if kept.corners.as_ref().is_none_or(|(old, _)| *old != key) {
            kept.corners = Some((key, std::array::from_fn(|i| corner_picture(&key, i))));
        }
        if let Some((_, pictures)) = &kept.corners {
            let (right, bottom) = (outer.loc.x + outer.size.w - r, outer.loc.y + outer.size.h - r);
            // top left, top right, bottom left, bottom right
            let places = [(outer.loc.x, outer.loc.y), (right, outer.loc.y), (outer.loc.x, bottom), (right, bottom)];
            for (buffer, (x, y)) in pictures.iter().zip(places) {
                let at = pixel(x, y).to_f64();
                if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(renderer, at, buffer, Some(look.alpha), None, None, Kind::Unspecified) {
                    out.push(Elements::Picture(e));
                }
            }
        }
    }
    for (i, (rect, fill)) in rects.into_iter().enumerate() {
        if rect.size.w <= 0 || rect.size.h <= 0 {
            continue;
        }
        let from = pixel(rect.loc.x, rect.loc.y);
        let to = pixel(rect.loc.x + rect.size.w, rect.loc.y + rect.size.h);
        let geometry = Rectangle::new(from, (to.x - from.x, to.y - from.y).into());
        out.push(Elements::Solid(SolidColorRenderElement::new(kept.ids[i].clone(), geometry, kept.commit, rgb(fill), Kind::Unspecified)));
    }
}

/// The title drawn on the bar.
fn title_of(window: &Window) -> Option<String> {
    shown_title(plain_title_of(window), windows::is_not_responding(window))
}

/// A window that is not responding says so before its title: a long title is cut at the end.
fn shown_title(title: Option<String>, stuck: bool) -> Option<String> {
    if !stuck {
        return title;
    }
    Some(match title {
        Some(t) => format!("(not responding) {t}"),
        None => "(not responding)".to_string(),
    })
}

fn plain_title_of(window: &Window) -> Option<String> {
    let surface = window.toplevel()?.wl_surface().clone();
    let title = with_states(&surface, |s| s.data_map.get::<XdgToplevelSurfaceData>().and_then(|d| d.lock().ok()?.title.clone()))?;
    (!title.is_empty()).then_some(title)
}

/// Where the title may be written: its left edge within the bar, and its width, clear of the buttons.
fn room_for_title(layout: &Layout) -> (i32, i32) {
    let margin = 8;
    let (left, right) = layout.taken;
    (left + margin, layout.title.size.w - left - right - 2 * margin)
}

fn title_key(metrics: &Metrics, layout: &Layout, title: String, scale: i32, colour: &Colours) -> Option<TitleKey> {
    let (left, width) = room_for_title(layout);
    // (a window wider than any screen gets no more than this)
    let width = width.min(4096);
    if width < metrics.text {
        return None;
    }
    // the middle of the whole bar, seen from the left edge of the room
    let offset = layout.title.size.w / 2 - left;
    let [r, g, b] = colour.text;
    Some(TitleKey {
        title: title.chars().take(MOST_LETTERS).collect(),
        width,
        height: metrics.title,
        text: metrics.text.min(metrics.title),
        offset,
        scale,
        colour: [r, g, b, (colour.text_alpha * 255.0) as u8],
    })
}

/// Puts a colour over a pixel; the pixels are premultiplied, blue first.
pub(super) fn blend(pixels: &mut [u8], width: i32, x: i32, y: i32, colour: Rgb, alpha: f32) {
    if x < 0 || y < 0 || x >= width || alpha <= 0.0 {
        return;
    }
    let at = (y as usize * width as usize + x as usize) * 4;
    let Some(pixel) = pixels.get_mut(at..at + 4) else { return };
    let a = alpha.min(1.0);
    for (i, c) in [colour[2], colour[1], colour[0], 255].into_iter().enumerate() {
        pixel[i] = (f32::from(pixel[i]) * (1.0 - a) + f32::from(c) * a).round() as u8;
    }
}

fn draw_title(font: &FontVec, key: &TitleKey) -> Vec<u8> {
    let (width, height) = (key.width * key.scale, key.height * key.scale);
    let mut pixels = vec![0u8; width.max(0) as usize * height.max(0) as usize * 4];
    let size = PxScale::from((key.text * key.scale) as f32 * 1.2);
    let scaled = font.as_scaled(size);
    let measure = |text: &[char]| {
        let mut total = 0.0;
        let mut last = None;
        for c in text {
            let id = font.glyph_id(*c);
            total += last.map_or(0.0, |l| scaled.kern(l, id)) + scaled.h_advance(id);
            last = Some(id);
        }
        total
    };
    let mut letters: Vec<char> = key.title.chars().filter(|c| !c.is_control()).collect();
    if measure(&letters) > width as f32 {
        while !letters.is_empty() && measure(&letters) + measure(&['…']) > width as f32 {
            letters.pop();
        }
        letters.push('…');
    }
    // centred on the bar when it fits there, else as near to that as the room allows
    let long = measure(&letters);
    let mut x = ((key.offset * key.scale) as f32 - long / 2.0).min(width as f32 - long).max(0.0);
    let baseline = (height as f32 + scaled.ascent() + scaled.descent()) / 2.0;
    let colour = [key.colour[0], key.colour[1], key.colour[2]];
    let alpha = f32::from(key.colour[3]) / 255.0;
    let mut last = None;
    for c in letters {
        let id = font.glyph_id(c);
        x += last.map_or(0.0, |l| scaled.kern(l, id));
        let glyph = id.with_scale_and_position(size, point(x, baseline));
        x += scaled.h_advance(id);
        last = Some(id);
        if let Some(outline) = font.outline_glyph(glyph) {
            let bounds = outline.px_bounds();
            outline.draw(|gx, gy, coverage| {
                blend(&mut pixels, width, bounds.min.x as i32 + gx as i32, bounds.min.y as i32 + gy as i32, colour, coverage * alpha);
            });
        }
    }
    pixels
}

/// How far `p` is from the line between `a` and `b`.
fn from_line(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy).max(f32::EPSILON)).clamp(0.0, 1.0);
    ((p.0 - a.0 - t * dx).powi(2) + (p.1 - a.1 - t * dy).powi(2)).sqrt()
}

/// A round button `side` pixels across with its sign.
fn draw_button(button: &Button, under_pointer: bool, light: bool, side: i32) -> Vec<u8> {
    let side = side.clamp(1, 512);
    let mut pixels = vec![0u8; (side * side) as usize * 4];
    let ink: Rgb = if light { [24, 24, 28] } else { [255, 255, 255] };
    let (disc, disc_alpha) = match (under_pointer, button.warns) {
        (true, true) => ([224, 72, 72], 1.0),
        (true, false) => ([127, 127, 127], 0.55),
        (false, _) => ([127, 127, 127], 0.25),
    };
    let sign = if under_pointer && button.warns { [255, 255, 255] } else { ink };
    let s = side as f32;
    let middle = s / 2.0;
    // the sign fills the middle two fifths
    let (low, wide) = (s * 0.32, s * 0.36);
    let place = |(x, y): (f32, f32)| (low + x * wide, low + y * wide);
    let half = (s / 24.0).max(0.6);
    for y in 0..side {
        for x in 0..side {
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            let out = ((p.0 - middle).powi(2) + (p.1 - middle).powi(2)).sqrt() - middle;
            blend(&mut pixels, side, x, y, disc, disc_alpha * (0.5 - out).clamp(0.0, 1.0));
            let away = button.sign.iter().map(|&(a, b)| from_line(p, place(a), place(b))).fold(f32::MAX, f32::min);
            blend(&mut pixels, side, x, y, sign, (half + 0.5 - away).clamp(0.0, 1.0));
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn not_responding_is_said_before_the_title() {
        assert_eq!(shown_title(Some("Notes".into()), false).as_deref(), Some("Notes"));
        assert_eq!(shown_title(Some("Notes".into()), true).as_deref(), Some("(not responding) Notes"));
        assert_eq!(shown_title(None, true).as_deref(), Some("(not responding)"));
        assert_eq!(shown_title(None, false), None);
    }

    #[test]
    fn buttons_and_titles_draw_at_any_size() {
        for side in [1, 8, 20, 96, 4000] {
            for button in super::super::buttons::BUTTONS {
                let pixels = draw_button(button, true, false, side);
                let side = side.clamp(1, 512) as usize;
                assert_eq!(pixels.len(), side * side * 4);
                // premultiplied: no colour is stronger than the pixel is solid
                assert!(pixels.chunks_exact(4).all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]));
            }
        }
        let pictures = Pictures::new();
        let Some(font) = pictures.font.as_ref() else { return };
        for (width, text) in [(1, "x".to_owned()), (300, "A title".to_owned()), (40, "very long ".repeat(50))] {
            let key = TitleKey { title: text, width, height: 32, text: 13, offset: 150, scale: 2, colour: [255; 4] };
            assert_eq!(draw_title(font, &key).len(), (width * 2 * 64) as usize * 4);
        }
    }
}

#[cfg(test)]
mod corner_tests {
    use super::*;

    #[test]
    fn a_corner_is_empty_outside_and_shows_the_program_inside_at_the_bottom() {
        let key = CornerKey { radius: 10, border: 2, scale: 1, bar: [10, 20, 30], edge: [200, 100, 50] };
        let at = |pixels: &[u8], x: usize, y: usize| pixels[(y * 10 + x) * 4..][..4].to_vec();
        let top_left = corner_pixels(&key, 0);
        assert_eq!(at(&top_left, 0, 0), [0, 0, 0, 0]);
        assert_eq!(at(&top_left, 9, 9), [30, 20, 10, 255], "the title bar's colour inside");
        assert_eq!(at(&top_left, 1, 9), [50, 100, 200, 255], "the border along the side");
        let bottom_right = corner_pixels(&key, 3);
        assert_eq!(at(&bottom_right, 9, 9), [0, 0, 0, 0]);
        assert_eq!(at(&bottom_right, 0, 0), [0, 0, 0, 0], "the program shows");
        assert_eq!(at(&bottom_right, 8, 0), [50, 100, 200, 255]);
    }

    #[test]
    fn a_dimmed_frame_is_black_at_forty_per_cent_in_one_shade() {
        assert_eq!(dimmed_rgb([255, 255, 255], 40), [153, 153, 153]);
        assert_eq!(dimmed_rgb([0, 0, 0], 40), [0, 0, 0]);
        let dim = colours(false, true).dimmed(40);
        assert_eq!(dim.bar, dimmed_rgb(colours(false, true).bar, 40));
        assert_eq!(dim.text_alpha, 1.0, "the alpha of the text is not dimmed");
        // the same as the body's dim: a pixel is 60 per cent of itself
        let mut pixels = vec![200u8, 100, 50, 255, 10, 10, 10, 0];
        darken_pixels(&mut pixels, 40);
        assert_eq!(pixels, vec![120, 60, 30, 255, 6, 6, 6, 0]);
    }
}
