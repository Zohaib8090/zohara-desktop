//! The size of a window in points, written at its middle while it is resized (`[windows] show_size`) or moved
//! (`show_size_moving`, off unless set). The label is not in captures, and nothing is drawn while the screen is locked.

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            ImportAll, ImportMem,
            element::{Kind, memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement}},
        },
    },
    desktop::Window,
    utils::{Logical, Point, Size, Transform},
};

use super::picture::blend;
use crate::{
    render::{Drawn, Elements, Screen, rounded},
    state::State,
};

/// Pixels per point of the picture: crisp at one and two times.
const PICTURE_SCALE: i32 = 2;
/// Height of the letters, in points.
const TEXT: f32 = 13.0;
/// Space round the words, in points.
const PAD: i32 = 7;
/// The longest words put on a box: the line that says how to choose a part of the screen to share. A size is far shorter.
const MOST_LETTERS: usize = 64;

/// The label of the window being resized: its words, and the picture of them.
pub struct SizeLabel {
    pub window: Window,
    text: String,
    picture: MemoryRenderBuffer,
    /// The picture's size in points.
    size: Size<i32, Logical>,
}

/// The words for a size in points, as they are written: "1024 x 640".
pub fn text(size: Size<i32, Logical>) -> String {
    format!("{} x {}", size.w, size.h)
}

/// Shows the size of `window` while it is resized to `size`. Only the words that change are drawn again. Nothing is
/// shown when the setting is off, when the size is empty, or without a font.
pub fn show(state: &mut State, window: &Window, size: Size<i32, Logical>) {
    if state.config.windows.show_size() {
        write(state, window, size);
    }
}

/// Shows the size of a window that is being moved (`show_size_moving`).
pub fn show_moving(state: &mut State, window: &Window) {
    if state.config.windows.show_size_moving {
        write(state, window, window.geometry().size);
    }
}

/// The font of the compositor's own words, when one was found.
pub fn font(state: &State) -> Option<&FontVec> {
    state.frames.pictures.font.as_ref()
}

/// The colours of the size label: the box and the words.
pub const LABEL: [u8; 3] = [28, 30, 38];
pub const WORDS: [u8; 3] = [255, 255, 255];

/// A picture of some words on a box of `bg`, the words in `fg`, and the picture's size in points.
pub fn picture(font: &FontVec, words: &str, bg: [u8; 3], fg: [u8; 3]) -> (MemoryRenderBuffer, Size<i32, Logical>) {
    let (pixels, (width, height)) = paint(font, words, bg, fg);
    let picture = MemoryRenderBuffer::from_slice(&pixels, Fourcc::Argb8888, (width, height), PICTURE_SCALE, Transform::Normal, None);
    (picture, Size::from((width / PICTURE_SCALE, height / PICTURE_SCALE)))
}

fn write(state: &mut State, window: &Window, size: Size<i32, Logical>) {
    if size.w <= 0 || size.h <= 0 {
        return;
    }
    let words = text(size);
    if state.size_label.as_ref().is_some_and(|l| l.window == *window && l.text == words) {
        return;
    }
    let Some(font) = state.frames.pictures.font.as_ref() else { return };
    let (picture, size) = picture(font, &words, LABEL, WORDS);
    state.size_label = Some(SizeLabel { window: window.clone(), text: words, picture, size });
}

/// Letters in a circle, large: the count before a recording. The circle is `across` points wide and `bg` is nearly
/// solid; outside it nothing is drawn.
pub fn round(font: &FontVec, words: &str, across: i32, text: f32, bg: [u8; 3], fg: [u8; 3]) -> (MemoryRenderBuffer, Size<i32, Logical>) {
    let side = across * PICTURE_SCALE;
    let pixels = paint_round(font, words, side, text * PICTURE_SCALE as f32, bg, fg);
    let picture = MemoryRenderBuffer::from_slice(&pixels, Fourcc::Argb8888, (side, side), PICTURE_SCALE, Transform::Normal, None);
    (picture, Size::from((across, across)))
}

fn paint_round(font: &FontVec, words: &str, side: i32, text: f32, bg: [u8; 3], fg: [u8; 3]) -> Vec<u8> {
    let mut pixels = vec![0u8; side.max(0) as usize * side.max(0) as usize * 4];
    let half = side as f32 / 2.0;
    for y in 0..side {
        for x in 0..side {
            let from_middle = ((x as f32 + 0.5 - half).powi(2) + (y as f32 + 0.5 - half).powi(2)).sqrt();
            // the edge is smoothed over one pixel
            blend(&mut pixels, side, x, y, bg, (half - from_middle).clamp(0.0, 1.0) * 0.92);
        }
    }
    let size = PxScale::from(text);
    let scaled = font.as_scaled(size);
    let letters: Vec<char> = words.chars().take(MOST_LETTERS).collect();
    let width: f32 = letters.iter().map(|c| scaled.h_advance(font.glyph_id(*c))).sum();
    let baseline = half + (scaled.ascent() + scaled.descent()) / 2.0;
    let mut x = half - width / 2.0;
    for c in letters {
        let id = font.glyph_id(c);
        let glyph = id.with_scale_and_position(size, point(x, baseline));
        x += scaled.h_advance(id);
        if let Some(outline) = font.outline_glyph(glyph) {
            let bounds = outline.px_bounds();
            outline.draw(|gx, gy, coverage| {
                blend(&mut pixels, side, bounds.min.x as i32 + gx as i32, bounds.min.y as i32 + gy as i32, fg, coverage);
            });
        }
    }
    pixels
}

/// The picture of some words on a box, in pixels: premultiplied, blue first, and the size in pixels.
fn paint(font: &FontVec, words: &str, bg: [u8; 3], fg: [u8; 3]) -> (Vec<u8>, (i32, i32)) {
    let size = PxScale::from(TEXT * PICTURE_SCALE as f32);
    let scaled = font.as_scaled(size);
    let letters: Vec<char> = words.chars().take(MOST_LETTERS).collect();
    let mut width = 0.0;
    let mut last = None;
    for c in &letters {
        let id = font.glyph_id(*c);
        width += last.map_or(0.0, |l| scaled.kern(l, id)) + scaled.h_advance(id);
        last = Some(id);
    }
    let pad = PAD * PICTURE_SCALE;
    let (w, h) = ((width.ceil() as i32 + 2 * pad).max(1), ((scaled.ascent() - scaled.descent()).ceil() as i32 + 2 * pad).max(1));
    let mut pixels = vec![0u8; w as usize * h as usize * 4];
    for y in 0..h {
        for x in 0..w {
            blend(&mut pixels, w, x, y, bg, 1.0);
        }
    }
    let baseline = pad as f32 + scaled.ascent();
    let mut x = pad as f32;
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
                blend(&mut pixels, w, bounds.min.x as i32 + gx as i32, bounds.min.y as i32 + gy as i32, fg, coverage);
            });
        }
    }
    (pixels, (w, h))
}

/// Draws the label, centred on the middle of its window, when that middle is on this screen.
pub fn draw<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let Some(label) = state.size_label.as_ref() else { return };
    let Some(at) = state.space.element_location(&label.window) else { return };
    let geometry = label.window.geometry();
    let middle = at + geometry.loc + Point::from((geometry.size.w / 2, geometry.size.h / 2));
    let area = screen.area;
    if middle.x < area.loc.x || middle.y < area.loc.y || middle.x >= area.loc.x + area.size.w || middle.y >= area.loc.y + area.size.h {
        return;
    }
    let corner = middle - screen.area.loc - Point::from((label.size.w / 2, label.size.h / 2));
    let place = Point::<f64, Logical>::from((f64::from(corner.x), f64::from(corner.y))).to_physical(screen.scale);
    if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(renderer, place, &label.picture, Some(1.0), None, None, Kind::Unspecified) {
        out.push(Elements::Picture(e));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_are_the_size_in_points() {
        assert_eq!(text(Size::from((1024, 640))), "1024 x 640");
        assert_eq!(text(Size::from((1, 1))), "1 x 1");
    }

    #[test]
    fn the_picture_is_a_whole_number_of_points_and_the_words_fit_in_it() {
        let Some(font) = crate::frame::picture::Pictures::new().font else { return };
        let (pixels, (w, h)) = paint(&font, &text(Size::from((1920, 1080))), LABEL, WORDS);
        assert_eq!(pixels.len(), w as usize * h as usize * 4);
        assert!(w % PICTURE_SCALE == 0 && h % PICTURE_SCALE == 0 && w > 0 && h > 0);
        // every pixel is solid: the label is a dark box, not a see-through one
        assert!(pixels.chunks_exact(4).all(|p| p[3] == 255));
        // and the letters are there, brighter than the box
        assert!(pixels.chunks_exact(4).any(|p| p[0] > 200));
    }
}
