//! The colour picker (Super+Shift+C): a round magnifier at the pointer, a click copies the colour of the pixel in its
//! middle, Escape gives up. The colour is read from the compositor's own picture as a capture has it: without the night
//! light (that is in the screen's colour table), the colour filters, the magnifier, the pointer and the magnifier of
//! the picker itself; a window kept out of captures is dark in it. The shell puts the text on the clipboard and says so.
//! Nothing is read while the screen is locked.

use std::time::{Duration, Instant};

use smithay::{
    backend::{allocator::Fourcc, input::TouchSlot, renderer::element::memory::MemoryRenderBuffer},
    input::pointer::CursorImageStatus,
    utils::{Logical, Point, Rectangle, Transform},
};

use crate::{frame::size_label, state::State};

/// Pixels of the screen along a side of the sample: odd, so that one is in the middle.
pub const SAMPLE: usize = 11;
/// Points each sampled pixel takes in the magnifier.
pub const CELL: usize = 12;
/// The magnifier's picture has this many pixels a point, so that its ring is smooth on a dense screen.
const SCALE: usize = 2;
/// A picture that does not move is read again this often (a video under the pointer).
const AGAIN: Duration = Duration::from_millis(100);

/// The magnifier's picture and the words under it, made from the last sample.
pub struct Loupe {
    pub picture: MemoryRenderBuffer,
    pub label: Option<(MemoryRenderBuffer, smithay::utils::Size<i32, Logical>)>,
}

pub struct ColourPicker {
    /// The point of the pointer, or of the finger.
    pub at: Point<f64, Logical>,
    pub finger: Option<TouchSlot>,
    /// The button or finger is down: letting it go takes the colour.
    pressed: bool,
    /// The colour under `at` is to be taken at the next sample.
    take: bool,
    sampled: Option<(Point<f64, Logical>, Instant)>,
    /// The last sample, blue first, so that the same picture is not made again.
    pixels: Vec<u8>,
    pub loupe: Option<Loupe>,
}

impl ColourPicker {
    fn new(at: Point<f64, Logical>) -> Self {
        Self { at, finger: None, pressed: false, take: false, sampled: None, pixels: Vec::new(), loupe: None }
    }

    /// Whether the screen is to be read again now.
    fn due(&self, now: Instant) -> bool {
        self.take || self.sampled.is_none_or(|(at, when)| at != self.at || now.duration_since(when) >= AGAIN)
    }
}

/// The colour in the middle of a sample of `SAMPLE` by `SAMPLE` pixels, blue first.
pub fn centre(pixels: &[u8]) -> Option<[u8; 3]> {
    let at = (SAMPLE / 2 * SAMPLE + SAMPLE / 2) * 4;
    let p = pixels.get(at..at + 3).filter(|_| pixels.len() == SAMPLE * SAMPLE * 4)?;
    Some([p[2], p[1], p[0]])
}

/// The line the shell gets: `colour R G B` and the form the settings ask for.
pub fn line(colour: [u8; 3], form: &str) -> String {
    let [r, g, b] = colour;
    format!("colour {r} {g} {b} {form}")
}

/// The magnifier's picture: the sample enlarged in a circle with a ring round it and a frame round the middle pixel.
/// `cell` picture pixels for each sampled one. Premultiplied, blue first, `SAMPLE * cell` square.
pub fn magnified(pixels: &[u8], cell: usize) -> Vec<u8> {
    let side = SAMPLE * cell;
    let mut out = vec![0u8; side * side * 4];
    if pixels.len() != SAMPLE * SAMPLE * 4 || cell == 0 {
        return out;
    }
    let radius = side as f32 / 2.0;
    let line = (cell / 8).max(1);
    let first = SAMPLE / 2 * cell;
    let last = first + cell;
    for y in 0..side {
        for x in 0..side {
            let from = radius - (x as f32 + 0.5 - radius).hypot(y as f32 + 0.5 - radius);
            if from <= -0.5 {
                continue;
            }
            let source = ((y / cell) * SAMPLE + x / cell) * 4;
            let mut colour = [pixels[source], pixels[source + 1], pixels[source + 2]];
            // the frame of the middle pixel: a white line outside it, a dark one outside that
            let outside = |by: usize| x + by >= first && x < last + by && y + by >= first && y < last + by;
            let inside = x >= first && x < last && y >= first && y < last;
            if !inside && outside(line) {
                colour = [255; 3];
            } else if !inside && outside(2 * line) {
                colour = [30; 3];
            }
            // the ring round the whole
            if from < (3 * line) as f32 {
                colour = if from < line as f32 { [30; 3] } else { [255; 3] };
            }
            let cover = (from + 0.5).clamp(0.0, 1.0);
            let at = (y * side + x) * 4;
            for (i, c) in colour.into_iter().enumerate() {
                out[at + i] = (f32::from(c) * cover).round() as u8;
            }
            out[at + 3] = (255.0 * cover).round() as u8;
        }
    }
    out
}

/// The pixel of a screen under `at`: the screen's own pixels, from its corner.
pub fn pixel_at(at: Point<f64, Logical>, area: Rectangle<i32, Logical>, scale: f64) -> (i32, i32) {
    let x = ((at.x - f64::from(area.loc.x)) * scale).floor() as i32;
    let y = ((at.y - f64::from(area.loc.y)) * scale).floor() as i32;
    (x.max(0), y.max(0))
}

impl State {
    /// Opens the colour picker. Not behind the lock, not while something is dragged.
    pub fn start_colour_pick(&mut self) {
        if self.lock.locked || self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) {
            return;
        }
        // the screen's own picture is read, which a compositor in a window has no way to do here
        #[cfg(feature = "drm")]
        let real = self.drm.is_some();
        #[cfg(not(feature = "drm"))]
        let real = false;
        if !real {
            eprintln!("zohara-session: colours are read from a real screen only");
            return;
        }
        self.end_pick();
        self.colour_picker = Some(ColourPicker::new(self.pointer_location));
        // the program under the pointer loses it
        self.pointer_to(self.pointer_location, smithay::backend::input::InputTime::now());
        self.cursor_status = CursorImageStatus::Hidden;
        eprintln!("colour-picker: open");
    }

    pub fn end_colour_pick(&mut self) {
        if self.colour_picker.take().is_some() {
            self.cursor_status = CursorImageStatus::default_named();
            self.pointer_back_later();
            eprintln!("colour-picker: closed");
        }
    }

    /// The pointer, or the finger that is picking, is at `at` now.
    pub fn colour_move(&mut self, at: Point<f64, Logical>, finger: Option<TouchSlot>) {
        if let Some(picker) = self.colour_picker.as_mut().filter(|p| p.finger == finger) {
            picker.at = at;
            self.cursor_status = CursorImageStatus::Hidden;
        }
    }

    /// The button went down, or a finger came: the first finger is followed.
    pub fn colour_press(&mut self, at: Point<f64, Logical>, finger: Option<TouchSlot>) {
        if let Some(picker) = self.colour_picker.as_mut().filter(|p| !p.pressed) {
            picker.pressed = true;
            picker.finger = finger;
            picker.at = at;
        }
    }

    /// It came up: the colour under it is taken as the screen is next read.
    pub fn colour_release(&mut self, finger: Option<TouchSlot>) {
        if let Some(picker) = self.colour_picker.as_mut().filter(|p| p.pressed && p.finger == finger) {
            picker.pressed = false;
            picker.take = true;
        }
    }

    /// Enter: the colour where the magnifier is.
    pub fn colour_take(&mut self) {
        if let Some(picker) = self.colour_picker.as_mut() {
            picker.take = true;
        }
    }

    /// Where the screen is to be read now, when it is the screen `area` and the picker wants it.
    pub fn colour_due(&self, area: Rectangle<i32, Logical>) -> Option<Point<f64, Logical>> {
        let picker = self.colour_picker.as_ref().filter(|_| !self.lock.locked)?;
        (area.to_f64().contains(picker.at) && picker.due(Instant::now())).then_some(picker.at)
    }

    /// The screen was read round the point: the magnifier shows it, and a colour asked for is sent on.
    pub fn colour_sampled(&mut self, pixels: Vec<u8>) {
        if self.lock.locked {
            return self.end_colour_pick();
        }
        let Some(colour) = centre(&pixels) else { return self.end_colour_pick() };
        let Some(picker) = self.colour_picker.as_mut() else { return };
        picker.sampled = Some((picker.at, Instant::now()));
        if picker.take {
            let form = self.config.colour_pick.form.clone();
            self.end_colour_pick();
            self.tell_shell(line(colour, &form).as_bytes());
            eprintln!("colour-picker: taken {} {} {}", colour[0], colour[1], colour[2]);
            return;
        }
        if picker.pixels == pixels && picker.loupe.is_some() {
            return;
        }
        let side = (SAMPLE * CELL * SCALE) as i32;
        let picture = MemoryRenderBuffer::from_slice(&magnified(&pixels, CELL * SCALE), Fourcc::Argb8888, (side, side), SCALE as i32, Transform::Normal, None);
        let words = format!("#{:02X}{:02X}{:02X}", colour[0], colour[1], colour[2]);
        let label = size_label::font(self).map(|font| size_label::picture(font, &words, size_label::LABEL, size_label::WORDS));
        if let Some(picker) = self.colour_picker.as_mut() {
            picker.pixels = pixels;
            picker.loupe = Some(Loupe { picture, label });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sample whose pixel (x, y) is blue x * 20, green y * 20, red 7.
    fn sample() -> Vec<u8> {
        (0..SAMPLE * SAMPLE).flat_map(|i| [(i % SAMPLE) as u8 * 20, (i / SAMPLE) as u8 * 20, 7, 255]).collect()
    }

    #[test]
    fn the_colour_is_the_middle_pixel_red_first() {
        assert_eq!(centre(&sample()), Some([7, 100, 100]));
        assert_eq!(centre(&[0; 8]), None);
        assert_eq!(line([1, 2, 3], "rgb"), "colour 1 2 3 rgb");
    }

    #[test]
    fn the_magnifier_is_round_and_shows_the_pixels_enlarged() {
        let cell = 16;
        let side = SAMPLE * cell;
        let out = magnified(&sample(), cell);
        let at = |x: usize, y: usize| &out[(y * side + x) * 4..(y * side + x) * 4 + 4];
        assert_eq!(at(0, 0), [0, 0, 0, 0], "outside the circle");
        assert_eq!(at(side / 2, side / 2), [100, 100, 7, 255], "the middle is the middle pixel");
        assert_eq!(at(2 * cell + 8, 5 * cell + 8), [40, 100, 7, 255], "a pixel two along and five down");
        assert_eq!(at(side / 2, 3)[3], 255, "the ring");
        assert_eq!(at(SAMPLE / 2 * cell - 1, side / 2), [255, 255, 255, 255], "the frame round the middle");
        assert!(magnified(&[0; 4], cell).iter().all(|v| *v == 0));
    }

    #[test]
    fn the_pixel_under_the_pointer_follows_the_screen_and_its_scale() {
        let area = Rectangle::new((1280, 0).into(), (800, 600).into());
        assert_eq!(pixel_at((1280.0, 0.0).into(), area, 1.0), (0, 0));
        assert_eq!(pixel_at((1290.5, 4.0).into(), area, 1.25), (13, 5));
    }

    #[test]
    fn a_still_picture_is_read_again_only_after_a_moment() {
        let now = Instant::now();
        let mut picker = ColourPicker::new((5.0, 5.0).into());
        assert!(picker.due(now));
        picker.sampled = Some((picker.at, now));
        assert!(!picker.due(now));
        assert!(picker.due(now + AGAIN));
        picker.take = true;
        assert!(picker.due(now));
        picker.take = false;
        picker.at = (6.0, 5.0).into();
        assert!(picker.due(now));
    }
}
