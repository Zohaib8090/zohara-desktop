//! The picture of the lock screen: time, date, name, the password field and one line about what is going on.

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};

use crate::entry::Status;

const WEEKDAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
/// Tried in this order.
const FONTS: [&str; 6] = [
    "/usr/share/fonts/inter/InterVariable.ttf",
    "/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/gnu-free/FreeSans.otf",
];
/// More dots than this are not drawn.
const MOST_DOTS: usize = 28;

pub struct Show<'a> {
    pub time: Option<(u8, u8)>,
    /// Weekday (0 is Sunday), day, month (1 to 12).
    pub date: Option<(u8, u8, u8)>,
    pub name: &'a str,
    pub characters: usize,
    pub status: &'a Status,
    pub caps_lock: bool,
}

pub fn load_font() -> Option<FontVec> {
    FONTS.iter().find_map(|path| std::fs::read(path).ok().and_then(|bytes| FontVec::try_from_vec(bytes).ok()))
}

/// A picture being drawn: 32-bit pixels, blue first, as shared memory wants them.
struct Canvas<'a> {
    pixels: &'a mut [u8],
    width: i32,
    height: i32,
}

type Colour = [u8; 3];
const WHITE: Colour = [255, 255, 255];
const SOFT: Colour = [178, 188, 208];
const WARN: Colour = [255, 150, 140];
const ACCENT: Colour = [90, 214, 214];

impl Canvas<'_> {
    fn blend(&mut self, x: i32, y: i32, colour: Colour, alpha: f32) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height || alpha <= 0.0 {
            return;
        }
        let at = (y as usize * self.width as usize + x as usize) * 4;
        let Some(pixel) = self.pixels.get_mut(at..at + 4) else { return };
        let a = alpha.min(1.0);
        for (i, c) in [colour[2], colour[1], colour[0]].into_iter().enumerate() {
            pixel[i] = (f32::from(pixel[i]) * (1.0 - a) + f32::from(c) * a).round() as u8;
        }
        pixel[3] = 255;
    }

    /// A deep blue falling to near black.
    fn background(&mut self) {
        let (top, bottom): (Colour, Colour) = ([26, 34, 58], [8, 10, 16]);
        for (y, row) in self.pixels.chunks_exact_mut(self.width.max(1) as usize * 4).enumerate() {
            let t = y as f32 / self.height.max(1) as f32;
            let mix = |a: u8, b: u8| (f32::from(a) * (1.0 - t) + f32::from(b) * t).round() as u8;
            let pixel = [mix(top[2], bottom[2]), mix(top[1], bottom[1]), mix(top[0], bottom[0]), 255];
            row.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&pixel));
        }
    }

    /// A rectangle with round ends, softened at its edge.
    fn rounded(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, colour: Colour, alpha: f32) {
        let radius = radius.min(w / 2.0).min(h / 2.0);
        for py in y.floor() as i32..(y + h).ceil() as i32 {
            for px in x.floor() as i32..(x + w).ceil() as i32 {
                let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
                // distance outside the rectangle shrunk by the radius
                let dx = (x + radius - cx).max(cx - (x + w - radius)).max(0.0);
                let dy = (y + radius - cy).max(cy - (y + h - radius)).max(0.0);
                let outside = (dx * dx + dy * dy).sqrt() - radius;
                self.blend(px, py, colour, alpha * (0.5 - outside).clamp(0.0, 1.0));
            }
        }
    }

    /// One line of text, centred on `middle`, with its baseline at `baseline`.
    fn text(&mut self, font: &FontVec, text: &str, size: f32, middle: f32, baseline: f32, colour: Colour) {
        let scaled = font.as_scaled(PxScale::from(size));
        let mut width = 0.0;
        let mut last = None;
        for c in text.chars() {
            let id = font.glyph_id(c);
            width += last.map_or(0.0, |l| scaled.kern(l, id)) + scaled.h_advance(id);
            last = Some(id);
        }
        // too wide: begin at the left edge
        let mut x = (middle - width / 2.0).max(4.0);
        let mut last = None;
        for c in text.chars() {
            let id = font.glyph_id(c);
            x += last.map_or(0.0, |l| scaled.kern(l, id));
            let glyph = id.with_scale_and_position(PxScale::from(size), point(x, baseline));
            x += scaled.h_advance(id);
            last = Some(id);
            if x > self.width as f32 + size {
                break;
            }
            if let Some(outline) = font.outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                outline.draw(|gx, gy, coverage| {
                    self.blend(bounds.min.x as i32 + gx as i32, bounds.min.y as i32 + gy as i32, colour, coverage);
                });
            }
        }
    }
}

/// Draws the screen into `pixels` (`width` by `height`), with everything `scale` times its usual size.
pub fn screen(pixels: &mut [u8], width: i32, height: i32, scale: f32, font: Option<&FontVec>, show: &Show<'_>) {
    if width <= 0 || height <= 0 || pixels.len() < width as usize * height as usize * 4 {
        return;
    }
    let mut canvas = Canvas { pixels, width, height };
    canvas.background();
    let middle = width as f32 / 2.0;
    // the block from the clock to the status line is about 430 high; smaller screens shrink it
    let s = scale.min(height as f32 / 480.0).min(width as f32 / 420.0).max(0.2);
    let top = (height as f32 - 430.0 * s) / 2.0;

    let field = (middle - 170.0 * s, top + 290.0 * s, 340.0 * s, 52.0 * s);
    let edge = match show.status {
        Status::Refused(_) => WARN,
        Status::Checking | Status::Unlocking => ACCENT,
        Status::Ready => SOFT,
    };
    canvas.rounded(field.0 - 2.0 * s, field.1 - 2.0 * s, field.2 + 4.0 * s, field.3 + 4.0 * s, 28.0 * s, edge, 0.55);
    canvas.rounded(field.0, field.1, field.2, field.3, 26.0 * s, [18, 22, 36], 1.0);
    let dots = show.characters.min(MOST_DOTS);
    let step = (11.0 * s).min((field.2 - 40.0 * s) / MOST_DOTS as f32);
    let from = middle - step * dots as f32 / 2.0;
    for i in 0..dots {
        let d = 8.0 * s;
        canvas.rounded(from + i as f32 * step + (step - d) / 2.0, field.1 + (field.3 - d) / 2.0, d, d, d / 2.0, WHITE, 1.0);
    }

    let Some(font) = font else { return };
    if let Some((hour, minute)) = show.time {
        canvas.text(font, &format!("{hour:02}:{minute:02}"), 112.0 * s, middle, top + 100.0 * s, WHITE);
    }
    if let Some((weekday, day, month)) = show.date {
        let weekday = WEEKDAYS.get(usize::from(weekday)).copied().unwrap_or("");
        let month = MONTHS.get(usize::from(month).wrapping_sub(1)).copied().unwrap_or("");
        canvas.text(font, &format!("{weekday}, {day} {month}"), 24.0 * s, middle, top + 146.0 * s, SOFT);
    }
    canvas.text(font, show.name, 28.0 * s, middle, top + 250.0 * s, WHITE);
    if show.characters == 0 {
        let hint = match show.status {
            Status::Checking => "Checking…",
            Status::Unlocking => "Unlocking…",
            _ => "Password",
        };
        canvas.text(font, hint, 18.0 * s, middle, field.1 + field.3 / 2.0 + 6.0 * s, SOFT);
    }
    if let Status::Refused(why) = show.status {
        canvas.text(font, why, 18.0 * s, middle, top + 382.0 * s, WARN);
    }
    if show.caps_lock {
        canvas.text(font, "Caps Lock is on", 18.0 * s, middle, top + 412.0 * s, ACCENT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(status: &Status, characters: usize) -> Show<'_> {
        Show { time: Some((9, 5)), date: Some((2, 1, 12)), name: "A very long name indeed ".repeat(20).leak(), characters, status, caps_lock: true }
    }

    #[test]
    fn any_size_draws_without_going_outside() {
        let font = load_font();
        for (w, h) in [(1, 1), (7, 900), (900, 7), (320, 200), (1280, 800), (3840, 2160)] {
            let mut pixels = vec![0u8; w * h * 4];
            for status in [Status::Ready, Status::Checking, Status::Refused("no ".repeat(100))] {
                screen(&mut pixels, w as i32, h as i32, 2.0, font.as_ref(), &show(&status, 600));
            }
            assert!(pixels.chunks_exact(4).all(|p| p[3] == 255), "{w}x{h} left a see-through pixel");
        }
        // a buffer that is too small is left alone
        let mut small = vec![0u8; 10];
        screen(&mut small, 100, 100, 1.0, None, &show(&Status::Ready, 1));
        assert!(small.iter().all(|b| *b == 0));
    }

    #[test]
    fn the_dots_show_how_much_was_typed() {
        let draw = |n| {
            let mut pixels = vec![0u8; 1280 * 800 * 4];
            screen(&mut pixels, 1280, 800, 1.0, None, &show(&Status::Ready, n));
            pixels.chunks_exact(4).filter(|p| p[0] == 255 && p[1] == 255 && p[2] == 255).count()
        };
        assert_eq!(draw(0), 0);
        assert!(draw(1) > 0 && draw(5) > draw(1));
        assert_eq!(draw(MOST_DOTS), draw(500));
    }
}
