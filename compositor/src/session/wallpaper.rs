//! The picture behind everything: `appearance.wallpaper` in the settings file, else `ZOHARA_WALLPAPER` (which the
//! login script takes from Plasma). A PNG or JPEG, or a Plasma wallpaper folder. It is read and sized in a thread of its
//! own, so a large picture never holds up the screen. A shell's own background surface covers it.

use std::{
    io::Read,
    path::{Path, PathBuf},
};

use smithay::{
    backend::{allocator::Fourcc, renderer::element::memory::MemoryRenderBuffer},
    reexports::calloop::channel::{self, Sender},
    utils::Transform,
};

use crate::state::State;

/// Larger files and pictures than these are not wallpapers.
const MOST_BYTES: u64 = 64 * 1024 * 1024;
const MOST_SIDE: usize = 16_384;
const MOST_PIXELS: usize = 80_000_000;

/// A picture as it is read: rows of red, green, blue.
#[derive(Debug)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

impl Picture {
    fn checked(width: usize, height: usize) -> Result<usize, String> {
        match width.checked_mul(height) {
            Some(n) if width > 0 && height > 0 && width <= MOST_SIDE && height <= MOST_SIDE && n <= MOST_PIXELS => Ok(n),
            _ => Err(format!("a picture of {width} by {height} is too large to be a wallpaper")),
        }
    }

    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
            Self::png(bytes)
        } else if bytes.starts_with(&[0xFF, 0xD8]) {
            Self::jpeg(bytes)
        } else {
            Err("only PNG and JPEG pictures can be the wallpaper".into())
        }
    }

    fn png(bytes: &[u8]) -> Result<Self, String> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
        let (width, height) = (reader.info().width as usize, reader.info().height as usize);
        let pixels = Self::checked(width, height)?;
        let mut raw = vec![0; reader.output_buffer_size().ok_or("picture too large")?];
        let frame = reader.next_frame(&mut raw).map_err(|e| e.to_string())?;
        let channels = frame.color_type.samples();
        let raw = raw.get(..pixels * channels).ok_or("the picture is cut off")?;
        let mut rgb = Vec::with_capacity(pixels * 3);
        for p in raw.chunks_exact(channels) {
            match channels {
                // grey, with or without see-through
                1 | 2 => rgb.extend_from_slice(&[p[0], p[0], p[0]]),
                _ => rgb.extend_from_slice(&p[..3]),
            }
        }
        Ok(Self { width, height, rgb })
    }

    fn jpeg(bytes: &[u8]) -> Result<Self, String> {
        use zune_jpeg::{
            JpegDecoder,
            zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions},
        };
        let options = DecoderOptions::default().set_max_width(MOST_SIDE).set_max_height(MOST_SIDE).jpeg_set_out_colorspace(ColorSpace::RGB);
        let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
        decoder.decode_headers().map_err(|e| format!("{e:?}"))?;
        let info = decoder.info().ok_or("not a readable picture")?;
        let (width, height) = (usize::from(info.width), usize::from(info.height));
        let pixels = Self::checked(width, height)?;
        let rgb = decoder.decode().map_err(|e| format!("{e:?}"))?;
        if rgb.len() < pixels * 3 {
            return Err("the picture is cut off".into());
        }
        Ok(Self { width, height, rgb })
    }

    /// The picture covering a screen of `width` by `height` pixels, its middle kept, as blue, green, red, opaque. Each
    /// pixel is the average of the part of the picture it stands for.
    pub fn cover(&self, width: usize, height: usize) -> Vec<u8> {
        let mut out = vec![0; width * height * 4];
        if width == 0 || height == 0 || self.width == 0 || self.height == 0 {
            return out;
        }
        // how many picture pixels make one screen pixel
        let step = (self.width as f64 / width as f64).min(self.height as f64 / height as f64);
        let left = (self.width as f64 - step * width as f64) / 2.0;
        let top = (self.height as f64 - step * height as f64) / 2.0;
        let span = |start: f64, limit: usize| {
            let from = (start.max(0.0) as usize).min(limit - 1);
            let to = ((start + step).ceil() as usize).clamp(from + 1, limit);
            from..to
        };
        let columns: Vec<_> = (0..width).map(|x| span(left + x as f64 * step, self.width)).collect();
        for (y, row) in out.chunks_exact_mut(width * 4).enumerate() {
            let rows = span(top + y as f64 * step, self.height);
            for (pixel, across) in row.chunks_exact_mut(4).zip(&columns) {
                let mut sum = [0u64; 3];
                for sy in rows.clone() {
                    let start = (sy * self.width + across.start) * 3;
                    for p in self.rgb[start..start + across.len() * 3].chunks_exact(3) {
                        for (s, c) in sum.iter_mut().zip(p) {
                            *s += u64::from(*c);
                        }
                    }
                }
                let count = (rows.len() * across.len()) as u64;
                pixel.copy_from_slice(&[(sum[2] / count) as u8, (sum[1] / count) as u8, (sum[0] / count) as u8, 255]);
            }
        }
        out
    }
}

/// A path as written, or as a `file:` address with its `%20` and the like.
pub fn path_of(text: &str) -> PathBuf {
    let Some(rest) = text.strip_prefix("file://") else { return PathBuf::from(text) };
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (bytes[i], bytes.get(i + 1).copied().and_then(hex), bytes.get(i + 2).copied().and_then(hex)) {
            (b'%', Some(a), Some(b)) => {
                out.push((a * 16 + b) as u8);
                i += 3;
            }
            (b, ..) => {
                out.push(b);
                i += 1;
            }
        }
    }
    use std::os::unix::ffi::OsStringExt;
    PathBuf::from(std::ffi::OsString::from_vec(out))
}

/// `1920x1200` from `1920x1200.png`.
fn size_in_name(file: &Path) -> Option<(usize, usize)> {
    let (w, h) = file.file_stem()?.to_str()?.split_once('x')?;
    let (w, h): (usize, usize) = (w.parse().ok()?, h.parse().ok()?);
    (w > 0 && h > 0).then_some((w, h))
}

/// Of pictures named by their size, the one for a screen: the closest shape, then the smallest that is large enough,
/// else the largest. Files not named that way come last, the biggest first.
fn best_for(files: &[(u64, PathBuf)], (width, height): (usize, usize)) -> Option<PathBuf> {
    let shape = width as f64 / height.max(1) as f64;
    files
        .iter()
        .min_by_key(|(bytes, path)| match size_in_name(path) {
            Some((w, h)) => {
                let off = ((w as f64 / h as f64 / shape).ln().abs() * 1000.0) as u64;
                let small = w < width || h < height;
                let area = (w as u64).saturating_mul(h as u64);
                (0, off, u64::from(small), if small { u64::MAX - area } else { area })
            }
            None => (1, 0, 0, u64::MAX - bytes),
        })
        .map(|(_, path)| path.clone())
}

/// The file to read for a screen: a Plasma wallpaper is a folder with the picture in several sizes and shapes.
fn picture_file(path: &Path, screen: (usize, usize)) -> PathBuf {
    if !path.is_dir() {
        return path.to_path_buf();
    }
    std::fs::read_dir(path.join("contents/images"))
        .ok()
        .and_then(|dir| {
            let files: Vec<(u64, PathBuf)> = dir.flatten().filter_map(|e| Some((e.metadata().ok()?.len(), e.path()))).collect();
            best_for(&files, screen)
        })
        .unwrap_or_else(|| path.to_path_buf())
}

/// The picture sized for each screen; screens that take the same file share one reading of it.
fn make(path: &Path, sizes: &[(usize, usize)]) -> Result<Vec<ForScreen>, String> {
    let mut read: Option<(PathBuf, Picture)> = None;
    let mut made = Vec::new();
    for &(w, h) in sizes {
        let file = picture_file(path, (w, h));
        if read.as_ref().is_none_or(|(f, _)| *f != file) {
            let picture = load(&file)?;
            read = Some((file, picture));
        }
        if let Some((_, picture)) = &read {
            made.push(((w, h), picture.cover(w, h)));
        }
    }
    Ok(made)
}

fn load(file: &Path) -> Result<Picture, String> {
    let named = |e: String| format!("{}: {e}", file.display());
    let metadata = std::fs::metadata(file).map_err(|e| named(e.to_string()))?;
    // a pipe or device would never end
    if !metadata.is_file() || metadata.len() > MOST_BYTES {
        return Err(named("not a picture file of a usable size".into()));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(file).and_then(|f| f.take(MOST_BYTES).read_to_end(&mut bytes)).map_err(|e| named(e.to_string()))?;
    Picture::read(&bytes).map_err(named)
}

/// What the thread sends back: the picture sized for each screen asked for.
pub struct Loaded {
    path: PathBuf,
    sizes: Vec<ForScreen>,
}

/// One screen size in pixels, and the picture for it.
type ForScreen = ((usize, usize), Vec<u8>);

#[derive(Default)]
pub struct Wallpaper {
    /// The picture wanted and the screen sizes it was asked for.
    asked: Option<(PathBuf, Vec<(usize, usize)>)>,
    /// Ready to draw, by screen size in pixels.
    pub ready: Vec<((i32, i32), MemoryRenderBuffer)>,
    answers: Option<Sender<Result<Loaded, String>>>,
}

impl State {
    pub fn watch_wallpaper(&mut self) {
        let (answers, heard) = channel::channel();
        let added = self.handle.insert_source(heard, |event: channel::Event<Result<Loaded, String>>, (), state| {
            let channel::Event::Msg(result) = event else { return };
            match result {
                Ok(loaded) => {
                    // a later choice may have overtaken this one
                    if state.wallpaper.asked.as_ref().is_some_and(|(p, _)| *p == loaded.path) {
                        state.wallpaper.ready = loaded
                            .sizes
                            .into_iter()
                            .map(|((w, h), pixels)| {
                                let size = (w as i32, h as i32);
                                (size, MemoryRenderBuffer::from_slice(&pixels, Fourcc::Argb8888, size, 1, Transform::Normal, None))
                            })
                            .collect();
                    }
                }
                // the picture in use stays
                Err(e) => eprintln!("zohara-session: wallpaper not used. {e}"),
            }
        });
        match added {
            Ok(_) => self.wallpaper.answers = Some(answers),
            Err(e) => eprintln!("zohara-session: no wallpaper: {e}"),
        }
    }

    /// Called every round: asks for the picture again when the choice or the screens changed.
    pub fn sync_wallpaper(&mut self) {
        let chosen = self
            .config
            .appearance
            .wallpaper
            .clone()
            .or_else(|| std::env::var("ZOHARA_WALLPAPER").ok())
            .filter(|w| !w.trim().is_empty());
        let Some(chosen) = chosen else {
            self.wallpaper.asked = None;
            self.wallpaper.ready.clear();
            return;
        };
        let path = path_of(chosen.trim());
        let mut sizes: Vec<(usize, usize)> = self
            .space
            .outputs()
            .filter_map(crate::render::screen_pixels)
            .filter_map(|p| Some((usize::try_from(p.w).ok()?, usize::try_from(p.h).ok()?)))
            .filter(|(w, h)| Picture::checked(*w, *h).is_ok())
            .collect();
        sizes.sort_unstable();
        sizes.dedup();
        if sizes.is_empty() || self.wallpaper.asked.as_ref() == Some(&(path.clone(), sizes.clone())) {
            return;
        }
        let Some(answers) = self.wallpaper.answers.clone() else { return };
        self.wallpaper.asked = Some((path.clone(), sizes.clone()));
        let started = std::thread::Builder::new().name("wallpaper".into()).spawn(move || {
            let result: Result<Loaded, String> = make(&path, &sizes).map(|made| Loaded { sizes: made, path });
            let _ = answers.send(result);
        });
        if let Err(e) = started {
            eprintln!("zohara-session: no wallpaper: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: usize, height: usize, colour: impl Fn(usize, usize) -> [u8; 3]) -> Picture {
        let rgb = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| colour(x, y)).collect();
        Picture { width, height, rgb }
    }

    fn at(out: &[u8], width: usize, x: usize, y: usize) -> [u8; 3] {
        let p = &out[(y * width + x) * 4..];
        [p[2], p[1], p[0]]
    }

    #[test]
    fn covering_keeps_the_middle_and_the_shape() {
        // red left third, green middle, blue right third; shown on a square screen the sides are cut away
        let p = picture(300, 100, |x, _| if x < 100 { [255, 0, 0] } else if x < 200 { [0, 255, 0] } else { [0, 0, 255] });
        let out = p.cover(50, 50);
        assert!((0..50).all(|x| at(&out, 50, x, 25) == [0, 255, 0]));
        let wide = p.cover(300, 100);
        assert_eq!((at(&wide, 300, 0, 0), at(&wide, 300, 299, 99)), ([255, 0, 0], [0, 0, 255]));
    }

    #[test]
    fn shrinking_averages_and_growing_repeats() {
        let checks = picture(100, 100, |x, y| if (x + y) % 2 == 0 { [255, 255, 255] } else { [0, 0, 0] });
        let small = checks.cover(10, 10);
        assert!(at(&small, 10, 5, 5).iter().all(|c| (126..=128).contains(c)), "{:?}", at(&small, 10, 5, 5));
        let one = picture(1, 1, |_, _| [9, 8, 7]);
        assert!(one.cover(33, 17).chunks_exact(4).all(|p| p == [7, 8, 9, 255]));
        assert!(one.cover(0, 5).is_empty());
    }

    #[test]
    fn rubbish_is_refused() {
        for bad in [&b""[..], b"GIF89a....", &[0x89, b'P', b'N', b'G', 1, 2, 3], &[0xFF, 0xD8, 0xFF, 0, 0]] {
            assert!(Picture::read(bad).is_err());
        }
        assert!(Picture::checked(100_000, 2).is_err());
        assert!(Picture::checked(16_000, 16_000).is_err());
    }

    #[test]
    fn the_picture_of_the_right_shape() {
        let files: Vec<(u64, PathBuf)> = [(9, "7680x2160.png"), (8, "5120x2880.png"), (2, "1920x1200.png"), (3, "2560x1600.png"), (1, "1440x2960.png")]
            .map(|(b, n)| (b, PathBuf::from(n)))
            .to_vec();
        let pick = |s| best_for(&files, s).unwrap().to_string_lossy().to_string();
        assert_eq!(pick((1920, 1200)), "1920x1200.png");
        assert_eq!(pick((2000, 1250)), "2560x1600.png");
        assert_eq!(pick((3840, 2160)), "5120x2880.png");
        assert_eq!(pick((1080, 2340)), "1440x2960.png");
        // too small ones: the largest of the right shape
        assert_eq!(pick((5000, 3125)), "2560x1600.png");
        let unnamed = vec![(1, PathBuf::from("a.png")), (5, PathBuf::from("b.png"))];
        assert_eq!(best_for(&unnamed, (10, 10)).unwrap(), PathBuf::from("b.png"));
        assert_eq!(best_for(&[], (10, 10)), None);
    }

    #[test]
    fn file_addresses() {
        assert_eq!(path_of("file:///home/a/My%20Picture%2c.jpg"), PathBuf::from("/home/a/My Picture,.jpg"));
        assert_eq!(path_of("/plain/%20path.png"), PathBuf::from("/plain/%20path.png"));
        assert_eq!(path_of("file:///a/100%.png"), PathBuf::from("/a/100%.png"));
    }
}
