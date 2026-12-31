//! The side panel of the cube's overview, down the left edge: a heading with how many windows are open, then every desktop
//! with its windows. Here is where its lines are and how it is painted; `overview.rs` holds the list and takes the hand.

use ab_glyph::FontVec;
use smithay::utils::{Logical, Point, Rectangle};

use super::{
    menu::rounded,
    overview::{Band, fitted, paint_badge, text, text_width},
    picture::{Rgb, blend},
};

type Rect = Rectangle<i32, Logical>;

/// The panel's width in points, before the text size.
const WIDTH: i32 = 280;
/// Narrower than this there is no panel.
const NARROWEST: i32 = 140;
/// Round the list inside the panel.
const PAD: i32 = 8;
/// Between one desktop's part and the next.
const GAP: i32 = 6;

/// The panel's width on a screen with `usable` points free across, at a text size: at most a quarter of it.
pub fn width(usable: i32, text: f64) -> Option<i32> {
    let w = ((f64::from(WIDTH) * text).round() as i32).min(usable / 4);
    (w >= NARROWEST).then_some(w)
}

/// The height of a window's line, and of the icon or badge in it.
pub fn row_height(band: Band) -> i32 {
    band.label + 10
}

pub fn icon_side(band: Band) -> i32 {
    band.label - 2
}

/// Where the icon of a window's line is.
pub fn icon_at(row: Rect, band: Band) -> Point<i32, Logical> {
    (row.loc.x + 8, row.loc.y + (row.size.h - icon_side(band)) / 2).into()
}

/// The part of the panel the list is shown in, under the heading.
pub fn list_area(panel: Rect, band: Band) -> Rect {
    let head = row_height(band) + PAD;
    Rectangle::new((panel.loc.x + PAD, panel.loc.y + head).into(), ((panel.size.w - 2 * PAD).max(0), (panel.size.h - head - PAD).max(0)).into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// A desktop's name, by the group's place.
    Head(usize),
    /// A window: its group, and its index among all the windows of the list.
    Window(usize, usize),
    /// A desktop without windows.
    Empty(usize),
}

/// One line of the list, `y` from the list's top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub line: Line,
    pub y: i32,
    pub h: i32,
}

/// The lines of groups with `counts` windows, and the height of them all.
pub fn list(counts: &[usize], band: Band) -> (Vec<Entry>, i32) {
    let (head, row) = (band.label + 6, row_height(band));
    let mut out = Vec::new();
    let mut y = 0;
    let mut window = 0;
    for (group, &n) in counts.iter().enumerate() {
        if group > 0 {
            y += GAP;
        }
        out.push(Entry { line: Line::Head(group), y, h: head });
        y += head;
        if n == 0 {
            out.push(Entry { line: Line::Empty(group), y, h: band.label });
            y += band.label;
        }
        for _ in 0..n {
            out.push(Entry { line: Line::Window(group, window), y, h: row });
            y += row;
            window += 1;
        }
    }
    (out, y)
}

/// How far a list of `content` points can be scrolled in `view` points.
pub fn most_scroll(content: i32, view: i32) -> i32 {
    (content - view).max(0)
}

/// Where a line is on the screen.
pub fn place(area: Rect, scroll: i32, entry: &Entry) -> Rect {
    Rectangle::new((area.loc.x, area.loc.y + entry.y - scroll).into(), (area.size.w, entry.h).into())
}

/// What a point of the panel is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// A window, by its index in the list.
    Row(usize),
    /// A desktop's name or its empty line.
    Group(usize),
    Back,
}

/// What a point is on; None outside the panel. A line scrolled out of the list's room is not there.
pub fn spot(pos: Point<f64, Logical>, panel: Rect, band: Band, scroll: i32, entries: &[Entry]) -> Option<Spot> {
    if !panel.to_f64().contains(pos) {
        return None;
    }
    let area = list_area(panel, band);
    if !area.to_f64().contains(pos) {
        return Some(Spot::Back);
    }
    let hit = entries.iter().find(|e| place(area, scroll, e).to_f64().contains(pos));
    Some(match hit.map(|e| e.line) {
        Some(Line::Window(_, i)) => Spot::Row(i),
        Some(Line::Head(g) | Line::Empty(g)) => Spot::Group(g),
        None => Spot::Back,
    })
}

/// What the panel shows of one desktop: its name, and its windows' titles with whether they have an icon.
pub type Shown = (String, Vec<(String, bool)>);

/// The pixels of the panel, `size` points large and `k` times finer. `front` is the group of the cube's front desktop, and
/// `drop` the one a carried window would go to.
pub fn paint(font: Option<&FontVec>, size: (i32, i32), groups: &[Shown], scroll: i32, (front, drop): (Option<usize>, Option<usize>), light: bool, k: i32, band: Band) -> Vec<u8> {
    let (bw, bh) = (size.0 * k, size.1 * k);
    let mut pixels = vec![0u8; bw.max(0) as usize * bh.max(0) as usize * 4];
    let (ground, card, accent, ink, muted): (Rgb, Rgb, Rgb, Rgb, Rgb) = if light {
        ([244, 245, 248], [222, 226, 236], [30, 100, 220], [24, 24, 28], [90, 95, 112])
    } else {
        ([22, 24, 33], [44, 47, 66], [120, 165, 255], [255, 255, 255], [184, 188, 203])
    };
    // a rounded box in buffer pixels, only where `clip` lets it
    let boxed = |pixels: &mut [u8], (x, y, w, h): (i32, i32, i32, i32), colour: Rgb, radius: i32, clip: (i32, i32)| {
        for py in y.max(clip.0)..(y + h).min(clip.1) {
            for px in x..x + w {
                let shape = rounded((px as f32 + 0.5, py as f32 + 0.5), (x as f32, y as f32, w as f32, h as f32), radius as f32);
                blend(pixels, bw, px, py, colour, shape);
            }
        }
    };
    boxed(&mut pixels, (0, 0, bw, bh), ground, 12 * k, (0, bh));
    let px = band.text * 1.2 * k as f32;
    let panel = Rectangle::new((0, 0).into(), size.into());
    let area = list_area(panel, band);
    // the list, drawn on its own so that lines half out of its room are cut
    let (lw, lh) = (area.size.w * k, area.size.h * k);
    let mut list_pixels = vec![0u8; lw.max(0) as usize * lh.max(0) as usize * 4];
    let counts: Vec<usize> = groups.iter().map(|g| g.1.len()).collect();
    let titles: Vec<&(String, bool)> = groups.iter().flat_map(|g| g.1.iter()).collect();
    for entry in list(&counts, band).0 {
        let (y, h) = ((entry.y - scroll) * k, entry.h * k);
        if y + h <= 0 || y >= lh {
            continue;
        }
        // painted into a line of its own and then laid on the list
        let mut line = vec![0u8; lw.max(0) as usize * h.max(0) as usize * 4];
        let back = |line: &mut Vec<u8>, colour: Rgb| {
            for py in 0..h - k {
                for px in 0..lw {
                    let shape = rounded((px as f32 + 0.5, py as f32 + 0.5), (0.0, 0.0, lw as f32, (h - k) as f32), (8 * k) as f32);
                    blend(line, lw, px, py, colour, shape);
                }
            }
        };
        let write = |line: &mut Vec<u8>, label: &str, x: i32, ink: Rgb| {
            let shown = fitted(font, label, px, (lw - x - 8 * k) as f32);
            text(line, lw, font, &shown, px, (x, lw - 8 * k), (0, h), ink);
        };
        match entry.line {
            Line::Head(g) => {
                let Some((name, windows)) = groups.get(g) else { continue };
                if drop == Some(g) {
                    back(&mut line, accent);
                }
                let number = windows.len().to_string();
                let wide = font.map_or(0.0, |f| text_width(f, &number, px)) as i32;
                text(&mut line, lw, font, &number, px, (lw - 8 * k - wide, lw), (0, h), if drop == Some(g) { ground } else { muted });
                let name = fitted(font, name, px, (lw - wide - 28 * k) as f32);
                let colour = match () {
                    () if drop == Some(g) => ground,
                    () if front == Some(g) => accent,
                    () => ink,
                };
                text(&mut line, lw, font, &name, px, (8 * k, lw - wide - 12 * k), (0, h), colour);
            }
            Line::Empty(g) => {
                if drop == Some(g) {
                    back(&mut line, card);
                }
                write(&mut line, "No windows", 8 * k, muted);
            }
            Line::Window(_, i) => {
                let Some((title, icon)) = titles.get(i) else { continue };
                back(&mut line, card);
                let side = icon_side(band);
                if !icon {
                    paint_badge(&mut line, lw, font, title, (8 * k, (h - side * k) / 2), side * k);
                }
                write(&mut line, title, (8 + side + 8) * k, ink);
            }
        }
        // lay the line on the list, where it is inside it
        for row in 0..h {
            let at = y + row;
            if at < 0 || at >= lh {
                continue;
            }
            let (from, to, n) = ((row * lw * 4) as usize, (at * lw * 4) as usize, (lw * 4) as usize);
            list_pixels[to..to + n].copy_from_slice(&line[from..from + n]);
        }
    }
    // the list over the panel's ground (its colours are multiplied by their alpha already)
    for y in 0..lh {
        for x in 0..lw {
            let from = ((y * lw + x) * 4) as usize;
            let alpha = u32::from(list_pixels[from + 3]);
            if alpha == 0 {
                continue;
            }
            let to = (((y + area.loc.y * k) * bw + x + area.loc.x * k) * 4) as usize;
            if let Some(under) = pixels.get_mut(to..to + 4) {
                for (c, over) in under.iter_mut().zip(&list_pixels[from..from + 4]) {
                    *c = (u32::from(*over) + u32::from(*c) * (255 - alpha) / 255).min(255) as u8;
                }
            }
        }
    }
    let total: usize = counts.iter().sum();
    let heading = if total == 1 { "1 open window".to_owned() } else { format!("{total} open windows") };
    let head = row_height(band) * k;
    let heading = fitted(font, &heading, px, (bw - 28 * k) as f32);
    text(&mut pixels, bw, font, &heading, px, (14 * k, bw - 14 * k), (PAD / 2 * k, head), ink);
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel() -> Rect {
        Rectangle::new((12, 12).into(), (280, 400).into())
    }

    #[test]
    fn the_panel_takes_at_most_a_quarter_of_the_screen() {
        assert_eq!(width(1920, 1.0), Some(280));
        assert_eq!(width(1000, 1.0), Some(250));
        assert_eq!(width(1920, 1.5), Some(420));
        assert_eq!(width(500, 1.0), None, "no room for one");
    }

    #[test]
    fn each_desktop_has_its_name_and_its_windows_under_it() {
        let band = Band::at(1.0);
        let (lines, height) = list(&[2, 0, 1], band);
        let what: Vec<Line> = lines.iter().map(|e| e.line).collect();
        assert_eq!(what, [Line::Head(0), Line::Window(0, 0), Line::Window(0, 1), Line::Head(1), Line::Empty(1), Line::Head(2), Line::Window(2, 2)]);
        assert!(lines.windows(2).all(|p| p[0].y + p[0].h <= p[1].y), "{lines:?}");
        let last = lines[lines.len() - 1];
        assert_eq!(height, last.y + last.h);
    }

    #[test]
    fn a_long_list_scrolls_no_further_than_its_end() {
        let band = Band::at(1.0);
        let (lines, height) = list(&[30], band);
        let area = list_area(panel(), band);
        let most = most_scroll(height, area.size.h);
        assert!(most > 0);
        let last = place(area, most, &lines[lines.len() - 1]);
        assert_eq!(last.loc.y + last.size.h, area.loc.y + area.size.h);
        assert_eq!(most_scroll(50, area.size.h), 0, "a short list stays");
    }

    #[test]
    fn a_point_finds_the_line_under_it_also_when_scrolled() {
        let band = Band::at(1.0);
        let (lines, _) = list(&[1, 20], band);
        let area = list_area(panel(), band);
        let middle = |e: &Entry, scroll: i32| {
            let r = place(area, scroll, e);
            Point::<f64, Logical>::from((f64::from(r.loc.x) + 20.0, f64::from(r.loc.y + r.size.h / 2)))
        };
        assert_eq!(spot(middle(&lines[0], 0), panel(), band, 0, &lines), Some(Spot::Group(0)));
        assert_eq!(spot(middle(&lines[1], 0), panel(), band, 0, &lines), Some(Spot::Row(0)));
        assert_eq!(spot(middle(&lines[5], 100), panel(), band, 100, &lines), Some(Spot::Row(3)));
        // the heading, and a line scrolled up under it
        assert_eq!(spot((40.0, 20.0).into(), panel(), band, 100, &lines), Some(Spot::Back));
        assert_eq!(spot((600.0, 100.0).into(), panel(), band, 0, &lines), None);
    }

    #[test]
    fn the_panel_is_painted_at_its_size_with_no_font() {
        let groups = vec![("Desktop 1".to_owned(), vec![("a".to_owned(), false); 20]), ("Desktop 2".to_owned(), Vec::new())];
        for scroll in [0, 37, 10_000] {
            let pixels = paint(None, (280, 400), &groups, scroll, (Some(0), Some(1)), false, 2, Band::at(1.0));
            assert_eq!(pixels.len(), 280 * 2 * 400 * 2 * 4);
            assert!(pixels.iter().any(|b| *b != 0));
        }
    }
}
