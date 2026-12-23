//! The menu of one window: right button or a held finger on its title bar, or Alt+Space. It is drawn by the compositor
//! and takes no grab: while it is open no program gets the pointer (`surface_under`) and `input` brings it the keys, and
//! it goes as soon as its window is no longer the one in use.

use std::cell::RefCell;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
use smithay::{
    backend::{
        allocator::Fourcc,
        input::TouchSlot,
        renderer::{
            ImportAll, ImportMem,
            element::{Kind, memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement}},
        },
    },
    desktop::Window,
    input::{keyboard::Keysym, pointer::CursorImageStatus},
    utils::{IsAlive, Logical, Point, Rectangle, Transform},
};
use ui_sizes::WindowMenuSizes;

use super::{Button, Rgb, blend, buttons};
use crate::{
    render::{Drawn, Elements, Screen},
    state::State,
    windows::{self, Mode, Side},
};

/// Room above, below and beside the entries.
const EDGE: i32 = 6;

/// What the menu offers, top to bottom: entries of the button table.
const ENTRIES: [&str; 6] = ["minimise", "maximise", "fullscreen", "snap-left", "snap-right", "close"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuMetrics {
    pub width: i32,
    pub row: i32,
    pub text: i32,
    pub radius: i32,
}

impl From<&WindowMenuSizes> for MenuMetrics {
    fn from(s: &WindowMenuSizes) -> Self {
        Self {
            width: s.width.map_or(200, i32::from),
            row: s.row.map_or(32, i32::from),
            text: s.text.map_or(13, i32::from),
            radius: s.radius.map_or(10, i32::from),
        }
    }
}

/// Where a menu asked for at `at` goes: just below and right of it, moved so that it stays on `screen`.
fn placed(at: (i32, i32), metrics: &MenuMetrics, rows: i32, screen: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
    let (w, h) = (metrics.width, metrics.row * rows + 2 * EDGE);
    let x = (at.0 + 1).min(screen.loc.x + screen.size.w - w).max(screen.loc.x);
    let y = (at.1 + 1).min(screen.loc.y + screen.size.h - h).max(screen.loc.y);
    Rectangle::new((x, y).into(), (w, h).into())
}

/// Which entry is at a point.
fn row_at(area: Rectangle<i32, Logical>, row: i32, rows: usize, pos: Point<f64, Logical>) -> Option<usize> {
    if row <= 0 || !area.to_f64().contains(pos) {
        return None;
    }
    let down = pos.y - f64::from(area.loc.y + EDGE);
    (down >= 0.0).then(|| (down / f64::from(row)) as usize).filter(|i| *i < rows)
}

/// The next entry up or down, going round; from none, the first or last.
fn step(selected: Option<usize>, down: bool, rows: usize) -> usize {
    match selected {
        None => if down { 0 } else { rows - 1 },
        Some(i) => (i + if down { 1 } else { rows - 1 }) % rows,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKey {
    Up,
    Down,
    Choose,
    Close,
}

impl MenuKey {
    pub fn of(sym: Keysym) -> Option<Self> {
        Some(match sym {
            Keysym::Up => Self::Up,
            Keysym::Down | Keysym::Tab => Self::Down,
            Keysym::Return | Keysym::KP_Enter | Keysym::space => Self::Choose,
            Keysym::Escape => Self::Close,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PictureKey {
    labels: [&'static str; ENTRIES.len()],
    selected: Option<usize>,
    metrics: MenuMetrics,
    light: bool,
    scale: i32,
}

pub struct WindowMenu {
    window: Window,
    area: Rectangle<i32, Logical>,
    selected: Option<usize>,
    /// A press that began on the menu: the pointer's (`None`) or a finger's. Only its release chooses.
    pressed: Option<Option<TouchSlot>>,
    picture: RefCell<Option<(PictureKey, MemoryRenderBuffer)>>,
}

impl WindowMenu {
    fn labels(&self) -> [&'static str; ENTRIES.len()] {
        let mode = windows::mode(&self.window);
        ENTRIES.map(|name| match (name, mode) {
            ("minimise", _) => "Minimise",
            ("maximise", Mode::Maximized) => "Restore",
            ("maximise", _) => "Maximise",
            ("fullscreen", Mode::Fullscreen) => "Leave full screen",
            ("fullscreen", _) => "Full screen",
            ("snap-left", Mode::Snapped(Side::Left)) => "Unsnap",
            ("snap-left", _) => "Snap left",
            ("snap-right", Mode::Snapped(Side::Right)) => "Unsnap",
            ("snap-right", _) => "Snap right",
            _ => "Close",
        })
    }
}

impl State {
    pub fn open_window_menu(&mut self, window: Window, at: Point<f64, Logical>) {
        if self.lock.locked || !window.alive() || self.space.element_location(&window).is_none() {
            return;
        }
        self.dismiss_popups();
        self.focus_window(&window);
        let screen = self
            .space
            .outputs()
            .filter_map(|o| self.space.output_geometry(o))
            .find(|g| g.to_f64().contains(at))
            .or_else(|| self.output_for(&window).and_then(|o| self.space.output_geometry(&o)));
        let Some(screen) = screen else { return };
        let area = placed((at.x.floor() as i32, at.y.floor() as i32), &self.frames.metrics.menu, ENTRIES.len() as i32, screen);
        self.window_menu = Some(WindowMenu { window, area, selected: None, pressed: None, picture: RefCell::default() });
        self.cursor_status = CursorImageStatus::default_named();
        // the program under the pointer loses it
        self.pointer_to(self.pointer_location, smithay::backend::input::InputTime::now());
    }

    /// True when there was a menu to close.
    pub fn close_window_menu(&mut self) -> bool {
        if self.window_menu.take().is_none() {
            return false;
        }
        if !self.lock.locked {
            self.pointer_to(self.pointer_location, smithay::backend::input::InputTime::now());
        }
        true
    }

    /// Called every round: the menu goes with its window.
    pub fn check_window_menu(&mut self) {
        let Some(menu) = &self.window_menu else { return };
        let gone = self.lock.locked
            || !menu.window.alive()
            || self.focused_window().as_ref() != Some(&menu.window)
            || !self.space.outputs().any(|o| self.space.output_geometry(o).is_some_and(|g| g.overlaps(menu.area)));
        if gone {
            self.close_window_menu();
        }
    }

    /// Alt+Space: the menu of the window in use, at its top left corner.
    pub fn window_menu_by_key(&mut self) {
        if self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) {
            return;
        }
        let Some(window) = self.focused_window() else { return };
        let Some(at) = self.space.element_location(&window) else { return };
        self.open_window_menu(window, at.to_f64());
        if let Some(menu) = self.window_menu.as_mut() {
            menu.selected = Some(0);
        }
    }

    pub fn window_menu_motion(&mut self, to: Point<f64, Logical>) {
        let row = self.frames.metrics.menu.row;
        if let Some(menu) = self.window_menu.as_mut() {
            if let Some(i) = row_at(menu.area, row, ENTRIES.len(), to) {
                menu.selected = Some(i);
            }
        }
    }

    /// A button or finger went down; true when it is on the menu.
    pub fn window_menu_press(&mut self, at: Point<f64, Logical>, finger: Option<TouchSlot>) -> bool {
        let Some(menu) = self.window_menu.as_mut() else { return false };
        if !menu.area.to_f64().contains(at) {
            return false;
        }
        menu.pressed = Some(finger);
        self.window_menu_motion(at);
        true
    }

    pub fn window_menu_release(&mut self, at: Point<f64, Logical>, finger: Option<TouchSlot>) {
        let row = self.frames.metrics.menu.row;
        let Some(menu) = self.window_menu.as_mut() else { return };
        if menu.pressed != Some(finger) {
            return;
        }
        menu.pressed = None;
        if let Some(i) = row_at(menu.area, row, ENTRIES.len(), at) {
            self.choose(i);
        }
    }

    pub fn window_menu_key(&mut self, key: MenuKey) {
        let Some(menu) = self.window_menu.as_mut() else { return };
        match key {
            MenuKey::Up => menu.selected = Some(step(menu.selected, false, ENTRIES.len())),
            MenuKey::Down => menu.selected = Some(step(menu.selected, true, ENTRIES.len())),
            MenuKey::Choose => {
                if let Some(i) = menu.selected {
                    self.choose(i);
                }
            }
            MenuKey::Close => {
                self.close_window_menu();
            }
        }
    }

    fn choose(&mut self, entry: usize) {
        let Some(window) = self.window_menu.as_ref().map(|m| m.window.clone()) else { return };
        self.close_window_menu();
        let Some(button): Option<&Button> = ENTRIES.get(entry).and_then(|n| buttons::named(n)) else { return };
        // the full-screen button only goes one way
        if button.name == "fullscreen" && windows::mode(&window) == Mode::Fullscreen {
            self.unfullscreen(&window);
        } else {
            (button.press)(self, &window);
        }
        self.pointer_to(self.pointer_location, smithay::backend::input::InputTime::now());
    }
}

/// The menu on this screen, if it is there.
pub fn draw<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let Some(menu) = &state.window_menu else { return };
    if !screen.area.overlaps(menu.area) {
        return;
    }
    let key = PictureKey {
        labels: menu.labels(),
        selected: menu.selected,
        metrics: state.frames.metrics.menu,
        light: state.frames.metrics.light,
        scale: screen.scale.ceil() as i32,
    };
    let mut kept = menu.picture.borrow_mut();
    if kept.as_ref().is_none_or(|(old, _)| *old != key) {
        let (w, h) = (menu.area.size.w * key.scale, menu.area.size.h * key.scale);
        let pixels = picture(state.frames.pictures.font.as_ref(), &key, w, h);
        let buffer = MemoryRenderBuffer::from_slice(&pixels, Fourcc::Argb8888, (w, h), key.scale, Transform::Normal, None);
        *kept = Some((key, buffer));
    }
    let Some((_, buffer)) = kept.as_ref() else { return };
    let at = (menu.area.loc - screen.area.loc).to_f64().to_physical(screen.scale);
    if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(renderer, at, buffer, None, None, None, Kind::Unspecified) {
        out.push(Elements::Picture(e));
    }
}

/// How much of the pixel centred at `p` lies in a box with rounded corners.
fn rounded(p: (f32, f32), (x, y, w, h): (f32, f32, f32, f32), radius: f32) -> f32 {
    let r = radius.clamp(0.0, w.min(h) / 2.0);
    let dx = (x + r - p.0).max(p.0 - (x + w - r)).max(0.0);
    let dy = (y + r - p.1).max(p.1 - (y + h - r)).max(0.0);
    let within = p.0 >= x && p.0 < x + w && p.1 >= y && p.1 < y + h;
    if !within { 0.0 } else if dx > 0.0 && dy > 0.0 { (r + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0) } else { 1.0 }
}

fn picture(font: Option<&FontVec>, key: &PictureKey, width: i32, height: i32) -> Vec<u8> {
    let (ground, line, ink, lit): (Rgb, Rgb, Rgb, Rgb) = if key.light {
        ([244, 245, 248], [180, 185, 200], [24, 24, 28], [214, 218, 232])
    } else {
        ([38, 40, 58], [70, 74, 104], [255, 255, 255], [70, 74, 104])
    };
    let s = key.scale as f32;
    let (radius, row, edge) = (key.metrics.radius as f32 * s, key.metrics.row as f32 * s, EDGE as f32 * s);
    let mut pixels = vec![0u8; width.max(0) as usize * height.max(0) as usize * 4];
    let outer = (0.0, 0.0, width as f32, height as f32);
    let inner = (s, s, width as f32 - 2.0 * s, height as f32 - 2.0 * s);
    let chosen = key.selected.map(|i| (edge, edge + i as f32 * row, width as f32 - 2.0 * edge, row));
    for y in 0..height {
        for x in 0..width {
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            blend(&mut pixels, width, x, y, line, rounded(p, outer, radius));
            blend(&mut pixels, width, x, y, ground, rounded(p, inner, radius - s));
            if let Some(area) = chosen {
                blend(&mut pixels, width, x, y, lit, rounded(p, area, (radius - edge).max(4.0 * s)));
            }
        }
    }
    let Some(font) = font else { return pixels };
    let size = PxScale::from(key.metrics.text.min(key.metrics.row) as f32 * s * 1.2);
    let scaled = font.as_scaled(size);
    for (i, label) in key.labels.iter().enumerate() {
        let baseline = edge + i as f32 * row + (row + scaled.ascent() + scaled.descent()) / 2.0;
        let mut x = edge + 10.0 * s;
        for c in label.chars() {
            let id = font.glyph_id(c);
            let glyph = id.with_scale_and_position(size, point(x, baseline));
            x += scaled.h_advance(id);
            if x > width as f32 - edge {
                break;
            }
            if let Some(outline) = font.outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                outline.draw(|gx, gy, coverage| {
                    blend(&mut pixels, width, bounds.min.x as i32 + gx as i32, bounds.min.y as i32 + gy as i32, ink, coverage);
                });
            }
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metrics() -> MenuMetrics {
        MenuMetrics::from(&WindowMenuSizes::default())
    }

    #[test]
    fn the_menu_stays_on_the_screen() {
        let screen = Rectangle::new((1280, 0).into(), (1024, 768).into());
        let m = metrics();
        let a = placed((1300, 20), &m, 6, screen);
        assert_eq!((a.loc.x, a.loc.y, a.size.w, a.size.h), (1301, 21, 200, 204));
        let a = placed((2300, 760), &m, 6, screen);
        assert_eq!((a.loc.x + a.size.w, a.loc.y + a.size.h), (2304, 768));
    }

    #[test]
    fn entries_are_found_by_point_and_by_key() {
        let area = Rectangle::new((100, 100).into(), (200, 204).into());
        assert_eq!(row_at(area, 32, 6, (101.0, 103.0).into()), None, "the edge above");
        assert_eq!(row_at(area, 32, 6, (150.0, 106.0).into()), Some(0));
        assert_eq!(row_at(area, 32, 6, (150.0, 297.0).into()), Some(5));
        assert_eq!(row_at(area, 32, 6, (150.0, 299.0).into()), None);
        assert_eq!(row_at(area, 32, 6, (99.0, 150.0).into()), None);
        assert_eq!((step(None, true, 6), step(None, false, 6), step(Some(5), true, 6), step(Some(0), false, 6)), (0, 5, 0, 5));
        assert_eq!(MenuKey::of(Keysym::Escape), Some(MenuKey::Close));
        assert_eq!(MenuKey::of(Keysym::a), None);
        // every entry is a button there is
        assert!(ENTRIES.iter().all(|n| buttons::named(n).is_some()));
    }

    #[test]
    fn the_corners_are_round_at_any_size() {
        for (radius, row, scale) in [(0, 20, 1), (10, 32, 2), (64, 64, 3), (64, 20, 1)] {
            let m = MenuMetrics { width: 140, row, text: 48, radius };
            let key = PictureKey { labels: ["x"; 6], selected: Some(5), metrics: m, light: false, scale };
            let (w, h) = (m.width * scale, (row * 6 + 2 * EDGE) * scale);
            let pixels = picture(None, &key, w, h);
            assert_eq!(pixels.len(), (w * h * 4) as usize);
            // the very corner is see-through when round, solid when square; the middle is solid
            assert_eq!(pixels[3] == 0, radius > 0);
            assert_eq!(pixels[((h / 2 * w + w / 2) * 4 + 3) as usize], 255);
        }
    }
}
