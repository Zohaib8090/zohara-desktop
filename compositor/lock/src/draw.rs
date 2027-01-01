//! The picture of the lock screen: the background, time, date, name, the password field, a line about what is going on,
//! the corner with the network, battery and keyboard layout, and the buttons.

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};

use crate::osk::Hold;

use crate::{
    entry::Status,
    keys::Act,
    background::FACE,
    layout::{Layout, MOST_DOTS, NOTES, Place, Rect, Target, dot_row},
    media::{Control, Playing},
};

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

pub struct Show<'a> {
    pub time: Option<(u8, u8)>,
    /// Weekday (0 is Sunday), day, month (1 to 12).
    pub date: Option<(u8, u8, u8)>,
    pub name: &'a str,
    /// The person's picture, `FACE` by `FACE` pixels, blue first; else their first letter is shown.
    pub face: Option<&'a [u8]>,
    pub characters: usize,
    /// The characters typed, while the eye holds them open (only when the eye is offered); borrowed, never copied.
    pub revealed: Option<&'a str>,
    pub status: &'a Status,
    /// The account has no password: the field says how to go on.
    pub no_password: bool,
    pub caps_lock: bool,
    /// Where everything is (`layout`).
    pub layout: &'a Layout,
    /// What a key says on its face.
    pub label: &'a dyn Fn(Act) -> String,
    /// Shift is held: the Shift key shows it.
    pub shift: Hold,
    pub altgr: bool,
    /// The line about notifications that came in while locked; None when there are none to say.
    pub notes: Option<&'a str>,
    /// The power menu's question, when it asks, and what its confirming button says.
    pub question: Option<&'a str>,
    pub confirm: &'a str,
    /// The softened wallpaper, already of the picture's own size; None for the plain background.
    pub background: Option<&'a [u8]>,
    /// How far the password field stands to the side just now (the shake of a wrong password).
    pub shake: f32,
    /// The corner's line: network and battery, and the layout when it has no button.
    pub corner: &'a str,
    /// The name on the layout button.
    pub layout_name: &'a str,
    pub message: &'a str,
    pub playing: Option<&'a Playing>,
}

/// The shake of a wrong password lasts this long.
pub const SHAKE: f32 = 0.42;

/// Where the field stands `seconds` after a wrong password, in units: to and fro, ever less.
pub fn shake(seconds: f32) -> f32 {
    if !(0.0..SHAKE).contains(&seconds) {
        return 0.0;
    }
    (seconds / 0.07 * std::f32::consts::TAU / 2.0).sin() * 14.0 * (1.0 - seconds / SHAKE)
}

fn width_of(font: &FontVec, text: &str, size: f32) -> f32 {
    let scaled = font.as_scaled(PxScale::from(size));
    let mut width = 0.0;
    let mut last = None;
    for c in text.chars() {
        let id = font.glyph_id(c);
        width += last.map_or(0.0, |l| scaled.kern(l, id)) + scaled.h_advance(id);
        last = Some(id);
    }
    width
}

/// `text` as it is if it fits in `most` pixels, else cut with "…" at its end.
fn fitted(font: &FontVec, text: &str, size: f32, most: f32) -> String {
    if width_of(font, text, size) <= most {
        return text.to_owned();
    }
    let scaled = font.as_scaled(PxScale::from(size));
    let mut room = most - width_of(font, "…", size);
    let mut cut: String = text
        .chars()
        .take_while(|c| {
            room -= scaled.h_advance(font.glyph_id(*c));
            room >= 0.0
        })
        .collect();
    cut.push('…');
    cut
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

    /// A round spot.
    fn disc(&mut self, (x, y): (f32, f32), r: f32, colour: Colour, alpha: f32) {
        self.rounded(x - r, y - r, r * 2.0, r * 2.0, r, colour, alpha);
    }

    /// Every pixel near `(x0, y0)`..`(x1, y1)` gets the colour as far as `distance` from the shape says.
    fn shape(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), colour: Colour, distance: impl Fn(f32, f32) -> f32) {
        for py in y0.floor() as i32..y1.ceil() as i32 {
            for px in x0.floor() as i32..x1.ceil() as i32 {
                self.blend(px, py, colour, (0.5 - distance(px as f32 + 0.5, py as f32 + 0.5)).clamp(0.0, 1.0));
            }
        }
    }

    /// A line with round ends.
    fn stroke(&mut self, a: (f32, f32), b: (f32, f32), width: f32, colour: Colour) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = (dx * dx + dy * dy).max(0.0001);
        let half = width / 2.0;
        let around = (a.0.min(b.0) - half, a.1.min(b.1) - half, a.0.max(b.0) + half + 1.0, a.1.max(b.1) + half + 1.0);
        self.shape(around, colour, |x, y| {
            let t = (((x - a.0) * dx + (y - a.1) * dy) / length).clamp(0.0, 1.0);
            ((x - a.0 - t * dx).powi(2) + (y - a.1 - t * dy).powi(2)).sqrt() - half
        });
    }

    /// A filled triangle, whichever way round its corners are given.
    fn triangle(&mut self, corners: [(f32, f32); 3], colour: Colour) {
        let [a, b, c] = corners;
        let turn = if (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0) >= 0.0 { 1.0 } else { -1.0 };
        let around = (
            a.0.min(b.0).min(c.0),
            a.1.min(b.1).min(c.1),
            a.0.max(b.0).max(c.0) + 1.0,
            a.1.max(b.1).max(c.1) + 1.0,
        );
        self.shape(around, colour, |x, y| {
            [(a, b), (b, c), (c, a)]
                .iter()
                .map(|(p, q)| {
                    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
                    -turn * (dx * (y - p.1) - dy * (x - p.0)) / (dx * dx + dy * dy).max(0.0001).sqrt()
                })
                .fold(f32::MIN, f32::max)
        });
    }

    /// The person: their picture cut round, or the first letter of their name.
    fn person(&mut self, font: &FontVec, middle: (f32, f32), r: f32, face: Option<&[u8]>, name: &str) {
        self.disc(middle, r + 2.0, WHITE, 0.35);
        if let Some(face) = face.filter(|f| f.len() == FACE * FACE * 4) {
            for py in (middle.1 - r).floor() as i32..(middle.1 + r).ceil() as i32 {
                for px in (middle.0 - r).floor() as i32..(middle.0 + r).ceil() as i32 {
                    let (dx, dy) = (px as f32 + 0.5 - middle.0, py as f32 + 0.5 - middle.1);
                    let cover = (0.5 - ((dx * dx + dy * dy).sqrt() - r)).clamp(0.0, 1.0);
                    let at = |d: f32| (((d / r + 1.0) / 2.0 * FACE as f32) as usize).min(FACE - 1);
                    let p = &face[(at(dy) * FACE + at(dx)) * 4..];
                    self.blend(px, py, [p[2], p[1], p[0]], cover);
                }
            }
            return;
        }
        self.disc(middle, r, [44, 54, 84], 1.0);
        let letter: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
        self.text(font, &letter, r, middle.0, middle.1 + r * 0.35, WHITE);
    }

    /// The shape of an eye: what two circles, one above and one below, have in common. `half_w` and `half_h` are its half
    /// width and half height around `middle`.
    fn almond(&mut self, middle: (f32, f32), half_w: f32, half_h: f32, colour: Colour) {
        if half_h <= 0.0 {
            return;
        }
        let radius = (half_w * half_w + half_h * half_h) / (2.0 * half_h);
        let off = radius - half_h;
        for py in (middle.1 - half_h).floor() as i32..(middle.1 + half_h).ceil() as i32 {
            for px in (middle.0 - half_w).floor() as i32..(middle.0 + half_w).ceil() as i32 {
                let (dx, dy) = (px as f32 + 0.5 - middle.0, py as f32 + 0.5 - middle.1);
                // the circle farther from this point decides
                let outside = (dx * dx + (dy.abs() + off) * (dy.abs() + off)).sqrt() - radius;
                self.blend(px, py, colour, (0.5 - outside).clamp(0.0, 1.0));
            }
        }
    }

    /// One line in its place, cut to the place's width.
    fn placed(&mut self, font: &FontVec, place: Place, text: &str, size: f32, colour: Colour) {
        let text = fitted(font, text, size, place.width);
        self.text(font, &text, size, place.middle, place.baseline, colour);
    }

    /// A label centred in a rectangle.
    fn labelled(&mut self, font: &FontVec, rect: &Rect, text: &str, size: f32, colour: Colour) {
        self.text(font, text, size, rect.x + rect.w / 2.0, rect.y + rect.h / 2.0 + size * 0.35, colour);
    }

    /// One line of text, centred on `middle`, with its baseline at `baseline`.
    fn text(&mut self, font: &FontVec, text: &str, size: f32, middle: f32, baseline: f32, colour: Colour) {
        let scaled = font.as_scaled(PxScale::from(size));
        let width = width_of(font, text, size);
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
pub fn screen(pixels: &mut [u8], width: i32, height: i32, font: Option<&FontVec>, show: &Show<'_>) {
    if width <= 0 || height <= 0 || pixels.len() < width as usize * height as usize * 4 {
        return;
    }
    let mut canvas = Canvas { pixels, width, height };
    match show.background.filter(|b| b.len() == width as usize * height as usize * 4) {
        Some(background) => canvas.pixels[..background.len()].copy_from_slice(background),
        None => canvas.background(),
    }
    let layout = show.layout;
    let s = layout.s;

    if let Some(band) = layout.band {
        canvas.rounded(band.x, band.y, band.w, band.h, 18.0 * s, [14, 18, 30], 0.9);
    }
    // the field, its dots and its hint stand to the side together while it shakes
    let field = Rect { x: layout.field.x + show.shake, ..layout.field };
    field_and_dots(&mut canvas, font, &field, s, show);
    for (act, rect) in &layout.keys {
        let fill = match act {
            Act::Shift if show.shift != Hold::Off => ACCENT,
            Act::AltGr if show.altgr => ACCENT,
            _ => [34, 42, 66],
        };
        canvas.rounded(rect.x, rect.y, rect.w, rect.h, 10.0 * s, fill, 1.0);
    }

    let Some(font) = font else { return };
    for (act, rect) in &layout.keys {
        let text = (show.label)(*act);
        canvas.text(font, &text, 22.0 * s, rect.x + rect.w / 2.0, rect.y + rect.h / 2.0 + 8.0 * s, WHITE);
    }
    words(&mut canvas, font, &field, show);
    buttons(&mut canvas, font, show);
    // over everything else
    power_panel(&mut canvas, font, show);
}

fn field_and_dots(canvas: &mut Canvas<'_>, font: Option<&FontVec>, field: &Rect, s: f32, show: &Show<'_>) {
    let edge = match show.status {
        Status::Refused(_) => WARN,
        Status::Checking | Status::Unlocking => ACCENT,
        Status::Ready => SOFT,
    };
    canvas.rounded(field.x - 1.5 * s, field.y - 1.5 * s, field.w + 3.0 * s, field.h + 3.0 * s, field.h, edge, 0.45);
    canvas.rounded(field.x, field.y, field.w, field.h, field.h, [18, 22, 36], 0.82);
    // the eye moves with the field when it shakes
    let eye = show.layout.eye.map(|e| Rect { x: e.x + field.x - show.layout.field.x, ..e });
    match (show.revealed, font, eye) {
        // the characters, the last ones that fit left of the eye: the text is a part of the password, never a copy
        (Some(text), Some(font), Some(eye)) => {
            let (left, right) = (field.x + 20.0 * s, eye.x - 8.0 * s);
            let size = 22.0 * s;
            let shown = last_that_fits(text, |part| width_of(font, part, size) <= right - left);
            // in the field's middle, where the dots are, moved left only as far as a long one needs to stay clear of the eye
            let at = (field.x + field.w / 2.0).min(right - width_of(font, shown, size) / 2.0);
            canvas.text(font, shown, size, at, field.y + field.h / 2.0 + 8.0 * s, WHITE);
        }
        _ => {
            let dots = show.characters.min(MOST_DOTS);
            let (from, step) = dot_row(*field, s, dots, show.layout.eye);
            for i in 0..dots {
                // smaller where a long row is drawn closer, so that the dots stay apart
                let d = (8.0 * s).min(step * 0.8);
                canvas.rounded(from + i as f32 * step + (step - d) / 2.0, field.y + (field.h - d) / 2.0, d, d, d / 2.0, WHITE, 1.0);
            }
        }
    }
    if let Some(eye) = eye {
        eye_icon(canvas, &eye, show.revealed.is_some());
    }
}

/// The eye: an almond with pointed corners, its iris and pupil, lit while the characters show.
fn eye_icon(canvas: &mut Canvas<'_>, eye: &Rect, shown: bool) {
    let side = eye.w;
    let almond = if shown { ACCENT } else { SOFT };
    let middle = (eye.x + side / 2.0, eye.y + side / 2.0);
    canvas.almond(middle, side * 0.42, side * 0.25, almond);
    let mut disc = |r: f32, colour| canvas.rounded(middle.0 - r, middle.1 - r, r * 2.0, r * 2.0, r, colour, 1.0);
    disc(side * 0.16, [18, 22, 36]);
    disc(side * 0.07, almond);
}

/// The longest end of `text` for which `fits` holds, borrowed from `text`.
fn last_that_fits<'t>(text: &'t str, fits: impl Fn(&str) -> bool) -> &'t str {
    text.char_indices().map(|(i, _)| &text[i..]).find(|part| fits(part)).unwrap_or("")
}

/// The lines of text: clock, date, name, what is going on, notes, the person's own line and the corner.
fn words(canvas: &mut Canvas<'_>, font: &FontVec, field: &Rect, show: &Show<'_>) {
    let layout = show.layout;
    let (s, middle, top) = (layout.s, layout.middle, layout.top);
    let wide = canvas.width as f32 - 32.0 * s;
    let line = |baseline: f32| Place { middle, baseline: top + baseline * s, width: wide };
    if let Some((hour, minute)) = show.time {
        canvas.text(font, &format!("{hour:02}:{minute:02}"), 132.0 * s, middle, top + 108.0 * s, WHITE);
    }
    if let Some((weekday, day, month)) = show.date {
        let weekday = WEEKDAYS.get(usize::from(weekday)).copied().unwrap_or("");
        let month = MONTHS.get(usize::from(month).wrapping_sub(1)).copied().unwrap_or("");
        canvas.text(font, &format!("{weekday}, {day} {month}"), 24.0 * s, middle, top + 146.0 * s, SOFT);
    }
    canvas.person(font, (middle, top + 200.0 * s), 34.0 * s, show.face, show.name);
    canvas.placed(font, line(266.0), show.name, 22.0 * s, WHITE);
    if show.characters == 0 {
        let hint = match show.status {
            Status::Checking => "Checking…",
            Status::Unlocking => "Unlocking…",
            _ if show.no_password => "Press Enter or tap here",
            _ => "Password",
        };
        canvas.text(font, hint, 18.0 * s, field.x + field.w / 2.0, field.y + field.h / 2.0 + 6.0 * s, SOFT);
    }
    if let Status::Refused(why) = show.status {
        canvas.text(font, why, 18.0 * s, middle, top + 382.0 * s, WARN);
    }
    if show.caps_lock {
        canvas.text(font, "Caps Lock is on", 18.0 * s, middle, top + 412.0 * s, ACCENT);
    }
    if let Some(notes) = show.notes {
        canvas.placed(font, line(NOTES), notes, 18.0 * s, SOFT);
    }
    if let Some(place) = layout.message {
        canvas.placed(font, place, show.message, 18.0 * s, WHITE);
    }
    if let (Some(place), Some(playing)) = (layout.title, show.playing) {
        canvas.placed(font, place, &playing.title, 18.0 * s, SOFT);
    }
    let (right, baseline) = layout.corner;
    let corner = fitted(font, show.corner, 16.0 * s, right - 8.0 * s);
    canvas.text(font, &corner, 16.0 * s, right - width_of(font, &corner, 16.0 * s) / 2.0, baseline, SOFT);
}

/// A button of the power menu.
fn button(canvas: &mut Canvas<'_>, font: &FontVec, rect: &Rect, text: &str, s: f32) {
    canvas.rounded(rect.x, rect.y, rect.w, rect.h, 14.0 * s, [44, 54, 84], 1.0);
    let text = fitted(font, text, 18.0 * s, rect.w - 8.0 * s);
    canvas.labelled(font, rect, &text, 18.0 * s, WHITE);
}

/// The pane of frosted glass behind a corner button, with round ends.
fn glass(canvas: &mut Canvas<'_>, rect: &Rect) {
    canvas.rounded(rect.x, rect.y, rect.w, rect.h, rect.h, WHITE, 0.16);
}

fn middle_of(rect: &Rect) -> (f32, f32) {
    (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)
}

/// A small keyboard: its frame, two rows of keys and the space bar.
fn keyboard_icon(canvas: &mut Canvas<'_>, (x, y): (f32, f32), s: f32) {
    let at = |dx: f32, dy: f32| (x + dx * s, y + dy * s);
    for (a, b) in [((-12.0, -8.0), (12.0, -8.0)), ((12.0, -8.0), (12.0, 8.0)), ((12.0, 8.0), (-12.0, 8.0)), ((-12.0, 8.0), (-12.0, -8.0))] {
        canvas.stroke(at(a.0, a.1), at(b.0, b.1), 1.8 * s, WHITE);
    }
    for column in [-7.0, -2.5, 2.5, 7.0] {
        canvas.disc(at(column, -3.5), 1.3 * s, WHITE, 1.0);
        canvas.disc(at(column, 0.5), 1.3 * s, WHITE, 1.0);
    }
    canvas.stroke(at(-5.0, 4.5), at(5.0, 4.5), 2.0 * s, WHITE);
}

/// The power sign: a ring open at the top and a stroke through the opening.
fn power_icon(canvas: &mut Canvas<'_>, (x, y): (f32, f32), s: f32) {
    let (r, half) = (9.5 * s, 1.2 * s);
    canvas.shape((x - r - half, y - r - half, x + r + half + 1.0, y + r + half + 1.0), WHITE, |px, py| {
        let (dx, dy) = (px - x, py - y);
        // the opening: about forty degrees to each side of straight up
        if dy < 0.0 && dx.abs() < -dy * 0.75 {
            return 1.0;
        }
        ((dx * dx + dy * dy).sqrt() - r).abs() - half
    });
    canvas.stroke((x, y - 11.0 * s), (x, y - 1.5 * s), 2.4 * s, WHITE);
}

/// Two people: heads and shoulders, one a little behind the other.
fn people_icon(canvas: &mut Canvas<'_>, (x, y): (f32, f32), s: f32) {
    let at = |dx: f32, dy: f32| (x + dx * s, y + dy * s);
    for (dx, size, alpha) in [(5.5, 0.85, 0.6), (-3.5, 1.0, 1.0)] {
        canvas.disc(at(dx, -5.0 * size), 4.2 * size * s, WHITE, alpha);
        let (cx, cy, r) = (x + dx * s, y + 9.0 * s, 7.8 * size * s);
        canvas.shape((cx - r, cy - r, cx + r + 1.0, cy + 1.0), WHITE, |px, py| {
            if py > cy { 1.0 } else { ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r }
        });
    }
}

/// Previous, play or pause, and next. The middle one is a white spot with a dark sign.
fn media_icon(canvas: &mut Canvas<'_>, rect: &Rect, control: Control, playing: bool, s: f32) {
    let (x, y) = middle_of(rect);
    let at = |dx: f32, dy: f32| (x + dx * s, y + dy * s);
    let dark = [18, 22, 36];
    match control {
        Control::Previous | Control::Next => {
            let way = if control == Control::Next { 1.0 } else { -1.0 };
            glass(canvas, rect);
            canvas.triangle([at(-6.0 * way, -7.0), at(-6.0 * way, 7.0), at(5.0 * way, 0.0)], WHITE);
            canvas.stroke(at(7.0 * way, -6.5), at(7.0 * way, 6.5), 2.6 * s, WHITE);
        }
        Control::PlayPause => {
            canvas.disc((x, y), rect.h / 2.0, WHITE, 1.0);
            if playing {
                canvas.stroke(at(-4.0, -6.0), at(-4.0, 6.0), 3.6 * s, dark);
                canvas.stroke(at(4.0, -6.0), at(4.0, 6.0), 3.6 * s, dark);
            } else {
                canvas.triangle([at(-4.5, -8.0), at(-4.5, 8.0), at(8.0, 0.0)], dark);
            }
        }
    }
}

fn buttons(canvas: &mut Canvas<'_>, font: &FontVec, show: &Show<'_>) {
    let layout = show.layout;
    let s = layout.s;
    glass(canvas, &layout.keyboard_button);
    keyboard_icon(canvas, middle_of(&layout.keyboard_button), s);
    if let Some(r) = layout.power_button {
        glass(canvas, &r);
        power_icon(canvas, middle_of(&r), s);
    }
    if let Some(r) = layout.switch_button {
        glass(canvas, &r);
        people_icon(canvas, middle_of(&r), s);
    }
    if let Some(r) = layout.layout_button {
        glass(canvas, &r);
        let text = fitted(font, show.layout_name, 16.0 * s, r.w - 24.0 * s);
        canvas.labelled(font, &r, &text, 16.0 * s, WHITE);
    }
    let playing = show.playing.is_some_and(|p| p.playing);
    for (control, rect) in &layout.media {
        media_icon(canvas, rect, *control, playing, s);
    }
}

fn power_panel(canvas: &mut Canvas<'_>, font: &FontVec, show: &Show<'_>) {
    let layout = show.layout;
    let s = layout.s;
    let Some(panel) = layout.panel else { return };
    canvas.rounded(panel.x, panel.y, panel.w, panel.h, 18.0 * s, [22, 28, 48], 0.97);
    for (target, rect) in &layout.buttons {
        let text = match target {
            Target::Choice(c) => c.label(),
            Target::Cancel => "Cancel",
            Target::Confirm => show.confirm,
            _ => "",
        };
        button(canvas, font, rect, text, s);
    }
    if let Some(question) = show.question {
        canvas.text(font, question, 18.0 * s, panel.x + panel.w / 2.0, panel.y + 36.0 * s, WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::{Menu, Power};
    use crate::layout::Extras;
    use crate::osk::Page;

    const EVERYTHING: Extras = Extras { altgr: true, layouts: true, message: true, media: true, title: true, reveal: true, switch: true };

    fn label(act: Act) -> String {
        match act {
            Act::Char(c) => format!("k{c}"),
            _ => "x".into(),
        }
    }

    fn show<'a>(layout: &'a Layout, status: &'a Status, label: &'a dyn Fn(Act) -> String, characters: usize) -> Show<'a> {
        Show {
            time: Some((9, 5)),
            date: Some((2, 1, 12)),
            name: "A very long name indeed ".repeat(20).leak(),
            face: None,
            characters,
            revealed: None,
            status,
            no_password: false,
            caps_lock: true,
            layout,
            label,
            shift: Hold::Once,
            altgr: false,
            notes: Some("3 notifications while locked"),
            question: None,
            confirm: "",
            background: None,
            shake: 0.0,
            corner: "Network: connected    Battery 100%, charging",
            layout_name: "English (US, a very long name of a layout)",
            message: "A message of one's own that goes on and on and on and on and on and on and on and on and on",
            playing: None,
        }
    }

    #[test]
    fn any_size_draws_without_going_outside() {
        let font = load_font();
        let power = Power { enabled: true, menu: Menu::Open };
        for (w, h) in [(1, 1), (7, 900), (900, 7), (320, 200), (1280, 800), (3840, 2160)] {
            for keyboard in [None, Some(Page::Letters), Some(Page::Symbols)] {
                let layout = Layout::new(w as f32, h as f32, 2.0, keyboard, &power, EVERYTHING);
                let mut pixels = vec![0u8; w * h * 4];
                let playing = Playing { playing: true, title: "Song ".repeat(40) };
                for status in [Status::Ready, Status::Checking, Status::Refused("no ".repeat(100))] {
                    let mut s = show(&layout, &status, &label, 600);
                    (s.playing, s.shake) = (Some(&playing), -30.0);
                    screen(&mut pixels, w as i32, h as i32, font.as_ref(), &s);
                }
                assert!(pixels.chunks_exact(4).all(|p| p[3] == 255), "{w}x{h} left a see-through pixel");
            }
        }
        // a buffer that is too small is left alone
        let layout = Layout::new(100.0, 100.0, 1.0, None, &power, Extras::default());
        let mut small = vec![0u8; 10];
        screen(&mut small, 100, 100, None, &show(&layout, &Status::Ready, &label, 1));
        assert!(small.iter().all(|b| *b == 0));
    }

    #[test]
    fn the_dots_show_how_much_was_typed() {
        let power = Power { enabled: true, menu: Menu::Closed };
        let layout = Layout::new(1280.0, 800.0, 1.0, None, &power, Extras::default());
        let draw = |n| {
            let mut pixels = vec![0u8; 1280 * 800 * 4];
            let mut s = show(&layout, &Status::Ready, &label, n);
            s.notes = None;
            screen(&mut pixels, 1280, 800, None, &s);
            pixels.chunks_exact(4).filter(|p| p[0] == 255 && p[1] == 255 && p[2] == 255).count()
        };
        assert_eq!(draw(0), 0);
        assert!(draw(1) > 0 && draw(5) > draw(1));
        assert_eq!(draw(MOST_DOTS), draw(500));
    }

    #[test]
    fn the_wallpaper_takes_the_place_of_the_plain_background() {
        let layout = Layout::new(64.0, 48.0, 1.0, None, &Power::new(false), Extras::default());
        let red = [0u8, 0, 90, 255].repeat(64 * 48);
        let draw = |background: Option<&[u8]>| {
            let mut pixels = vec![0u8; 64 * 48 * 4];
            let mut s = show(&layout, &Status::Ready, &label, 0);
            s.background = background;
            screen(&mut pixels, 64, 48, None, &s);
            [pixels[0], pixels[1], pixels[2]]
        };
        assert_eq!(draw(Some(&red)), [0, 0, 90]);
        assert_eq!(draw(None), [58, 34, 26]);
        // one of another size is not used
        assert_eq!(draw(Some(&red[..8])), [58, 34, 26]);
    }

    #[test]
    fn the_shake_goes_both_ways_and_ends_where_it_began() {
        assert_eq!((shake(0.0), shake(SHAKE), shake(10.0), shake(-1.0)), (0.0, 0.0, 0.0, 0.0));
        let steps: Vec<f32> = (0..60).map(|i| shake(i as f32 * 0.007)).collect();
        assert!(steps.iter().any(|x| *x > 5.0) && steps.iter().any(|x| *x < -5.0));
        assert!(steps.iter().all(|x| x.abs() <= 14.0));
    }

    #[test]
    fn a_long_line_is_cut_to_its_room() {
        let Some(font) = load_font() else { return };
        let cut = fitted(&font, &"wide words ".repeat(30), 18.0, 200.0);
        assert!(cut.ends_with('…') && width_of(&font, &cut, 18.0) <= 201.0, "{cut}");
        assert_eq!(fitted(&font, "short", 18.0, 200.0), "short");
    }

    #[test]
    fn the_characters_shown_are_the_longest_end_that_fits() {
        assert_eq!(last_that_fits("abcdef", |part| part.len() <= 3), "def");
        assert_eq!(last_that_fits("abcdef", |_| true), "abcdef", "all of it when it fits");
        assert_eq!(last_that_fits("abcdef", |_| false), "", "none when nothing does");
        // never cut inside a character
        assert_eq!(last_that_fits("h\u{e9}llo", |part| part.chars().count() <= 3), "llo");
        assert_eq!(last_that_fits("a\u{e9}", |part| part.len() <= 2), "\u{e9}");
    }
}
