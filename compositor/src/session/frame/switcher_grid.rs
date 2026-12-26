//! The window switcher's thumbnails (`[windows] switcher = "thumbnails"`, the default): the panel in the middle of the
//! screen has a cell for each window of the list, most recently used first. A cell has its title on a band above a
//! live picture of its window, fitted in 240 by 150 points, and the chosen cell has a frame. The cells fill columns in
//! 90% of the screen's width, at most three rows are shown, and the rows scroll with the choice. A screen too small for
//! that makes the cells smaller. Nothing here takes input: the switcher turns presses and keys into choices with these
//! functions, and the lists and snap assist keep their rows (`switcher.rs`).

use std::ops::Range;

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
    reexports::wayland_server::protocol::wl_buffer::WlBuffer,
    utils::{IsAlive, Logical, Point, Rectangle, Size, Transform},
};

use super::{
    menu::rounded,
    overview::{fit, icon_element, paint_badge, small_window},
    picture::{Rgb, blend},
    switcher::{Press, Switcher, SwitcherKey, title_of},
};
use crate::{
    render::{Drawn, Elements, Screen},
    state::State,
    toplevel_icon::icon_of,
    windows,
};

type Rect = Rectangle<i32, Logical>;

/// The picture of a window at most, in points: it is fitted in this box and keeps its proportions.
pub const PICTURE: (i32, i32) = (240, 150);
/// The title band above each picture, in points.
const TITLE: i32 = 28;
/// Between the cells, and between the screen's edge and the cells.
const GAP: i32 = 12;
const MARGIN: i32 = 16;
/// Rows shown at once; a longer list scrolls with the choice.
const ROWS: usize = 3;
/// The frame of the chosen cell, in points.
const FRAME: i32 = 3;
/// The side of a program's icon in a title, and of the one a minimised window shows in its card.
const ICON: i32 = 20;
const CARD_ICON: i32 = 48;
/// How far the title's text and icon are from the cell's left edge, in points.
const PAD: i32 = 6;
/// The side of the sign that a window asked for attention, in points, and its colour.
pub(super) const DOT: i32 = 8;
pub(super) const DOT_COLOUR: Rgb = [255, 149, 0];
/// The title's text size in points, before the text size setting.
const TEXT: f32 = 13.0;
/// The panel is never smaller than this share of its first size, however small the screen.
const LEAST: f64 = 0.3;

/// The layout of the panel: how many columns, how big a cell is, and which rows are shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grid {
    /// The panel in the screen's own coordinates.
    pub panel: Rect,
    pub cols: usize,
    /// One cell: its title band and its picture box together.
    pub cell: Size<i32, Logical>,
    /// The title band's height; the picture box is under it.
    pub title: i32,
    /// How many windows the list has.
    pub len: usize,
    /// The rows of cells shown, counted from the list's first row.
    pub rows: Range<usize>,
}

impl Grid {
    /// The windows (indices into the list) whose cells are shown.
    pub fn items(&self) -> Range<usize> {
        (self.rows.start * self.cols).min(self.len)..(self.rows.end * self.cols).min(self.len)
    }

    /// The cell of a window, in the screen's coordinates, when it is shown.
    pub fn cell_at(&self, index: usize) -> Option<Rect> {
        let row = index / self.cols;
        if index >= self.len || !self.rows.contains(&row) {
            return None;
        }
        let (col, shown) = (index % self.cols, row - self.rows.start);
        let x = self.panel.loc.x + MARGIN + col as i32 * (self.cell.w + GAP);
        let y = self.panel.loc.y + MARGIN + shown as i32 * (self.cell.h + GAP);
        Some(Rect::new((x, y).into(), self.cell))
    }

    /// The picture box of a cell: under its title band, and inside the frame's three other sides, or the picture of a
    /// wide window would be drawn over the frame.
    pub fn picture_at(&self, cell: Rect) -> Rect {
        Rect::new((cell.loc.x + FRAME, cell.loc.y + self.title).into(), (self.cell.w - 2 * FRAME, self.cell.h - self.title - FRAME).into())
    }

    /// What a press at a point is: on a cell (its index in the list), on the panel's own edge, or outside it.
    pub(super) fn press(&self, pos: Point<f64, Logical>) -> Press {
        match self.items().find(|i| self.cell_at(*i).is_some_and(|c| c.to_f64().contains(pos))) {
            Some(i) => Press::Row(i),
            None if self.panel.to_f64().contains(pos) => Press::Edge,
            None => Press::Outside,
        }
    }
}

/// The layout of the panel for `len` windows with `chosen` chosen, centred on `screen`. Cells are as large as they may
/// be; a screen too small for three rows of them gets smaller ones.
pub fn layout(screen: Rect, len: usize, chosen: usize) -> Grid {
    let budget = (screen.size.w * 9 / 10, screen.size.h * 9 / 10);
    let mut scale = 1.0;
    let mut grid = arrange(budget, len, chosen, scale);
    while (grid.panel.size.w > budget.0 || grid.panel.size.h > budget.1) && scale > LEAST {
        scale *= 0.9;
        grid = arrange(budget, len, chosen, scale);
    }
    let at = screen.loc + Point::<i32, Logical>::from(((screen.size.w - grid.panel.size.w) / 2, (screen.size.h - grid.panel.size.h) / 2));
    grid.panel.loc = at;
    grid
}

/// The grid at `scale`, with its panel at the origin.
fn arrange(budget: (i32, i32), len: usize, chosen: usize, scale: f64) -> Grid {
    let (pw, ph) = ((PICTURE.0 as f64 * scale).floor() as i32, (PICTURE.1 as f64 * scale).floor() as i32);
    let title = (TITLE as f64 * scale).floor() as i32;
    let cell = Size::from((pw.max(1) + 2 * FRAME, ph.max(1) + title + FRAME));
    let inside = budget.0 - 2 * MARGIN;
    let cols = ((inside + GAP) / (cell.w + GAP)).max(1) as usize;
    let cols = cols.min(len.max(1));
    let total = len.div_ceil(cols);
    let shown = total.min(ROWS);
    let row = chosen / cols;
    let first = row.saturating_sub(shown.saturating_sub(1)).min(total.saturating_sub(shown));
    let rows = first..first + shown;
    let w = cols as i32 * cell.w + (cols as i32 - 1) * GAP + 2 * MARGIN;
    let h = shown as i32 * cell.h + (shown as i32 - 1).max(0) * GAP + 2 * MARGIN;
    Grid { panel: Rect::new((0, 0).into(), (w, h).into()), cols, cell, title, len, rows }
}

/// Where the choice goes on a key: the next or the one before (going round), or a row up or down in the same column
/// (going round to the other end of the column). Other keys leave it where it is.
pub fn move_choice(len: usize, cols: usize, chosen: usize, key: SwitcherKey) -> usize {
    if len == 0 {
        return 0;
    }
    let cols = cols.clamp(1, len);
    match key {
        SwitcherKey::Next => (chosen + 1) % len,
        SwitcherKey::Previous => (chosen + len - 1) % len,
        SwitcherKey::Down if chosen + cols < len => chosen + cols,
        SwitcherKey::Down => chosen % cols,
        SwitcherKey::Up if chosen >= cols => chosen - cols,
        SwitcherKey::Up => {
            // the last window of this column
            let last = len - 1;
            last - (last % cols + cols - chosen % cols) % cols
        }
        _ => chosen,
    }
}

/// What the painted panel was made from: when any of it changes the panel is painted again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    grid: Grid,
    chosen: usize,
    /// Per shown cell: its title, its badge's title (none where it has a program's icon), whether it is minimised and
    /// whether it asked for attention.
    cells: Vec<(String, Option<String>, bool, bool)>,
    light: bool,
    scale: i32,
    /// The text size, in thousandths.
    text: u32,
}

/// The last painted panel, kept until its key changes.
pub type GridKept = std::cell::RefCell<Option<(Key, MemoryRenderBuffer)>>;

struct Palette {
    ground: Rgb,
    card: Rgb,
    accent: Rgb,
    ink: Rgb,
}

fn palette(light: bool) -> Palette {
    if light {
        Palette { ground: [244, 245, 248], card: [222, 226, 236], accent: [30, 100, 220], ink: [24, 24, 28] }
    } else {
        Palette { ground: [38, 40, 58], card: [48, 52, 72], accent: [120, 165, 255], ink: [255, 255, 255] }
    }
}

/// The width of a text in pixels.
fn text_width(font: &FontVec, label: &str, px: f32) -> f32 {
    let scaled = font.as_scaled(PxScale::from(px));
    label.chars().map(|c| scaled.h_advance(font.glyph_id(c))).sum()
}

/// The label cut short with an ellipsis when it is wider than `room` pixels. Without a font it is left as it is.
fn fitted(font: Option<&FontVec>, label: &str, px: f32, room: f32) -> String {
    let Some(font) = font else { return label.to_owned() };
    if text_width(font, label, px) <= room {
        return label.to_owned();
    }
    let mut kept: Vec<char> = label.chars().collect();
    while !kept.is_empty() && text_width(font, &format!("{}…", kept.iter().collect::<String>()), px) > room {
        kept.pop();
    }
    format!("{}…", kept.iter().collect::<String>())
}

/// Paints `label` from `x0` to `x1`, centred in the band from `top` for `height` pixels.
fn text(pixels: &mut [u8], width: i32, font: Option<&FontVec>, label: &str, px: f32, (x0, x1): (i32, i32), (top, height): (i32, i32), ink: Rgb) {
    let Some(font) = font else { return };
    let size = PxScale::from(px);
    let scaled = font.as_scaled(size);
    let baseline = top as f32 + (height as f32 + scaled.ascent() + scaled.descent()) / 2.0;
    let mut x = x0 as f32;
    for c in label.chars() {
        let id = font.glyph_id(c);
        let glyph = id.with_scale_and_position(size, point(x, baseline));
        x += scaled.h_advance(id);
        if x > x1 as f32 {
            break;
        }
        if let Some(outline) = font.outline_glyph(glyph) {
            let bounds = outline.px_bounds();
            outline.draw(|gx, gy, coverage| blend(pixels, width, bounds.min.x as i32 + gx as i32, bounds.min.y as i32 + gy as i32, ink, coverage));
        }
    }
}

/// Paints a rectangle of `(x0, y0, x1, y1)` pixels in `colour`.
fn fill(pixels: &mut [u8], width: i32, (x0, y0, x1, y1): (i32, i32, i32, i32), colour: Rgb) {
    for y in y0..y1 {
        for x in x0..x1 {
            blend(pixels, width, x, y, colour, 1.0);
        }
    }
}

/// The pixels of the whole panel: its ground, and for each shown cell its title, its badge, its card when it is
/// minimised, and the frame when it is chosen. The pictures and icons are drawn over it, in the picture boxes.
fn paint(font: Option<&FontVec>, key: &Key) -> Vec<u8> {
    let (grid, k) = (&key.grid, key.scale);
    let (w, h) = (grid.panel.size.w * k, grid.panel.size.h * k);
    let mut pixels = vec![0u8; w.max(0) as usize * h.max(0) as usize * 4];
    let p = palette(key.light);
    let radius = (10 * k) as f32;
    for y in 0..h {
        for x in 0..w {
            let q = (x as f32 + 0.5, y as f32 + 0.5);
            blend(&mut pixels, w, x, y, p.ground, rounded(q, (0.0, 0.0, w as f32, h as f32), radius));
        }
    }
    let px = TEXT * (key.text as f32 / 1000.0) * 1.2 * k as f32;
    for (n, (title, mark, minimised, asked)) in key.cells.iter().enumerate() {
        let index = grid.items().start + n;
        let Some(cell) = grid.cell_at(index) else { continue };
        let rel = cell.loc - grid.panel.loc;
        let (x0, y0) = (rel.x * k, rel.y * k);
        let (cw, ch) = (cell.size.w * k, cell.size.h * k);
        let (band, pic_top) = (grid.title * k, y0 + grid.title * k);
        if index == key.chosen {
            let f = FRAME * k;
            fill(&mut pixels, w, (x0, y0, x0 + cw, y0 + f), p.accent);
            fill(&mut pixels, w, (x0, y0 + ch - f, x0 + cw, y0 + ch), p.accent);
            fill(&mut pixels, w, (x0, y0, x0 + f, y0 + ch), p.accent);
            fill(&mut pixels, w, (x0 + cw - f, y0, x0 + cw, y0 + ch), p.accent);
        }
        if *minimised {
            let f = FRAME * k;
            fill(&mut pixels, w, (x0 + f, pic_top, x0 + cw - f, y0 + ch - f), p.card);
        }
        let side = if *minimised { CARD_ICON * k } else { ICON * k };
        let mark_at = if *minimised {
            (x0 + (cw - side) / 2, pic_top + (ch - band - side) / 2)
        } else {
            (x0 + PAD * k, y0 + (band - side) / 2)
        };
        if let Some(mark) = mark {
            paint_badge(&mut pixels, w, font, mark, mark_at, side);
        }
        let text_x = x0 + (PAD + ICON + PAD) * k;
        let mut end = x0 + cw - PAD * k;
        if *asked {
            let dot = cell_dot(cell, grid.title);
            let (side, at) = ((dot.size.w * k), dot.loc - grid.panel.loc);
            for y in 0..side {
                for x in 0..side {
                    let shape = rounded((x as f32 + 0.5, y as f32 + 0.5), (0.0, 0.0, side as f32, side as f32), side as f32 / 2.0);
                    blend(&mut pixels, w, at.x * k + x, at.y * k + y, DOT_COLOUR, shape);
                }
            }
            end = at.x * k - PAD * k;
        }
        let shown = fitted(font, title, px, (end - text_x) as f32);
        text(&mut pixels, w, font, &shown, px, (text_x, end), (y0, band), p.ink);
    }
    pixels
}

/// Where the sign that a cell's window asked for attention is: at the right end of its title band.
fn cell_dot(cell: Rect, title: i32) -> Rect {
    let side = DOT.min(title.max(1));
    Rect::new((cell.loc.x + cell.size.w - PAD - side, cell.loc.y + (title - side) / 2).into(), (side, side).into())
}

/// Paints the panel with its cells, and adds it to `out`: the programs' icons and the live pictures first, in front of
/// the panel's picture. Nothing is drawn for a screen the panel is not on.
pub(super) fn draw<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>, s: &Switcher, grid: &Grid)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    if !screen.area.overlaps(grid.panel) {
        return;
    }
    let k = screen.scale.ceil().max(1.0) as i32;
    let items = grid.items();
    let shown = &s.windows[items.clone()];
    // a window kept out of captures has no title, icon or picture there
    let hidden = |w: &Window| screen.capture && windows::hidden_from_capture(w);
    let icons: Vec<Option<WlBuffer>> = shown.iter().map(|w| if hidden(w) { None } else { icon_of(w) }).collect();
    let cells = shown
        .iter()
        .zip(&icons)
        .map(|(w, icon)| {
            let title = if hidden(w) { String::new() } else { title_of(w) };
            let mark = (icon.is_none() && !title.is_empty()).then(|| title.clone());
            (title, mark, state.minimized.contains(w), state.protocols.attention.contains(w))
        })
        .collect();
    let key = Key { grid: grid.clone(), chosen: s.chosen, cells, light: state.frames.metrics.light, scale: k, text: (state.frames.text * 1000.0).round() as u32 };
    let mut kept = s.grid_picture.borrow_mut();
    if kept.as_ref().is_none_or(|(old, _)| *old != key) {
        let (w, h) = (grid.panel.size.w * k, grid.panel.size.h * k);
        let pixels = paint(state.frames.pictures.font.as_ref(), &key);
        let buffer = MemoryRenderBuffer::from_slice(&pixels, Fourcc::Argb8888, (w, h), k, Transform::Normal, None);
        *kept = Some((key, buffer));
    }
    for (n, (window, icon)) in shown.iter().zip(&icons).enumerate() {
        let Some(cell) = grid.cell_at(items.start + n) else { continue };
        let minimised = state.minimized.contains(window);
        let picture = grid.picture_at(cell);
        let geometry = window.geometry().size;
        if let Some(buffer) = icon {
            let (side, at) = if minimised {
                (CARD_ICON, Point::<i32, Logical>::from((picture.loc.x + (picture.size.w - CARD_ICON) / 2, picture.loc.y + (picture.size.h - CARD_ICON) / 2)))
            } else {
                (ICON, Point::<i32, Logical>::from((cell.loc.x + PAD, cell.loc.y + (grid.title - ICON) / 2)))
            };
            let at = (at - screen.area.loc).to_f64().to_physical(screen.scale);
            if let Some(e) = icon_element(renderer, window, buffer, at, side) {
                out.push(Elements::Icon(e));
            }
        }
        // a minimised window has a card and its icon, not a picture; a window with no size has none yet
        if minimised || geometry.w <= 0 || geometry.h <= 0 || !window.alive() {
            continue;
        }
        let shrunk = fit(geometry, picture.size);
        let at = picture.loc + Point::<i32, Logical>::from(((picture.size.w - shrunk.w) / 2, (picture.size.h - shrunk.h) / 2));
        let by = f64::from(shrunk.w) / f64::from(geometry.w);
        small_window(renderer, screen, window, (at - screen.area.loc).to_f64(), Point::default(), by, out);
    }
    if let Some((_, buffer)) = kept.as_ref() {
        let at = (grid.panel.loc - screen.area.loc).to_f64().to_physical(screen.scale);
        if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(renderer, at, buffer, None, None, None, Kind::Unspecified) {
            out.push(Elements::Picture(e));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREENS: [(i32, i32); 4] = [(1280, 800), (1366, 768), (800, 600), (768, 1280)];
    const COUNTS: [usize; 4] = [1, 5, 12, 40];

    fn screen(w: i32, h: i32) -> Rect {
        Rectangle::new((0, 0).into(), (w, h).into())
    }

    fn inside(outer: Rect, inner: Rect) -> bool {
        inner.loc.x >= outer.loc.x && inner.loc.y >= outer.loc.y && inner.loc.x + inner.size.w <= outer.loc.x + outer.size.w && inner.loc.y + inner.size.h <= outer.loc.y + outer.size.h
    }

    fn overlap(a: Rect, b: Rect) -> bool {
        a.loc.x < b.loc.x + b.size.w && b.loc.x < a.loc.x + a.size.w && a.loc.y < b.loc.y + b.size.h && b.loc.y < a.loc.y + a.size.h
    }

    #[test]
    fn the_attention_sign_is_in_its_title_band_and_clear_of_the_titles_start_however_small_the_cells() {
        for (w, h) in [(1280, 800), (320, 240), (200, 120)] {
            let g = layout(screen(w, h), 12, 0);
            let cell = g.cell_at(g.items().start).unwrap();
            let dot = cell_dot(cell, g.title);
            assert!(inside(cell, dot), "{w}x{h}: {dot:?} in {cell:?}");
            assert!(dot.loc.y + dot.size.h <= cell.loc.y + g.title, "{w}x{h}: above the picture");
            assert!(dot.loc.x >= cell.loc.x + PAD + ICON + PAD, "{w}x{h}: after the title's start");
        }
    }

    #[test]
    fn every_cell_is_on_the_screen_and_none_overlap() {
        for (w, h) in SCREENS {
            for len in COUNTS {
                for chosen in [0, len - 1] {
                    let g = layout(screen(w, h), len, chosen);
                    let cells: Vec<Rect> = g.items().filter_map(|i| g.cell_at(i)).collect();
                    assert_eq!(cells.len(), g.items().len(), "{w}x{h}, {len} windows: every shown window has a cell");
                    assert!(inside(screen(w, h), g.panel), "{w}x{h}, {len}: the panel is on the screen");
                    for (i, a) in cells.iter().enumerate() {
                        assert!(inside(screen(w, h), *a), "{w}x{h}, {len}: cell {i} is on the screen");
                        assert!(inside(g.panel, *a), "{w}x{h}, {len}: cell {i} is in the panel");
                        for b in &cells[i + 1..] {
                            assert!(!overlap(*a, *b), "{w}x{h}, {len}: cells do not overlap");
                        }
                    }
                    assert!(g.items().contains(&chosen), "{w}x{h}, {len}: the chosen window is shown");
                }
            }
        }
    }

    #[test]
    fn a_cell_is_no_larger_than_its_picture_and_the_panel_is_centred() {
        let g = layout(screen(1280, 800), 5, 0);
        assert_eq!(g.cell, Size::<i32, Logical>::from((246, 181)));
        let first = g.cell_at(0).unwrap();
        let picture = g.picture_at(first);
        assert_eq!(picture.size, Size::<i32, Logical>::from(PICTURE), "the picture has its full size inside the frame");
        assert!(picture.loc.x - first.loc.x == FRAME && first.loc.y + first.size.h - picture.loc.y - picture.size.h == FRAME);
        assert_eq!(g.cols, 4, "1152 points less the margins, in 258 a column");
        assert_eq!(g.panel.loc, Point::<i32, Logical>::from(((1280 - g.panel.size.w) / 2, (800 - g.panel.size.h) / 2)));
        let small = layout(screen(800, 600), 12, 0);
        assert!(small.cell.w <= 246 && small.cell.h <= 181);
        assert!(small.panel.size.w <= 720 && small.panel.size.h <= 540, "the panel stays in 90% of the screen");
    }

    #[test]
    fn three_rows_at_most_and_the_choice_is_always_in_them() {
        let g = layout(screen(1280, 800), 40, 0);
        assert!(g.rows.len() <= ROWS);
        for chosen in 0..40 {
            let g = layout(screen(1280, 800), 40, chosen);
            assert!(g.items().contains(&chosen), "window {chosen} is shown");
        }
        let g = layout(screen(1280, 800), 40, 39);
        assert_eq!(g.rows.end, 10, "the last row is the one shown at the end");
    }

    #[test]
    fn the_choice_goes_round_and_up_and_down_stay_in_their_column() {
        // seven windows in three columns: rows of 3, 3 and 1
        assert_eq!(move_choice(7, 3, 0, SwitcherKey::Next), 1);
        assert_eq!(move_choice(7, 3, 6, SwitcherKey::Next), 0);
        assert_eq!(move_choice(7, 3, 0, SwitcherKey::Previous), 6);
        assert_eq!(move_choice(7, 3, 0, SwitcherKey::Down), 3);
        assert_eq!(move_choice(7, 3, 3, SwitcherKey::Down), 6);
        assert_eq!(move_choice(7, 3, 6, SwitcherKey::Down), 0, "below the last row: the top of its column");
        assert_eq!(move_choice(7, 3, 5, SwitcherKey::Down), 2, "column 3 has no row below 5");
        assert_eq!(move_choice(7, 3, 0, SwitcherKey::Up), 6, "above the top: the last of its column");
        assert_eq!(move_choice(7, 3, 1, SwitcherKey::Up), 4);
        assert_eq!(move_choice(7, 3, 4, SwitcherKey::Up), 1);
        assert_eq!(move_choice(7, 3, 4, SwitcherKey::Confirm), 4, "other keys do not move it");
        assert_eq!(move_choice(0, 3, 0, SwitcherKey::Next), 0);
        assert_eq!(move_choice(1, 4, 0, SwitcherKey::Down), 0, "one window: the arrows stay on it");
    }

    #[test]
    fn a_point_is_on_a_cell_on_the_panel_or_outside() {
        let g = layout(screen(1280, 800), 5, 0);
        let first = g.cell_at(0).unwrap();
        let centre = Point::<f64, Logical>::from(((first.loc.x + 120) as f64, (first.loc.y + 90) as f64));
        assert_eq!(g.press(centre), Press::Row(0));
        let edge = Point::<f64, Logical>::from((g.panel.loc.x as f64 + 2.0, g.panel.loc.y as f64 + 2.0));
        assert_eq!(g.press(edge), Press::Edge);
        assert_eq!(g.press(Point::from((2.0, 2.0))), Press::Outside);
    }

    #[test]
    fn the_scroll_follows_the_choice() {
        let mut chosen = 0;
        for _ in 0..40 {
            chosen = move_choice(40, 4, chosen, SwitcherKey::Next);
            let g = layout(screen(1280, 800), 40, chosen);
            assert!(g.items().contains(&chosen));
        }
        assert_eq!(chosen, 0, "forty steps round a list of forty");
    }
}
