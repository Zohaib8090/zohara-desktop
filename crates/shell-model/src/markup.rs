//! The picture editor's marks: pen, highlighter, arrow, box, text, blur and crop. They are kept as a list in picture
//! pixels, so the window draws them at any size and the saved file gets them at full size. Pixelation (the blur) is
//! real: the pixels of the region are replaced by block averages, so nothing can be undone in the saved file. Pure
//! logic, no display. Text that comes from the person is cut short and stripped of control characters.

/// Most marks kept in one picture; past this a new mark is refused.
pub const MOST_MARKS: usize = 1000;
/// Most points kept in one pen or highlighter stroke.
pub const MOST_POINTS: usize = 4000;
/// Most characters kept in one text mark.
pub const MOST_TEXT: usize = 200;
/// The widths the person can choose, in picture pixels: thin, medium, thick.
pub const WIDTHS: [f64; 3] = [3.0, 6.0, 12.0];
/// The colours the person can choose (red, blue, green, yellow, black, white), as RGB from 0 to 1.
pub const COLOURS: [[f64; 3]; 6] = [
    [0.90, 0.10, 0.10],
    [0.10, 0.45, 1.00],
    [0.10, 0.70, 0.20],
    [1.00, 0.80, 0.10],
    [0.00, 0.00, 0.00],
    [1.00, 1.00, 1.00],
];
/// The least block size of the blur, in picture pixels.
pub const BLOCK: i32 = 12;
/// A shape dragged less than this many picture pixels was a click, not a shape.
pub const LEAST: f64 = 4.0;

/// The blur's block for a picture: larger on a large one (a high-density screen has large text).
pub fn block_for(width: i32, height: i32) -> i32 {
    (width.max(height) / 100).max(BLOCK)
}

pub type Point = (f64, f64);

/// Which tool the person has chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Pen,
    Highlighter,
    Arrow,
    Box,
    Text,
    Blur,
    Crop,
}

/// One mark. `colour` is an index into `COLOURS`, `width` an index into `WIDTHS`; both are clamped when used.
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    Pen { colour: u8, width: u8, points: Vec<Point> },
    Highlighter { colour: u8, width: u8, points: Vec<Point> },
    Arrow { colour: u8, width: u8, from: Point, to: Point },
    Box { colour: u8, width: u8, a: Point, b: Point },
    Text { colour: u8, at: Point, text: String },
    Blur { a: Point, b: Point },
    Crop { a: Point, b: Point },
}

/// A whole-pixel rectangle inside a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// The rectangle between two corners, in whole pixels and inside a picture of `width` by `height`. Empty when nothing
/// of it is inside.
pub fn rect_of(a: Point, b: Point, width: i32, height: i32) -> Rect {
    let x0 = a.0.min(b.0).floor().clamp(0.0, f64::from(width));
    let y0 = a.1.min(b.1).floor().clamp(0.0, f64::from(height));
    let x1 = a.0.max(b.0).ceil().clamp(0.0, f64::from(width));
    let y1 = a.1.max(b.1).ceil().clamp(0.0, f64::from(height));
    Rect { x: x0 as i32, y: y0 as i32, w: (x1 - x0) as i32, h: (y1 - y0) as i32 }
}

/// Where the blocks of one side start and end: from `start`, `block` long, inside `0..most`. A side shorter than a block
/// is widened to one, and what is left over joins the last block: a sliver would keep its pixels nearly as they were.
fn blocks(start: i32, end: i32, block: i32, most: i32) -> Vec<(i32, i32)> {
    if end <= start {
        return Vec::new();
    }
    let end = end.max(start.saturating_add(block)).min(most);
    let start = start.min(end - block).max(0);
    let count = ((end - start) / block).max(1);
    (0..count).map(|i| (start + i * block, if i == count - 1 { end } else { start + (i + 1) * block })).collect()
}

/// Averages the pixels of `rect` in blocks of `block` pixels. `data` holds 4 bytes a pixel, rows `stride` bytes apart,
/// the picture being `width` by `height`. A buffer that does not fit that picture is left alone.
pub fn pixelate(data: &mut [u8], stride: usize, width: i32, height: i32, rect: Rect, block: i32) {
    let (Ok(width), Ok(height)) = (usize::try_from(width), usize::try_from(height)) else { return };
    if width == 0 || height == 0 || stride < width * 4 || data.len() < stride * height || block < 1 {
        return;
    }
    let (Ok(max_x), Ok(max_y)) = (i32::try_from(width), i32::try_from(height)) else { return };
    let x0 = rect.x.clamp(0, max_x);
    let y0 = rect.y.clamp(0, max_y);
    let x1 = rect.x.saturating_add(rect.w.max(0)).clamp(0, max_x);
    let y1 = rect.y.saturating_add(rect.h.max(0)).clamp(0, max_y);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    for (by, ey) in blocks(y0, y1, block, max_y) {
        for &(bx, ex) in &blocks(x0, x1, block, max_x) {
            let mut sums = [0u64; 4];
            for y in by..ey {
                for x in bx..ex {
                    let at = y as usize * stride + x as usize * 4;
                    for (c, sum) in sums.iter_mut().enumerate() {
                        *sum += u64::from(data[at + c]);
                    }
                }
            }
            let count = u64::try_from((ex - bx) * (ey - by)).unwrap_or(1).max(1);
            for y in by..ey {
                for x in bx..ex {
                    let at = y as usize * stride + x as usize * 4;
                    for (c, sum) in sums.iter().enumerate() {
                        data[at + c] = u8::try_from(sum / count).unwrap_or(u8::MAX);
                    }
                }
            }
        }
    }
}

/// The two barbs of an arrow's head at `to`, `size` long. Both lie behind the tip, on either side of the line.
pub fn arrow_head(from: Point, to: Point, size: f64) -> [Point; 2] {
    let angle = (to.1 - from.1).atan2(to.0 - from.0);
    let spread = 0.45_f64;
    [
        (to.0 - size * (angle - spread).cos(), to.1 - size * (angle - spread).sin()),
        (to.0 - size * (angle + spread).cos(), to.1 - size * (angle + spread).sin()),
    ]
}

/// The size a picture is drawn at in the window: within `most_w` by `most_h`, never larger than it is. Returns the
/// width, the height and the scale used.
pub fn fit(width: i32, height: i32, most_w: i32, most_h: i32) -> (i32, i32, f64) {
    if width <= 0 || height <= 0 || most_w <= 0 || most_h <= 0 || (width <= most_w && height <= most_h) {
        return (width.max(0), height.max(0), 1.0);
    }
    let scale = (f64::from(most_w) / f64::from(width)).min(f64::from(most_h) / f64::from(height));
    let w = (f64::from(width) * scale).round().max(1.0) as i32;
    let h = (f64::from(height) * scale).round().max(1.0) as i32;
    (w, h, scale)
}

/// Text from the person: control characters are dropped and the rest cut to `MOST_TEXT` characters.
pub fn tidy_text(raw: &str) -> String {
    raw.chars().filter(|c| !c.is_control()).take(MOST_TEXT).collect()
}

/// The marks of one picture, with undo and redo. Each change is one mark: undo takes the last one away, redo puts it
/// back, and a new mark drops what could be redone.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Markup {
    marks: Vec<Mark>,
    undone: Vec<Mark>,
}

impl Markup {
    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }

    /// Adds a mark. `false` when the picture has the most marks already.
    pub fn push(&mut self, mark: Mark) -> bool {
        if self.marks.len() >= MOST_MARKS {
            return false;
        }
        self.marks.push(mark);
        self.undone.clear();
        true
    }

    /// Adds a point to the stroke being drawn (the last mark, if it is a pen or highlighter stroke). `false` when it is
    /// not, or the stroke is full.
    pub fn extend(&mut self, point: Point) -> bool {
        match self.marks.last_mut() {
            Some(Mark::Pen { points, .. } | Mark::Highlighter { points, .. }) if points.len() < MOST_POINTS => {
                points.push(point);
                true
            }
            _ => false,
        }
    }

    /// Moves the last mark's end to `to` (a box, an arrow, a blur or a crop being dragged out).
    pub fn drag_last(&mut self, to: Point) -> bool {
        match self.marks.last_mut() {
            Some(Mark::Arrow { to: end, .. }) => *end = to,
            Some(Mark::Box { b, .. } | Mark::Blur { b, .. } | Mark::Crop { b, .. }) => *b = to,
            _ => return false,
        }
        true
    }

    /// Takes the last mark away for good when it covers nothing: a click with a drawing tool left no shape. A crop of a
    /// few pixels would cut the picture to a dot.
    pub fn drop_empty(&mut self) -> bool {
        let small = |a: &Point, b: &Point| (a.0 - b.0).abs() < LEAST || (a.1 - b.1).abs() < LEAST;
        let empty = match self.marks.last() {
            Some(Mark::Pen { points, .. } | Mark::Highlighter { points, .. }) => points.len() < 2,
            Some(Mark::Arrow { from, to, .. }) => (from.0 - to.0).hypot(from.1 - to.1) < LEAST,
            // a line-thin box is still a line the person drew
            Some(Mark::Box { a, b, .. }) => (a.0 - b.0).hypot(a.1 - b.1) < LEAST,
            Some(Mark::Blur { a, b }) => (a.0 - b.0).hypot(a.1 - b.1) < LEAST,
            Some(Mark::Crop { a, b }) => small(a, b),
            _ => false,
        };
        if empty {
            self.marks.pop();
        }
        empty
    }

    pub fn undo(&mut self) -> bool {
        match self.marks.pop() {
            Some(mark) => {
                self.undone.push(mark);
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.undone.pop() {
            Some(mark) => {
                self.marks.push(mark);
                true
            }
            None => false,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.marks.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// The crop the picture is saved with: the last crop mark, clamped to the picture. `None` when there is none, or it
    /// is empty.
    pub fn crop(&self, width: i32, height: i32) -> Option<Rect> {
        let (a, b) = self.marks.iter().rev().find_map(|m| match m {
            Mark::Crop { a, b } => Some((*a, *b)),
            _ => None,
        })?;
        let rect = rect_of(a, b, width, height);
        (rect.w > 0 && rect.h > 0).then_some(rect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: usize, height: usize, value: impl Fn(usize, usize) -> u8) -> Vec<u8> {
        let mut data = vec![0u8; width * height * 4];
        for y in 0..height {
            for x in 0..width {
                let at = (y * width + x) * 4;
                data[at..at + 4].copy_from_slice(&[value(x, y), value(x, y), value(x, y), 255]);
            }
        }
        data
    }

    #[test]
    fn a_rectangle_is_normalised_and_kept_inside_the_picture() {
        assert_eq!(rect_of((30.2, 40.0), (10.0, 5.0), 100, 100), Rect { x: 10, y: 5, w: 21, h: 35 });
        assert_eq!(rect_of((-20.0, -20.0), (50.0, 50.0), 40, 30), Rect { x: 0, y: 0, w: 40, h: 30 });
        assert_eq!(rect_of((200.0, 200.0), (300.0, 300.0), 100, 100), Rect { x: 100, y: 100, w: 0, h: 0 });
    }

    #[test]
    fn pixelate_averages_each_block_and_leaves_the_rest() {
        // a 4 by 2 picture, left half 0 and right half 100
        let mut data = picture(4, 2, |x, _| if x < 2 { 0 } else { 100 });
        pixelate(&mut data, 16, 4, 2, Rect { x: 0, y: 0, w: 4, h: 2 }, 2);
        // block of x 0..2 stays 0, block of x 2..4 is 100
        assert_eq!(&data[0..4], &[0, 0, 0, 255]);
        assert_eq!(&data[8..12], &[100, 100, 100, 255]);
    }

    #[test]
    fn pixelate_mixes_the_pixels_of_one_block() {
        // one block of 2 by 2 with values 0, 40, 80, 120 gives 60 for every pixel
        let mut data = picture(2, 2, |x, y| (x + 2 * y) as u8 * 40);
        pixelate(&mut data, 8, 2, 2, Rect { x: 0, y: 0, w: 2, h: 2 }, 2);
        for pixel in data.chunks(4) {
            assert_eq!(pixel[0], 60);
        }
    }

    #[test]
    fn pixelate_keeps_to_its_rectangle_and_the_buffer() {
        let mut data = picture(4, 4, |x, y| (x * 10 + y) as u8);
        let before = data.clone();
        // only the top-left pixel is changed, a block of 1
        pixelate(&mut data, 16, 4, 4, Rect { x: 0, y: 0, w: 1, h: 1 }, 1);
        assert_eq!(data[..4], before[..4]);
        assert_eq!(data[4..], before[4..]);
        // a buffer too short or a stride too narrow is not touched
        let mut short = picture(4, 4, |x, _| (x * 50) as u8);
        let kept = short.clone();
        pixelate(&mut short[..10], 16, 4, 4, Rect { x: 0, y: 0, w: 4, h: 4 }, 2);
        assert_eq!(short, kept);
        let mut narrow = picture(4, 4, |_, _| 9);
        pixelate(&mut narrow, 8, 4, 4, Rect { x: 0, y: 0, w: 4, h: 4 }, 2);
        assert!(narrow.iter().all(|v| *v == 9 || *v == 255));
    }

    #[test]
    fn a_rectangle_off_the_picture_changes_nothing() {
        let mut data = picture(4, 4, |_, _| 7);
        let before = data.clone();
        pixelate(&mut data, 16, 4, 4, Rect { x: 9, y: 9, w: 5, h: 5 }, 2);
        assert_eq!(data, before);
    }

    #[test]
    fn the_arrow_head_lies_behind_the_tip() {
        let [left, right] = arrow_head((0.0, 0.0), (100.0, 0.0), 10.0);
        assert!(left.0 < 100.0 && right.0 < 100.0);
        assert!(left.1 * right.1 < 0.0, "one barb on each side of the line");
        assert!(((100.0 - left.0).hypot(left.1) - 10.0).abs() < 1e-9);
    }

    #[test]
    fn a_large_picture_is_drawn_smaller_and_a_small_one_as_it_is() {
        assert_eq!(fit(4000, 2000, 1000, 1000), (1000, 500, 0.25));
        assert_eq!(fit(800, 600, 1000, 1000), (800, 600, 1.0));
        assert_eq!(fit(1000, 2000, 1000, 500), (250, 500, 0.25), "a tall picture fits the screen's height");
        assert_eq!(fit(0, 0, 1000, 1000), (0, 0, 1.0));
    }

    #[test]
    fn a_blur_leaves_no_sliver_of_the_picture_as_it_was() {
        // 13 by 13 with blocks of 12: the last row and column join the one block, the corner pixel is averaged too
        let mut data = picture(16, 16, |x, y| (x * 7 + y * 3) as u8);
        pixelate(&mut data, 64, 16, 16, Rect { x: 0, y: 0, w: 13, h: 13 }, 12);
        assert_eq!(data[(12 * 16 + 12) * 4], data[0]);
        // a thin drag is widened to a whole block: two rows of one column are equal, and so are columns beside them
        let mut thin = picture(16, 16, |x, y| (x * 7 + y * 3) as u8);
        pixelate(&mut thin, 64, 16, 16, Rect { x: 2, y: 2, w: 10, h: 1 }, 4);
        assert_eq!(thin[(2 * 16 + 2) * 4], thin[(5 * 16 + 5) * 4]);
        // at the far edge the block is moved inside the picture
        let mut edge = picture(16, 16, |x, _| (x * 16) as u8);
        pixelate(&mut edge, 64, 16, 16, Rect { x: 15, y: 15, w: 1, h: 1 }, 4);
        assert_eq!(edge[(15 * 16 + 15) * 4], edge[(12 * 16 + 12) * 4]);
    }

    #[test]
    fn a_large_picture_gets_larger_blocks() {
        assert_eq!(block_for(1280, 800), 12);
        assert_eq!(block_for(3840, 2160), 38);
    }

    #[test]
    fn a_click_leaves_no_mark_and_no_crop_to_a_dot() {
        let mut markup = Markup::default();
        for mark in [
            Mark::Pen { colour: 0, width: 0, points: vec![(5.0, 5.0)] },
            Mark::Box { colour: 0, width: 0, a: (5.0, 5.0), b: (5.0, 5.0) },
            Mark::Arrow { colour: 0, width: 0, from: (5.0, 5.0), to: (6.0, 5.0) },
            Mark::Blur { a: (5.0, 5.0), b: (5.0, 5.0) },
            Mark::Crop { a: (5.1, 5.1), b: (5.1, 5.1) },
            Mark::Crop { a: (0.0, 0.0), b: (300.0, 1.0) },
        ] {
            markup.push(mark);
            assert!(markup.drop_empty());
            assert!(markup.marks().is_empty() && !markup.can_redo());
        }
        markup.push(Mark::Box { colour: 0, width: 0, a: (0.0, 0.0), b: (40.0, 1.0) });
        assert!(!markup.drop_empty());
    }

    #[test]
    fn text_loses_control_characters_and_its_length_is_capped() {
        assert_eq!(tidy_text("a\nb\u{7}c"), "abc");
        assert_eq!(tidy_text(&"x".repeat(500)).chars().count(), MOST_TEXT);
    }

    #[test]
    fn undo_and_redo_go_one_mark_at_a_time() {
        let mut markup = Markup::default();
        assert!(!markup.can_undo() && !markup.can_redo());
        markup.push(Mark::Box { colour: 0, width: 1, a: (0.0, 0.0), b: (5.0, 5.0) });
        markup.push(Mark::Blur { a: (1.0, 1.0), b: (3.0, 3.0) });
        assert!(markup.undo());
        assert_eq!(markup.marks().len(), 1);
        assert!(markup.redo());
        assert_eq!(markup.marks().len(), 2);
        assert!(markup.undo());
        assert!(markup.undo());
        assert!(!markup.undo());
        // a new mark drops what could be redone
        markup.push(Mark::Crop { a: (0.0, 0.0), b: (2.0, 2.0) });
        assert!(!markup.can_redo());
    }

    #[test]
    fn strokes_grow_and_stop_at_their_limit() {
        let mut markup = Markup::default();
        assert!(!markup.extend((1.0, 1.0)), "nothing to draw on");
        markup.push(Mark::Pen { colour: 0, width: 0, points: vec![(0.0, 0.0)] });
        assert!(markup.extend((1.0, 2.0)));
        let Some(Mark::Pen { points, .. }) = markup.marks().last() else { panic!("a pen stroke") };
        assert_eq!(points.len(), 2);
        let full = Mark::Highlighter { colour: 0, width: 0, points: vec![(0.0, 0.0); MOST_POINTS] };
        markup.push(full);
        assert!(!markup.extend((1.0, 1.0)));
    }

    #[test]
    fn the_picture_keeps_no_more_marks_than_its_limit() {
        let mut markup = Markup::default();
        for _ in 0..MOST_MARKS {
            assert!(markup.push(Mark::Blur { a: (0.0, 0.0), b: (1.0, 1.0) }));
        }
        assert!(!markup.push(Mark::Blur { a: (0.0, 0.0), b: (1.0, 1.0) }));
    }

    #[test]
    fn the_last_crop_is_the_one_saved_and_it_is_kept_inside() {
        let mut markup = Markup::default();
        assert_eq!(markup.crop(100, 100), None);
        markup.push(Mark::Crop { a: (10.0, 10.0), b: (60.0, 60.0) });
        markup.push(Mark::Crop { a: (-5.0, 0.0), b: (30.0, 20.0) });
        assert_eq!(markup.crop(100, 100), Some(Rect { x: 0, y: 0, w: 30, h: 20 }));
        markup.push(Mark::Crop { a: (150.0, 150.0), b: (160.0, 160.0) });
        assert_eq!(markup.crop(100, 100), None, "a crop off the picture is no crop");
    }

    #[test]
    fn a_dragged_box_follows_the_pointer() {
        let mut markup = Markup::default();
        assert!(!markup.drag_last((5.0, 5.0)));
        markup.push(Mark::Box { colour: 1, width: 1, a: (0.0, 0.0), b: (0.0, 0.0) });
        assert!(markup.drag_last((7.0, 8.0)));
        assert_eq!(markup.marks()[0], Mark::Box { colour: 1, width: 1, a: (0.0, 0.0), b: (7.0, 8.0) });
    }
}
