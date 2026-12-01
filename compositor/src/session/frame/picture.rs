//! What a window frame looks like: plain rectangles for the bar and the border, and small pictures drawn here for the
//! buttons and the title.

use std::{cell::RefCell, collections::HashMap};

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            Color32F, ImportAll, ImportMem, Renderer,
            element::{Id, Kind, memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement}, solid::SolidColorRenderElement},
            utils::CommitCounter,
        },
    },
    desktop::Window,
    utils::{Logical, Physical, Point, Rectangle, Transform},
    wayland::{compositor::with_states, shell::xdg::XdgToplevelSurfaceData},
};

use super::{Button, Layout, Metrics};
use crate::{
    render::{Drawn, Elements, Screen},
    state::State,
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

type Rgb = [u8; 3];

struct Colours {
    bar: Rgb,
    border: Rgb,
    text: Rgb,
    text_alpha: f32,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ButtonKey {
    button: Button,
    under_pointer: bool,
    light: bool,
    pixels: i32,
    scale: i32,
}

/// Pictures shared by all frames.
pub struct Pictures {
    font: Option<FontVec>,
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

    fn button(&self, key: ButtonKey) -> MemoryRenderBuffer {
        let mut cache = self.buttons.borrow_mut();
        // sizes come and go as the preset changes
        if cache.len() > 64 {
            cache.clear();
        }
        cache
            .entry(key)
            .or_insert_with(|| {
                let side = key.pixels * key.scale;
                let pixels = draw_button(key.button, key.under_pointer, key.light, side);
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

/// What is kept for one window's frame, so that only what changes is drawn again.
struct Kept {
    /// Bar, left, right, bottom, top.
    ids: [Id; 5],
    commit: CommitCounter,
    colours: (Rgb, Rgb),
    title: Option<(TitleKey, MemoryRenderBuffer)>,
}

impl Default for Kept {
    fn default() -> Self {
        Self { ids: std::array::from_fn(|_| Id::new()), commit: CommitCounter::default(), colours: Default::default(), title: None }
    }
}

/// The frame of one window on one screen, front to back.
pub fn elements<R>(renderer: &mut R, state: &State, window: &Window, screen: &Screen, out: &mut Drawn<R>)
where
    R: Renderer + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let Some(layout) = state.frame_of(window) else { return };
    let metrics = state.frames.metrics;
    let active = window
        .toplevel()
        .is_some_and(|t| state.seat.get_keyboard().is_some_and(|k| k.current_focus().as_ref() == Some(t.wl_surface())));
    let colour = colours(metrics.light, active);
    let scale = screen.scale;
    // both corners are rounded to pixels on their own, so neighbouring rectangles leave no gap at 125 per cent
    let pixel = |x: i32, y: i32| -> Point<i32, Physical> {
        (Point::<f64, Logical>::from((f64::from(x - screen.area.loc.x), f64::from(y - screen.area.loc.y))).to_physical(scale)).to_i32_round()
    };
    let integer = scale.ceil() as i32;

    window.user_data().insert_if_missing(RefCell::<Kept>::default);
    let Some(kept) = window.user_data().get::<RefCell<Kept>>() else { return };
    let mut kept = kept.borrow_mut();
    if kept.colours != (colour.bar, colour.border) {
        kept.colours = (colour.bar, colour.border);
        kept.commit.increment();
    }

    for (button, area) in layout.buttons {
        let under_pointer = state.frame_at(state.pointer_location).is_some_and(|(w, part)| &w == window && part == super::Part::Button(button));
        let picture = state.frames.pictures.button(ButtonKey { button, under_pointer, light: metrics.light, pixels: area.size.w.max(1), scale: integer });
        let at = pixel(area.loc.x, area.loc.y).to_f64();
        if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(renderer, at, &picture, None, None, None, Kind::Unspecified) {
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
                let x = layout.title.loc.x + room_for_title(&metrics, &layout).0;
                let at = pixel(x, layout.title.loc.y).to_f64();
                if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(renderer, at, buffer, None, None, None, Kind::Unspecified) {
                    out.push(Elements::Picture(e));
                }
            }
        }
    }

    let rgb = |c: Rgb| Color32F::new(f32::from(c[0]) / 255.0, f32::from(c[1]) / 255.0, f32::from(c[2]) / 255.0, 1.0);
    let b = layout.border;
    let (t, c) = (layout.title, layout.client);
    let rects: [(Rectangle<i32, Logical>, Rgb); 5] = [
        (t, colour.bar),
        (Rectangle::new((t.loc.x - b, t.loc.y - b).into(), (b, t.size.h + c.size.h + 2 * b).into()), colour.border),
        (Rectangle::new((t.loc.x + t.size.w, t.loc.y - b).into(), (b, t.size.h + c.size.h + 2 * b).into()), colour.border),
        (Rectangle::new((c.loc.x, c.loc.y + c.size.h).into(), (c.size.w, b).into()), colour.border),
        (Rectangle::new((t.loc.x, t.loc.y - b).into(), (t.size.w, b).into()), colour.border),
    ];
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

fn title_of(window: &Window) -> Option<String> {
    let surface = window.toplevel()?.wl_surface().clone();
    let title = with_states(&surface, |s| s.data_map.get::<XdgToplevelSurfaceData>().and_then(|d| d.lock().ok()?.title.clone()))?;
    (!title.is_empty()).then_some(title)
}

/// Where the title may be written: its left edge within the bar, and its width, clear of the buttons.
fn room_for_title(metrics: &Metrics, layout: &Layout) -> (i32, i32) {
    let buttons = 3 * (metrics.button + metrics.spacing) + metrics.spacing;
    let margin = 8;
    let width = layout.title.size.w - buttons - 2 * margin;
    let left = if metrics.buttons_left { buttons + margin } else { margin };
    (left, width)
}

fn title_key(metrics: &Metrics, layout: &Layout, title: String, scale: i32, colour: &Colours) -> Option<TitleKey> {
    let (left, width) = room_for_title(metrics, layout);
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
fn blend(pixels: &mut [u8], width: i32, x: i32, y: i32, colour: Rgb, alpha: f32) {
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
fn draw_button(button: Button, under_pointer: bool, light: bool, side: i32) -> Vec<u8> {
    let side = side.clamp(1, 512);
    let mut pixels = vec![0u8; (side * side) as usize * 4];
    let ink: Rgb = if light { [24, 24, 28] } else { [255, 255, 255] };
    let (disc, disc_alpha) = match (under_pointer, button) {
        (true, Button::Close) => ([224, 72, 72], 1.0),
        (true, _) => ([127, 127, 127], 0.55),
        (false, _) => ([127, 127, 127], 0.25),
    };
    let sign = if under_pointer && button == Button::Close { [255, 255, 255] } else { ink };
    let s = side as f32;
    let middle = s / 2.0;
    // the sign fills the middle two fifths
    let (low, high) = (s * 0.32, s * 0.68);
    let half = (s / 24.0).max(0.6);
    for y in 0..side {
        for x in 0..side {
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            let out = ((p.0 - middle).powi(2) + (p.1 - middle).powi(2)).sqrt() - middle;
            blend(&mut pixels, side, x, y, disc, disc_alpha * (0.5 - out).clamp(0.0, 1.0));
            let away = match button {
                Button::Close => from_line(p, (low, low), (high, high)).min(from_line(p, (low, high), (high, low))),
                Button::Minimise => from_line(p, (low, middle), (high, middle)),
                Button::Maximise => from_line(p, (low, low), (high, low))
                    .min(from_line(p, (high, low), (high, high)))
                    .min(from_line(p, (high, high), (low, high)))
                    .min(from_line(p, (low, high), (low, low))),
            };
            blend(&mut pixels, side, x, y, sign, (half + 0.5 - away).clamp(0.0, 1.0));
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_and_titles_draw_at_any_size() {
        for side in [1, 8, 20, 96, 4000] {
            for button in [Button::Close, Button::Maximise, Button::Minimise] {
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
