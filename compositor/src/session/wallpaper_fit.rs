//! How a wallpaper lies on a screen of another shape: `[appearance] wallpaper_fit`, and the colour round one that does
//! not cover it. Only the pixels are made here; `wallpaper.rs` says which picture goes on which screen.

use serde::{Deserialize, Serialize};

use crate::picture::Picture;

/// Where the picture goes. The names are the settings file's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// Covers the screen and keeps its shape: what hangs over is cut away, the middle stays.
    #[default]
    #[serde(alias = "cover", alias = "zoom")]
    Fill,
    /// All of it is seen and it keeps its shape: the rest of the screen has the colour.
    #[serde(alias = "contain", alias = "scaled")]
    Fit,
    /// All of it on all of the screen, in the screen's shape.
    Stretch,
    /// In the middle, a pixel of the picture for a pixel of the screen.
    #[serde(alias = "centre", alias = "centered")]
    Center,
    /// Its own size again and again, from the top left corner.
    #[serde(alias = "tiled")]
    Tile,
}

impl Fit {
    /// The word the control socket and the shell use.
    pub fn from_word(word: &str) -> Option<Self> {
        Some(match word {
            "fill" => Self::Fill,
            "fit" => Self::Fit,
            "stretch" => Self::Stretch,
            "center" => Self::Center,
            "tile" => Self::Tile,
            _ => return None,
        })
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Fill => "fill",
            Self::Fit => "fit",
            Self::Stretch => "stretch",
            Self::Center => "center",
            Self::Tile => "tile",
        }
    }
}

/// `#rrggbb` as red, green, blue.
pub fn colour(text: &str) -> Option<[u8; 3]> {
    let hex = text.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let part = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

/// The largest size of a picture's shape that is wholly on a screen.
fn inside((pw, ph): (usize, usize), (w, h): (usize, usize)) -> (usize, usize) {
    if pw == 0 || ph == 0 || w == 0 || h == 0 {
        return (0, 0);
    }
    let scale = (w as f64 / pw as f64).min(h as f64 / ph as f64);
    let side = |s: usize, most: usize| ((s as f64 * scale).round() as usize).clamp(1, most);
    (side(pw, w), side(ph, h))
}

/// The screen's pixels (blue, green, red, opaque) with the picture on it.
pub fn arrange(picture: &Picture, fit: Fit, ground: [u8; 3], (w, h): (usize, usize)) -> Vec<u8> {
    match fit {
        Fit::Fill => picture.cover(w, h),
        Fit::Stretch => {
            let step = (picture.width as f64 / w.max(1) as f64, picture.height as f64 / h.max(1) as f64);
            picture.taken((0.0, 0.0), step, (w, h))
        }
        Fit::Fit => {
            let (iw, ih) = inside((picture.width, picture.height), (w, h));
            let small = picture.cover(iw, ih);
            let (left, top) = ((w - iw) / 2, (h - ih) / 2);
            let mut out = plain(ground, w * h);
            for y in 0..ih {
                let to = ((top + y) * w + left) * 4;
                out[to..to + iw * 4].copy_from_slice(&small[y * iw * 4..(y + 1) * iw * 4]);
            }
            out
        }
        Fit::Center => {
            let mut out = plain(ground, w * h);
            // where the picture's corner is from the screen's: before it when the picture is the larger
            let from = |screen: usize, side: usize| (screen as i64 - side as i64).div_euclid(2);
            let (left, top) = (from(w, picture.width), from(h, picture.height));
            each(&mut out, w, |x, y| {
                let at = |v: usize, corner: i64, side: usize| usize::try_from(v as i64 - corner).ok().filter(|v| *v < side);
                Some((at(x, left, picture.width)?, at(y, top, picture.height)?))
            }, picture);
            out
        }
        Fit::Tile => {
            let mut out = plain(ground, w * h);
            if picture.width > 0 && picture.height > 0 {
                each(&mut out, w, |x, y| Some((x % picture.width, y % picture.height)), picture);
            }
            out
        }
    }
}

fn plain([r, g, b]: [u8; 3], pixels: usize) -> Vec<u8> {
    [b, g, r, 255].repeat(pixels)
}

/// Gives each pixel of the screen the one of the picture that `from` names, if it names one.
fn each(out: &mut [u8], w: usize, from: impl Fn(usize, usize) -> Option<(usize, usize)>, picture: &Picture) {
    if w == 0 {
        return;
    }
    for (y, row) in out.chunks_exact_mut(w * 4).enumerate() {
        for (x, pixel) in row.chunks_exact_mut(4).enumerate() {
            if let Some((px, py)) = from(x, y) {
                let at = (py * picture.width + px) * 3;
                if let Some([r, g, b]) = picture.rgb.get(at..at + 3) {
                    pixel.copy_from_slice(&[*b, *g, *r, 255]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 3] = [255, 0, 0];
    const GREEN: [u8; 3] = [0, 255, 0];
    const GROUND: [u8; 3] = [1, 2, 3];

    /// Red on its left half and green on its right.
    fn halves(width: usize, height: usize) -> Picture {
        let rgb = (0..height).flat_map(|_| (0..width).flat_map(move |x| if x < width / 2 { RED } else { GREEN })).collect();
        Picture { width, height, rgb }
    }

    fn at(out: &[u8], w: usize, x: usize, y: usize) -> [u8; 3] {
        let p = &out[(y * w + x) * 4..];
        assert_eq!(p[3], 255, "opaque");
        [p[2], p[1], p[0]]
    }

    #[test]
    fn fit_shows_all_of_it_with_the_colour_round_it() {
        let out = arrange(&halves(200, 100), Fit::Fit, GROUND, (100, 100));
        assert_eq!(out.len(), 100 * 100 * 4);
        assert_eq!((at(&out, 100, 0, 50), at(&out, 100, 99, 50)), (RED, GREEN), "both ends are there");
        assert_eq!((at(&out, 100, 50, 10), at(&out, 100, 50, 90)), (GROUND, GROUND));
        assert_eq!((at(&out, 100, 10, 24), at(&out, 100, 10, 25), at(&out, 100, 10, 74), at(&out, 100, 10, 75)), (GROUND, RED, RED, GROUND));
    }

    #[test]
    fn stretch_reaches_every_edge_and_cuts_nothing() {
        let out = arrange(&halves(200, 100), Fit::Stretch, GROUND, (50, 90));
        for y in [0, 45, 89] {
            assert_eq!((at(&out, 50, 0, y), at(&out, 50, 24, y), at(&out, 50, 25, y), at(&out, 50, 49, y)), (RED, RED, GREEN, GREEN));
        }
    }

    #[test]
    fn center_keeps_the_pixels_of_a_small_and_a_large_picture() {
        let out = arrange(&halves(20, 10), Fit::Center, GROUND, (100, 50));
        assert_eq!((at(&out, 100, 39, 25), at(&out, 100, 40, 25), at(&out, 100, 59, 25), at(&out, 100, 60, 25)), (GROUND, RED, GREEN, GROUND));
        assert_eq!((at(&out, 100, 50, 19), at(&out, 100, 50, 20), at(&out, 100, 50, 30)), (GROUND, GREEN, GROUND));
        let cut = arrange(&halves(200, 100), Fit::Center, GROUND, (20, 10));
        assert_eq!((at(&cut, 20, 9, 5), at(&cut, 20, 10, 5)), (RED, GREEN), "the middle of it");
    }

    #[test]
    fn tile_begins_again() {
        let out = arrange(&halves(10, 10), Fit::Tile, GROUND, (25, 25));
        assert_eq!((at(&out, 25, 0, 0), at(&out, 25, 9, 9), at(&out, 25, 10, 10), at(&out, 25, 24, 24)), (RED, GREEN, RED, RED));
    }

    #[test]
    fn fill_is_the_picture_covering_the_screen() {
        let p = halves(200, 100);
        assert_eq!(arrange(&p, Fit::Fill, GROUND, (50, 50)), p.cover(50, 50));
    }

    #[test]
    fn odd_sizes_do_no_harm() {
        for fit in [Fit::Fill, Fit::Fit, Fit::Stretch, Fit::Center, Fit::Tile] {
            for size in [(1, 1), (7, 3), (3, 7), (1, 500)] {
                assert_eq!(arrange(&halves(3, 2), fit, GROUND, size).len(), size.0 * size.1 * 4, "{fit:?} {size:?}");
                assert_eq!(arrange(&halves(1, 400), fit, GROUND, size).len(), size.0 * size.1 * 4, "{fit:?} {size:?}");
            }
        }
        assert!(arrange(&halves(3, 2), Fit::Fit, GROUND, (0, 5)).is_empty());
    }

    #[test]
    fn the_words_are_the_settings_files_own() {
        for fit in [Fit::Fill, Fit::Fit, Fit::Stretch, Fit::Center, Fit::Tile] {
            assert_eq!(Fit::from_word(fit.word()), Some(fit));
            assert_eq!(toml::Value::try_from(fit).unwrap().as_str(), Some(fit.word()));
        }
        assert_eq!(Fit::from_word("cover"), None);
    }

    #[test]
    fn a_colour_is_six_digits() {
        assert_eq!(colour("#0a1B2c"), Some([10, 27, 44]));
        for bad in ["", "#", "0a1b2c", "#0a1b2", "#0a1b2cd", "#0a1b2g", "#ééé"] {
            assert_eq!(colour(bad), None, "{bad}");
        }
    }
}
