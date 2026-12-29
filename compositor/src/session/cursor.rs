//! The pointer pictures the compositor draws: from the cursor theme (`XCURSOR_THEME`, `XCURSOR_SIZE`), or a small arrow
//! built in memory when there is no theme.

use std::collections::HashMap;

use smithay::{
    backend::allocator::Fourcc,
    backend::renderer::element::memory::MemoryRenderBuffer,
    input::pointer::CursorIcon,
    utils::{Physical, Point, Transform},
};
use xcursor::{CursorTheme, parser::parse_xcursor};

/// 'X' black outline, '.' white fill, ' ' see-through. The tip is the top left corner.
const ARROW: [&str; 19] = [
    "X           ",
    "XX          ",
    "X.X         ",
    "X..X        ",
    "X...X       ",
    "X....X      ",
    "X.....X     ",
    "X......X    ",
    "X.......X   ",
    "X........X  ",
    "X.....XXXXX ",
    "X..X..X     ",
    "X.X X..X    ",
    "XX  X..X    ",
    "X    X..X   ",
    "     X..X   ",
    "      X..X  ",
    "      X..X  ",
    "       XX   ",
];

const WIDTH: i32 = 12;
const HEIGHT: i32 = ARROW.len() as i32;

fn arrow() -> MemoryRenderBuffer {
    let mut bytes = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for row in ARROW {
        for c in row.chars() {
            // Argb8888 in memory is B, G, R, A
            bytes.extend_from_slice(&match c {
                'X' => [0, 0, 0, 255],
                '.' => [255, 255, 255, 255],
                _ => [0, 0, 0, 0],
            });
        }
    }
    MemoryRenderBuffer::from_slice(&bytes, Fourcc::Argb8888, (WIDTH, HEIGHT), 1, Transform::Normal, None)
}

/// One picture and the point of it that is the pointer's tip, in pixels.
#[derive(Clone)]
pub struct Picture {
    pub buffer: MemoryRenderBuffer,
    pub tip: Point<i32, Physical>,
    /// How many pixels of the picture make one point of the screen.
    pub scale: i32,
}

pub struct Cursors {
    theme: CursorTheme,
    /// The size in use, in points.
    size: u32,
    /// The theme's name when one is chosen in the settings: programs are started with it.
    chosen: Option<String>,
    /// The size from `XCURSOR_SIZE`, used when none is set for the pointer by itself.
    usual: u32,
    loaded: HashMap<(CursorIcon, i32), Picture>,
}

fn usual_theme() -> String {
    std::env::var("XCURSOR_THEME").ok().filter(|n| !n.is_empty()).unwrap_or_else(|| "default".into())
}

/// Whether a theme's name is the name of one folder.
pub fn usable_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 128 && !name.starts_with('.') && !name.contains('/') && !name.chars().any(char::is_control)
}

impl Cursors {
    pub fn new() -> Self {
        let size = std::env::var("XCURSOR_SIZE").ok().and_then(|s| s.parse().ok()).filter(|s| (8..=256).contains(s)).unwrap_or(24);
        Self { theme: CursorTheme::load(&usual_theme()), chosen: None, size, usual: size, loaded: HashMap::new() }
    }

    /// The theme chosen in the settings, or back to the usual one. A theme that is not there falls back shape by shape.
    pub fn set_theme(&mut self, wanted: Option<&str>) {
        if self.chosen.as_deref() != wanted {
            self.theme = CursorTheme::load(&wanted.map_or_else(usual_theme, str::to_owned));
            self.chosen = wanted.map(str::to_owned);
            self.loaded.clear();
        }
    }

    /// What a program is told about the pointer when it is started.
    pub fn env(&self) -> Vec<(&'static str, String)> {
        let size = ("XCURSOR_SIZE", self.size.to_string());
        std::iter::once(size).chain(self.chosen.clone().map(|name| ("XCURSOR_THEME", name))).collect()
    }

    pub fn size(&self) -> u32 {
        self.size
    }

    /// The pointer's own size, or back to the usual one.
    pub fn set_size(&mut self, wanted: Option<u16>) {
        let size = wanted.map_or(self.usual, u32::from);
        if size != self.size {
            self.size = size;
            self.loaded.clear();
        }
    }

    /// The picture for a shape on a screen with this scale.
    pub fn get(&mut self, icon: CursorIcon, scale: i32) -> Picture {
        if let Some(p) = self.loaded.get(&(icon, scale)) {
            return p.clone();
        }
        let picture = self
            .from_theme(icon, scale)
            .or_else(|| self.from_theme(CursorIcon::Default, scale))
            .unwrap_or_else(|| Picture { buffer: arrow(), tip: (0, 0).into(), scale: 1 });
        self.loaded.insert((icon, scale), picture.clone());
        picture
    }

    fn from_theme(&self, icon: CursorIcon, scale: i32) -> Option<Picture> {
        // older themes know some shapes only by their X11 names
        let extra: &[&str] = if icon == CursorIcon::Default { &["left_ptr"] } else { &[] };
        let names = std::iter::once(icon.name()).chain(icon.alt_names().iter().copied()).chain(extra.iter().copied());
        let path = names.filter_map(|n| self.theme.load_icon(n)).next()?;
        let images = parse_xcursor(&std::fs::read(path).ok()?)?;
        let wanted = self.size * scale.max(1) as u32;
        // the first frame of the size nearest to the wanted one
        let image = images.iter().min_by_key(|i| i.size.abs_diff(wanted))?;
        let (w, h) = (i32::try_from(image.width).ok()?, i32::try_from(image.height).ok()?);
        if w <= 0 || h <= 0 || image.pixels_rgba.len() < (w as usize) * (h as usize) * 4 {
            return None;
        }
        // from the size actually found: a theme without large pictures is shown enlarged, not shrunken
        let scale = ((f64::from(image.size) / f64::from(self.size)).round() as i32).clamp(1, scale.max(1));
        let buffer = MemoryRenderBuffer::from_slice(&image.pixels_rgba, Fourcc::Argb8888, (w, h), scale, Transform::Normal, None);
        Some(Picture { buffer, tip: (image.xhot as i32, image.yhot as i32).into(), scale })
    }
}
