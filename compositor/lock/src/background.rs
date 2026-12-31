//! The desktop's wallpaper behind the lock screen: read in a thread of its own after the screen is locked, made small,
//! blurred and darkened there, and stretched over each screen. A picture that is missing, too large or broken leaves the
//! plain background.

use smithay_client_toolkit::reexports::calloop::channel::Sender;

use crate::picture::{Picture, load, path_of, picture_file};

/// The longer side of the small picture that is kept.
const SMALL: usize = 240;
/// How far the blur reaches in the small picture, and how often it is done (three boxes are close to a soft lens).
const REACH: usize = 3;
const PASSES: usize = 3;
/// Of each hundred parts of light, those that stay: the text must stay readable on a white picture.
const LIGHT: u32 = 45;
/// Which of a Plasma folder's files is taken: it is made small anyway.
const ASKED: (usize, usize) = (1280, 720);

/// One line along the picture, blurred: `channels` are three bytes, `step` apart.
fn box_line(from: &[u8], to: &mut [u8], start: usize, step: usize, count: usize) {
    for i in 0..count {
        let (first, last) = (i.saturating_sub(REACH), (i + REACH).min(count - 1));
        let mut sum = [0u32; 3];
        for j in first..=last {
            let at = start + j * step;
            for (s, c) in sum.iter_mut().zip(&from[at..at + 3]) {
                *s += u32::from(*c);
            }
        }
        let n = (last - first + 1) as u32;
        let at = start + i * step;
        for (c, s) in to[at..at + 3].iter_mut().zip(sum) {
            *c = (s / n) as u8;
        }
    }
}

/// The picture made small, blurred and darkened.
pub fn soften(picture: &Picture) -> Picture {
    let longer = picture.width.max(picture.height).max(1);
    let (width, height) = ((picture.width * SMALL / longer).clamp(1, SMALL), (picture.height * SMALL / longer).clamp(1, SMALL));
    let mut rgb: Vec<u8> = picture.cover(width, height).chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
    let mut other = rgb.clone();
    for _ in 0..PASSES {
        for y in 0..height {
            box_line(&rgb, &mut other, y * width * 3, 3, width);
        }
        for x in 0..width {
            box_line(&other, &mut rgb, x * 3, width * 3, height);
        }
    }
    rgb.iter_mut().for_each(|c| *c = (u32::from(*c) * LIGHT / 100) as u8);
    Picture { width, height, rgb }
}

/// The small picture stretched smoothly over a screen of `width` by `height` pixels, its middle kept, as blue, green,
/// red, opaque.
pub fn stretch(small: &Picture, width: usize, height: usize) -> Vec<u8> {
    let mut out = vec![255; width * height * 4];
    if width == 0 || height == 0 || small.width == 0 || small.height == 0 {
        return out;
    }
    let step = (small.width as f32 / width as f32).min(small.height as f32 / height as f32);
    let left = (small.width as f32 - step * width as f32) / 2.0;
    let top = (small.height as f32 - step * height as f32) / 2.0;
    // for each place: the two pixels of the small picture around it and how much of the second (of 256)
    let places = |start: f32, count: usize, limit: usize| -> Vec<(usize, usize, u32)> {
        (0..count)
            .map(|i| {
                let at = (start + (i as f32 + 0.5) * step - 0.5).clamp(0.0, (limit - 1) as f32);
                let first = at as usize;
                (first, (first + 1).min(limit - 1), ((at - first as f32) * 256.0) as u32)
            })
            .collect()
    };
    let columns = places(left, width, small.width);
    let rows = places(top, height, small.height);
    for (row, (y0, y1, fy)) in out.chunks_exact_mut(width * 4).zip(rows) {
        let (above, below) = (&small.rgb[y0 * small.width * 3..], &small.rgb[y1 * small.width * 3..]);
        for (pixel, (x0, x1, fx)) in row.chunks_exact_mut(4).zip(&columns) {
            for c in 0..3 {
                let mix = |line: &[u8]| u32::from(line[x0 * 3 + c]) * (256 - fx) + u32::from(line[x1 * 3 + c]) * fx;
                pixel[2 - c] = ((mix(above) * (256 - fy) + mix(below) * fy + (1 << 15)) >> 16) as u8;
            }
        }
    }
    out
}

/// The side of the person's picture as it is kept.
pub const FACE: usize = 144;

/// The person's picture: the one the system keeps for the account, else `~/.face`. Sent as `FACE` by `FACE` pixels, blue
/// first; nothing is sent when there is none that can be read.
pub fn watch_face(login: &str, home: &str, answers: Sender<Vec<u8>>) {
    let mut paths = vec![std::path::Path::new("/var/lib/AccountsService/icons").join(login)];
    if !home.is_empty() {
        paths.extend([".face.icon", ".face"].map(|name| std::path::Path::new(home).join(name)));
    }
    let started = std::thread::Builder::new().name("face".into()).spawn(move || {
        if let Some(picture) = paths.iter().filter(|p| p.is_file()).find_map(|p| load(p).ok()) {
            let _ = answers.send(picture.cover(FACE, FACE));
        }
    });
    if let Err(e) = started {
        eprintln!("zohara-lock: no picture of the person: {e}");
    }
}

/// Reads the wallpaper `chosen` names and sends it softened. Nothing is sent, and a line is written, when it is not used.
pub fn watch(chosen: &str, answers: Sender<Picture>) {
    let chosen = chosen.trim();
    if chosen.is_empty() {
        return;
    }
    let path = path_of(chosen);
    let started = std::thread::Builder::new().name("wallpaper".into()).spawn(move || match load(&picture_file(&path, ASKED)) {
        Ok(picture) => {
            let _ = answers.send(soften(&picture));
        }
        Err(e) => eprintln!("zohara-lock: wallpaper not used. {e}"),
    });
    if let Err(e) = started {
        eprintln!("zohara-lock: no wallpaper: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(width: usize, height: usize, colour: [u8; 3]) -> Picture {
        Picture { width, height, rgb: colour.repeat(width * height) }
    }

    #[test]
    fn it_is_made_small_and_dark_and_keeps_its_shape() {
        let small = soften(&plain(1920, 1080, [200, 100, 40]));
        assert_eq!((small.width, small.height), (SMALL, 135));
        assert!(small.rgb.chunks_exact(3).all(|p| p == [90, 45, 18]));
        // thin and tall ones stay at least one wide
        let thin = soften(&plain(1, 5000, [255, 255, 255]));
        assert_eq!((thin.width, thin.height), (1, SMALL));
    }

    #[test]
    fn a_sharp_edge_is_blurred() {
        let rgb = (0..240 * 240).flat_map(|i| if i % 240 < 120 { [0u8, 0, 0] } else { [200, 200, 200] }).collect();
        let small = soften(&Picture { width: 240, height: 240, rgb });
        let at = |x: usize| small.rgb[(100 * 240 + x) * 3];
        assert_eq!((at(10), at(230)), (0, 90));
        assert!((20..70).contains(&at(120)), "{}", at(120));
    }

    #[test]
    fn it_covers_any_screen_as_blue_green_red() {
        let small = plain(240, 135, [10, 20, 30]);
        for (w, h) in [(1, 1), (7, 300), (1280, 800), (300, 7)] {
            let out = stretch(&small, w, h);
            assert_eq!(out.len(), w * h * 4);
            assert!(out.chunks_exact(4).all(|p| p == [30, 20, 10, 255]), "{w}x{h}");
        }
        assert!(stretch(&small, 0, 5).is_empty());
    }
}
