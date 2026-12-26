//! Snap layouts: a panel of the screen's layouts (two halves, two thirds and one third, one third and two thirds, three
//! columns, four quarters) opens by a window's maximise button when the pointer rests there (`HOVER`), or from Super+Z.
//! A click, or Enter on the marked zone, puts the window there, and snap assist then offers the free zones. A window
//! dragged to the top of the screen meets the same layouts as a bar to drop on. Like the window switcher the panel takes
//! no grab: while it is open no program gets the pointer, and its own keys are taken. It shows no window content.

use std::{cell::RefCell, time::Duration};

use smithay::{
    backend::{
        allocator::Fourcc,
        input::InputTime,
        renderer::{
            ImportAll, ImportMem,
            element::{Kind, memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement}},
        },
    },
    desktop::Window,
    output::Output,
    reexports::calloop::timer::{TimeoutAction, Timer},
    utils::{IsAlive, Logical, Point, Rectangle, Size, Transform},
    wayland::{compositor::with_states, shell::xdg::SurfaceCachedState},
};
use super::{
    Insets, Rgb, blend,
    menu::{MenuMetrics, rounded},
    switcher::SwitcherKey,
};
use crate::{
    render::{Drawn, Elements, Screen},
    state::State,
    windows::{self, Columns, Mode, Side, zone_rect},
};

/// Room round the thumbnails, and between them, in points.
const PAD: i32 = 8;
const THUMB_W: i32 = 96;
const THUMB_H: i32 = 60;
/// Room between the zones of a thumbnail.
const INSIDE: i32 = 2;
/// The bar: its top below the top edge of the screen, and the band a drag must reach to show it.
const BAR_TOP: i32 = 12;
const BAR_BAND: i32 = 96;
/// Room between the button a panel opens from and the panel.
const BY: i32 = 4;
/// Columns are offered only where a third of the screen is at least this wide.
const COLUMN_MIN: i32 = 320;
/// How long the pointer rests on a maximise button before its panel opens.
pub const HOVER: Duration = Duration::from_millis(400);

pub const HALVES: &[Mode] = &[Mode::Snapped(Side::Left), Mode::Snapped(Side::Right)];
const TWO_THIRDS_ONE_THIRD: &[Mode] = &[Mode::Columns(Columns::new(0, 1)), Mode::Columns(Columns::new(2, 2))];
const ONE_THIRD_TWO_THIRDS: &[Mode] = &[Mode::Columns(Columns::new(0, 0)), Mode::Columns(Columns::new(1, 2))];
const THREE_COLUMNS: &[Mode] = &[Mode::Columns(Columns::new(0, 0)), Mode::Columns(Columns::new(1, 1)), Mode::Columns(Columns::new(2, 2))];
pub const QUARTERS: &[Mode] = &[
    Mode::Snapped(Side::TopLeft),
    Mode::Snapped(Side::TopRight),
    Mode::Snapped(Side::BottomLeft),
    Mode::Snapped(Side::BottomRight),
];
/// The layouts, in the order the panel shows them.
pub const LAYOUTS: &[&[Mode]] = &[HALVES, TWO_THIRDS_ONE_THIRD, ONE_THIRD_TWO_THIRDS, THREE_COLUMNS, QUARTERS];

/// The layout snap assist offers after a half is snapped by a key or a drag. A quarter offers nothing, as it did before
/// the layouts (`free_half`): the quarters are offered only from the panel and the bar.
pub fn side_layout(side: Side) -> &'static [Mode] {
    match side {
        Side::Left | Side::Right => HALVES,
        _ => &[],
    }
}

/// Whether a window with `min` as its least size and `inset` as its frame fits in `zone` of `usable`. Columns also need
/// a third of the screen at least `COLUMN_MIN` wide: they are for wide screens only.
pub fn fits(zone: Mode, usable: Rectangle<i32, Logical>, gap: i32, inset: Insets, min: Size<i32, Logical>) -> bool {
    let third = zone_rect(usable, Mode::Columns(Columns::new(0, 0)), gap).size.w;
    if matches!(zone, Mode::Columns(_)) && third < COLUMN_MIN {
        return false;
    }
    let client = inset.inside(zone_rect(usable, zone, gap));
    client.size.w >= min.w && client.size.h >= min.h
}

/// Where a panel of `size` goes for its anchor (the button it opens from): under the anchor, or above it when there is
/// no room, and kept on the screen.
pub fn place_by(anchor: Rectangle<i32, Logical>, screen: Rectangle<i32, Logical>, size: Size<i32, Logical>) -> Point<i32, Logical> {
    let x = anchor.loc.x.min(screen.loc.x + screen.size.w - size.w).max(screen.loc.x);
    let below = anchor.loc.y + anchor.size.h + BY;
    let y = if below + size.h <= screen.loc.y + screen.size.h { below } else { (anchor.loc.y - BY - size.h).max(screen.loc.y) };
    (x, y).into()
}

/// One zone on a strip: where it is drawn (relative to the strip) and what it puts a window in.
#[derive(Debug, Clone, Copy)]
pub struct Zone {
    pub mode: Mode,
    pub layout: &'static [Mode],
    rel: Rectangle<i32, Logical>,
}

/// What a painted strip was made from: when any of it changes the picture is painted again.
type Look = (Option<usize>, bool, i32);

/// A row of layout thumbnails, with the zones a window may take in them. It is the panel, or the bar at the top of the
/// screen while a window is dragged.
pub struct Strip {
    /// Where the strip is, on the desktop.
    pub area: Rectangle<i32, Logical>,
    /// The thumbnails, relative to the strip.
    thumbs: Vec<Rectangle<i32, Logical>>,
    zones: Vec<Zone>,
    /// The zone marked: under the pointer, or chosen by a key.
    pub selected: Option<usize>,
    picture: RefCell<Option<(Look, MemoryRenderBuffer)>>,
}

impl Strip {
    fn at(&self, zone: &Zone) -> Rectangle<i32, Logical> {
        Rectangle::new(self.area.loc + zone.rel.loc, zone.rel.size)
    }

    /// The zone under a point.
    pub fn zone_at(&self, pos: Point<f64, Logical>) -> Option<usize> {
        self.zones.iter().position(|z| self.at(z).to_f64().contains(pos))
    }

    pub fn zone(&self, i: usize) -> Option<Zone> {
        self.zones.get(i).copied()
    }

    /// Tab and the arrows: the next zone or the one before, going round. From none, the first or the last.
    fn step(&mut self, key: SwitcherKey) {
        let n = self.zones.len();
        if n == 0 {
            self.selected = None;
            return;
        }
        self.selected = Some(match (self.selected, key) {
            (None, SwitcherKey::Previous | SwitcherKey::Up) => n - 1,
            (None, _) => 0,
            (Some(i), SwitcherKey::Previous | SwitcherKey::Up) => (i + n - 1) % n,
            (Some(i), _) => (i + 1) % n,
        });
    }
}

/// The panel of one window. Opened by Super+Z it takes the keys, and goes with the window's focus. Opened by a rest on the
/// maximise button it leaves the keyboard where it is: any key closes it and goes on to its program, and so does moving
/// away. A click elsewhere and the lock close both.
pub struct Picker {
    pub window: Window,
    pub strip: Strip,
    pub by_key: bool,
    /// The button it opened from.
    anchor: Rectangle<i32, Logical>,
}

/// How far from the panel and its button the pointer may go before a panel opened by resting closes.
const LEAVE: i32 = 24;

/// Whether a pointer at `at` is still by the button or the panel, or on the way from one to the other.
fn stays_by(anchor: Rectangle<i32, Logical>, panel: Rectangle<i32, Logical>, at: Point<f64, Logical>) -> bool {
    let both = anchor.merge(panel);
    let wide = Rectangle::new((both.loc.x - LEAVE, both.loc.y - LEAVE).into(), (both.size.w + 2 * LEAVE, both.size.h + 2 * LEAVE).into());
    wide.to_f64().contains(at)
}

/// The smallest size a window's program asks for (zero when it asks for none).
pub(super) fn min_size(window: &Window) -> Size<i32, Logical> {
    let Some(toplevel) = window.toplevel() else { return Size::default() };
    with_states(toplevel.wl_surface(), |states| {
        let mut cached = states.cached_state.get::<SurfaceCachedState>();
        cached.current().min_size
    })
}

fn scaled(r: Rectangle<i32, Logical>, s: f32) -> (f32, f32, f32, f32) {
    (r.loc.x as f32 * s, r.loc.y as f32 * s, r.size.w as f32 * s, r.size.h as f32 * s)
}

impl State {
    /// The zones a window can take in `usable`, in the layouts that have any, as a strip whose top left is `origin`.
    fn strip_for(&self, window: &Window, usable: Rectangle<i32, Logical>, origin: Point<i32, Logical>) -> Option<Strip> {
        let min = min_size(window);
        let gap = self.frames.metrics.gap;
        let mut thumbs = Vec::new();
        let mut zones = Vec::new();
        for &layout in LAYOUTS {
            let fitting: Vec<Mode> = layout.iter().copied().filter(|z| fits(*z, usable, gap, self.insets(window, *z), min)).collect();
            if fitting.is_empty() {
                continue;
            }
            let at = thumbs.len() as i32;
            let thumb = Rectangle::new((PAD + at * (THUMB_W + PAD), PAD).into(), (THUMB_W, THUMB_H).into());
            thumbs.push(thumb);
            zones.extend(fitting.into_iter().map(|mode| Zone { mode, layout, rel: zone_rect(thumb, mode, INSIDE) }));
        }
        if thumbs.is_empty() {
            return None;
        }
        let n = thumbs.len() as i32;
        let size: Size<i32, Logical> = ((n * (THUMB_W + PAD)) + PAD, THUMB_H + 2 * PAD).into();
        Some(Strip { area: Rectangle::new(origin, size), thumbs, zones, selected: None, picture: RefCell::default() })
    }

    /// The maximise button's place of a window on the screen, if it has one.
    fn maximise_rect(&self, window: &Window) -> Option<Rectangle<i32, Logical>> {
        self.frame_of(window).and_then(|f| f.buttons.iter().find(|(b, _)| b.name == "maximise").map(|(_, r)| *r))
    }

    /// Opens the panel for a window: by `anchor` (its maximise button), or else at the window's top left corner.
    pub fn open_layouts(&mut self, window: Window, anchor: Option<Rectangle<i32, Logical>>, by_key: bool) {
        if !self.config.windows.snap_layouts() || self.lock.locked || self.layouts.is_some() || self.switcher.is_some() || self.overview.is_some() {
            return;
        }
        if self.choosing() || self.displays.is_some() || self.window_menu.is_some() || self.key_move.is_some() {
            return;
        }
        // not while something is dragged, or a button is held on a frame
        if self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) {
            return;
        }
        if !window.alive() || windows::mode(&window) == Mode::Fullscreen {
            return;
        }
        let Some(at) = self.space.element_location(&window) else { return };
        let Some(output) = self.output_for(&window) else { return };
        let Some(screen) = self.space.output_geometry(&output) else { return };
        let usable = self.usable(&output);
        let Some(mut strip) = self.strip_for(&window, usable, Point::default()) else { return };
        let anchor = anchor.unwrap_or(Rectangle::new(at, Size::default()));
        strip.area.loc = place_by(anchor, screen, strip.area.size);
        // for the journal (and the VM test): where the panel is and where each zone is
        eprintln!("layouts: opened from {} {} {} {}", anchor.loc.x, anchor.loc.y, anchor.size.w, anchor.size.h);
        for (i, zone) in strip.zones.iter().enumerate() {
            let r = strip.at(zone);
            eprintln!("layouts: zone {i} {:?} at {} {} {} {}", zone.mode, r.loc.x, r.loc.y, r.size.w, r.size.h);
        }
        self.dismiss_popups();
        if by_key {
            self.focus_window(&window);
        }
        self.layouts = Some(Picker { window, strip, by_key, anchor });
        // the program under the pointer loses it
        self.pointer_to(self.pointer_location, InputTime::now());
    }

    /// The pointer moved: resting on a maximise button for `HOVER` opens the panel by it. Moving on, or off, starts the
    /// wait again.
    pub fn maximise_hover(&mut self) {
        if !self.config.windows.snap_layouts() || self.overview.is_some() {
            return;
        }
        let now = self.maximise_at(self.pointer_location);
        if self.frames.hover.as_ref().map(|(w, _)| w) == now.as_ref() {
            return;
        }
        self.frames.hovers += 1;
        let id = self.frames.hovers;
        self.frames.hover = now.map(|w| (w, id));
        if self.frames.hover.is_none() {
            return;
        }
        let added = self.handle.insert_source(Timer::from_duration(HOVER), move |_, _, state| {
            // the rest stays noted until the pointer leaves, so that a panel closed under it does not open again
            let rested = state.frames.hover.as_ref().filter(|(_, h)| *h == id).map(|(w, _)| w.clone());
            if let Some(window) = rested {
                state.hover_opened(window);
            }
            TimeoutAction::Drop
        });
        if let Err(e) = added {
            eprintln!("zohara-session: resting on a maximise button will not open the layouts: {e}");
        }
    }

    /// The rest on a maximise button was long enough, and the pointer is still there.
    fn hover_opened(&mut self, window: Window) {
        if self.maximise_at(self.pointer_location).as_ref() != Some(&window) {
            return;
        }
        if self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) {
            return;
        }
        let anchor = self.maximise_rect(&window);
        self.open_layouts(window, anchor, false);
    }

    /// Super+Z: the panel for the window in use, with its first zone marked. Pressed again it closes.
    pub fn snap_layouts_by_key(&mut self) {
        if self.close_layouts() {
            return;
        }
        let Some(window) = self.focused_window() else { return };
        let anchor = self.maximise_rect(&window);
        self.open_layouts(window, anchor, true);
        if let Some(p) = self.layouts.as_mut() {
            p.strip.selected = Some(0);
        }
    }

    /// Closes the panel. True when it was open.
    pub fn close_layouts(&mut self) -> bool {
        if self.layouts.take().is_none() {
            return false;
        }
        eprintln!("layouts: closed");
        if !self.lock.locked {
            self.pointer_to(self.pointer_location, InputTime::now());
        }
        true
    }

    /// Puts the panel's window in zone `i` of its layout, and closes the panel.
    fn choose_layout(&mut self, i: usize) {
        let Some(picker) = self.layouts.take() else { return };
        if !self.lock.locked {
            self.pointer_to(self.pointer_location, InputTime::now());
        }
        let Some(zone) = picker.strip.zone(i) else { return };
        eprintln!("layouts: chose {:?}", zone.mode);
        if picker.window.alive() && self.space.element_location(&picker.window).is_some() {
            // in front, or it could land under another window and not be seen
            self.focus_window(&picker.window);
            self.snap_zone(&picker.window, zone.mode, zone.layout);
        }
    }

    /// Arrows and Tab move the mark, Enter chooses it, Escape gives up (`Shortcut::Layout`).
    pub fn layout_key(&mut self, key: SwitcherKey) {
        match key {
            SwitcherKey::Next | SwitcherKey::Previous | SwitcherKey::Up | SwitcherKey::Down => {
                if let Some(p) = self.layouts.as_mut() {
                    p.strip.step(key);
                }
            }
            SwitcherKey::Confirm => {
                if let Some(i) = self.layouts.as_ref().and_then(|p| p.strip.selected) {
                    self.choose_layout(i);
                }
            }
            SwitcherKey::Cancel | SwitcherKey::Close => {
                self.close_layouts();
            }
        }
    }

    /// A pointer button while the panel is open: a press on a zone chooses it, a press elsewhere closes the panel and
    /// counts as usual. True when the button is the panel's, so that no program gets it or its release.
    pub fn layout_button(&mut self, code: u32, pressed: bool) -> bool {
        if !pressed {
            if self.swallowed_button == Some(code) {
                self.swallowed_button = None;
                return true;
            }
            return false;
        }
        let Some(picker) = self.layouts.as_ref() else { return false };
        let at = self.pointer_location;
        let (inside, zone) = (picker.strip.area.to_f64().contains(at), picker.strip.zone_at(at));
        if !inside {
            self.close_layouts();
            return false;
        }
        if let Some(i) = zone {
            self.choose_layout(i);
        }
        self.swallowed_button = Some(code);
        true
    }

    /// A finger put down while the panel is open: a tap on a zone chooses it. True when the finger is the panel's.
    pub fn layout_touch(&mut self, at: Point<f64, Logical>) -> bool {
        let Some(picker) = self.layouts.as_ref() else { return false };
        let (inside, zone) = (picker.strip.area.to_f64().contains(at), picker.strip.zone_at(at));
        if !inside {
            self.close_layouts();
            return false;
        }
        if let Some(i) = zone {
            self.choose_layout(i);
        }
        true
    }

    /// The pointer moved over the panel: the zone under it is the one marked.
    pub fn layout_motion(&mut self, to: Point<f64, Logical>) {
        if let Some(p) = self.layouts.as_mut() {
            if let Some(i) = p.strip.zone_at(to) {
                p.strip.selected = Some(i);
            }
        }
    }

    /// Called every round: the panel goes with the lock, with its window (when that is gone, not in use, or off the
    /// screens). A bar left by a drag that ended some other way goes too.
    pub fn check_layouts(&mut self) {
        let dragging = self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) || self.seat.get_touch().is_some_and(|t| t.is_grabbed());
        if !dragging {
            self.layout_bar = None;
        }
        let Some(picker) = self.layouts.as_ref() else { return };
        let gone = self.lock.locked
            || !picker.window.alive()
            || (picker.by_key && self.focused_window().as_ref() != Some(&picker.window))
            || (!picker.by_key && !stays_by(picker.anchor, picker.strip.area, self.pointer_location))
            || self.space.element_location(&picker.window).is_none();
        if gone {
            self.close_layouts();
        }
    }

    /// The zone of the bar at the top under a dragged window's pointer, with its layout.
    pub fn bar_zone(&self, window: &Window, output: &Output, at: Point<f64, Logical>) -> Option<(Mode, &'static [Mode])> {
        let strip = self.bar_strip(window, output, at)?;
        let zone = strip.zone(strip.zone_at(at)?)?;
        Some((zone.mode, zone.layout))
    }

    /// The layouts bar for a window dragged to `at` on `output`: centred at the top of the screen, when the pointer is
    /// in the top band of it.
    pub fn bar_strip(&self, window: &Window, output: &Output, at: Point<f64, Logical>) -> Option<Strip> {
        if !self.config.windows.snap_layouts() {
            return None;
        }
        let usable = self.usable(output);
        if at.y > f64::from(usable.loc.y + BAR_BAND) {
            return None;
        }
        let mut strip = self.strip_for(window, usable, Point::default())?;
        strip.area.loc = (usable.loc.x + (usable.size.w - strip.area.size.w) / 2, usable.loc.y + BAR_TOP).into();
        strip.selected = strip.zone_at(at);
        Some(strip)
    }
}

/// The panel and the bar, when they are up. Nothing is drawn while the screen is locked.
pub fn draw<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    if state.lock.locked {
        return;
    }
    if let Some(p) = &state.layouts {
        draw_strip(renderer, state, screen, out, &p.strip);
    }
    if let Some(bar) = &state.layout_bar {
        draw_strip(renderer, state, screen, out, bar);
    }
}

fn draw_strip<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>, strip: &Strip)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    if !screen.area.overlaps(strip.area) {
        return;
    }
    let scale = screen.scale.ceil() as i32;
    let look: Look = (strip.selected, state.frames.metrics.light, scale);
    let mut kept = strip.picture.borrow_mut();
    if kept.as_ref().is_none_or(|(old, _)| *old != look) {
        let (w, h) = (strip.area.size.w * scale, strip.area.size.h * scale);
        let pixels = paint(strip, state.frames.metrics.menu, look.1, scale, (w, h));
        let buffer = MemoryRenderBuffer::from_slice(&pixels, Fourcc::Argb8888, (w, h), scale, Transform::Normal, None);
        *kept = Some((look, buffer));
    }
    let Some((_, buffer)) = kept.as_ref() else { return };
    let at = (strip.area.loc - screen.area.loc).to_f64().to_physical(screen.scale);
    if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(renderer, at, buffer, None, None, None, Kind::Unspecified) {
        out.push(Elements::Picture(e));
    }
}

/// Fills a rounded rectangle, `(x, y, w, h)` in pixels, of `colour` over `pixels` (`width` by `height`).
fn fill(pixels: &mut [u8], (width, height): (i32, i32), (x, y, w, h): (f32, f32, f32, f32), colour: Rgb, radius: f32) {
    for py in (y.floor() as i32).max(0)..((y + h).ceil() as i32).min(height) {
        for px in (x.floor() as i32).max(0)..((x + w).ceil() as i32).min(width) {
            let p = (px as f32 + 0.5, py as f32 + 0.5);
            blend(pixels, width, px, py, colour, rounded(p, (x, y, w, h), radius));
        }
    }
}

/// The pixels of a strip: a box with rounded corners, a thumbnail of each layout and its zones, the marked zone lit.
/// `scale` is the interface scale the metrics are multiplied by.
fn paint(strip: &Strip, metrics: MenuMetrics, light: bool, scale: i32, (width, height): (i32, i32)) -> Vec<u8> {
    let (ground, line, zone, lit): (Rgb, Rgb, Rgb, Rgb) = if light {
        ([244, 245, 248], [180, 185, 200], [196, 202, 220], [56, 120, 230])
    } else {
        ([38, 40, 58], [70, 74, 104], [92, 98, 136], [70, 130, 230])
    };
    let s = scale as f32;
    let mut pixels = vec![0u8; width.max(0) as usize * height.max(0) as usize * 4];
    let radius = metrics.radius as f32 * s;
    fill(&mut pixels, (width, height), (0.0, 0.0, width as f32, height as f32), line, radius);
    fill(&mut pixels, (width, height), (s, s, width as f32 - 2.0 * s, height as f32 - 2.0 * s), ground, radius - s);
    for thumb in &strip.thumbs {
        fill(&mut pixels, (width, height), scaled(*thumb, s), line, 6.0 * s);
    }
    for (i, z) in strip.zones.iter().enumerate() {
        let colour = if strip.selected == Some(i) { lit } else { zone };
        fill(&mut pixels, (width, height), scaled(z.rel, s), colour, 3.0 * s);
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui_sizes::WindowMenuSizes;

    fn screen() -> Rectangle<i32, Logical> {
        Rectangle::new((0, 0).into(), (1920, 1000).into())
    }

    #[test]
    fn a_panel_opened_by_resting_stays_while_the_pointer_is_near() {
        let (button, panel) = (Rectangle::new((600, 40).into(), (30, 30).into()), Rectangle::new((600, 78).into(), (500, 76).into()));
        for near in [(615.0, 55.0), (615.0, 74.0), (1090.0, 150.0), (590.0, 60.0)] {
            assert!(stays_by(button, panel, near.into()), "{near:?}");
        }
        for away in [(615.0, 300.0), (400.0, 55.0), (1200.0, 100.0)] {
            assert!(!stays_by(button, panel, away.into()), "{away:?}");
        }
    }

    #[test]
    fn the_layouts_are_the_five_asked_for() {
        assert_eq!(LAYOUTS.len(), 5);
        assert_eq!(LAYOUTS[0], HALVES);
        assert_eq!(LAYOUTS[4], QUARTERS);
        assert_eq!(LAYOUTS[3].len(), 3, "three columns");
    }

    #[test]
    fn a_half_offers_the_halves_and_a_quarter_offers_nothing() {
        assert_eq!(side_layout(Side::Right), HALVES);
        assert!(side_layout(Side::BottomLeft).is_empty(), "a quarter from a key offers nothing");
    }

    #[test]
    fn the_zones_of_a_layout_do_not_overlap() {
        for layout in LAYOUTS {
            for (i, a) in layout.iter().enumerate() {
                for b in &layout[i + 1..] {
                    assert!(!zone_rect(screen(), *a, 8).overlaps(zone_rect(screen(), *b, 8)), "{a:?} and {b:?}");
                }
            }
        }
    }

    #[test]
    fn a_zone_fits_a_window_that_has_its_least_size_and_its_frame() {
        let none = Insets::default();
        assert!(fits(Mode::Snapped(Side::Left), screen(), 8, none, Size::from((0, 0))));
        // a half of 1920 with a gap of 8 is 948 wide
        assert!(fits(Mode::Snapped(Side::Left), screen(), 8, none, (948, 0).into()));
        assert!(!fits(Mode::Snapped(Side::Left), screen(), 8, none, (949, 0).into()));
        // a title bar of 30 takes 30 from a half of 984 high
        let title = Insets { left: 0, top: 30, right: 0, bottom: 0 };
        assert!(fits(Mode::Snapped(Side::Left), screen(), 8, title, (0, 954).into()));
        assert!(!fits(Mode::Snapped(Side::Left), screen(), 8, title, (0, 955).into()));
    }

    #[test]
    fn columns_need_a_wide_screen() {
        let narrow = Rectangle::new((0, 0).into(), (800, 600).into());
        let none = Insets::default();
        assert!(!fits(Mode::Columns(Columns::new(0, 0)), narrow, 8, none, Size::from((0, 0))), "a third of 800 is 256");
        assert!(fits(Mode::Snapped(Side::Left), narrow, 8, none, Size::from((0, 0))), "halves still fit");
        assert!(fits(Mode::Columns(Columns::new(0, 0)), screen(), 8, none, Size::from((0, 0))));
    }

    #[test]
    fn the_panel_goes_under_its_button_or_above_when_there_is_no_room() {
        let screen = Rectangle::new((0, 0).into(), (1000, 800).into());
        let size: Size<i32, Logical> = (300, 100).into();
        let button = Rectangle::new((400, 10).into(), (30, 30).into());
        assert_eq!(place_by(button, screen, size), Point::from((400, 44)));
        let low = Rectangle::new((400, 760).into(), (30, 30).into());
        assert_eq!(place_by(low, screen, size), Point::from((400, 656)), "above, as there is no room below");
        let right = Rectangle::new((980, 10).into(), (30, 30).into());
        assert_eq!(place_by(right, screen, size).x, 700, "kept on the screen");
    }

    #[test]
    fn zones_are_found_by_point_and_the_mark_goes_round_with_the_keys() {
        let zone = |mode, x| Zone { mode, layout: HALVES, rel: Rectangle::new((x, 8).into(), (50, 60).into()) };
        let mut strip = Strip {
            area: Rectangle::new((100, 100).into(), (300, 76).into()),
            thumbs: vec![],
            zones: vec![zone(Mode::Snapped(Side::Left), 10), zone(Mode::Snapped(Side::Right), 70)],
            selected: None,
            picture: RefCell::default(),
        };
        assert_eq!(strip.zone_at((120.0, 120.0).into()), Some(0));
        assert_eq!(strip.zone_at((165.0, 120.0).into()), None, "between the zones");
        assert_eq!(strip.zone_at((190.0, 120.0).into()), Some(1));
        assert_eq!(strip.zone_at((190.0, 50.0).into()), None, "above the strip");
        strip.step(SwitcherKey::Next);
        assert_eq!(strip.selected, Some(0));
        strip.step(SwitcherKey::Next);
        assert_eq!(strip.selected, Some(1));
        strip.step(SwitcherKey::Next);
        assert_eq!(strip.selected, Some(0), "round at the end");
        strip.step(SwitcherKey::Previous);
        assert_eq!(strip.selected, Some(1));
        strip.selected = None;
        strip.step(SwitcherKey::Previous);
        assert_eq!(strip.selected, Some(1), "back from none is the last");
    }

    #[test]
    fn the_strip_is_painted_at_the_size_it_has() {
        let zone = Zone { mode: Mode::Snapped(Side::Left), layout: HALVES, rel: Rectangle::new((10, 8).into(), (40, 40).into()) };
        let strip = Strip {
            area: Rectangle::new((0, 0).into(), (120, 76).into()),
            thumbs: vec![Rectangle::new((8, 8).into(), (96, 60).into())],
            zones: vec![zone],
            selected: Some(0),
            picture: RefCell::default(),
        };
        let metrics = MenuMetrics::from(&WindowMenuSizes::default());
        for scale in [1, 2] {
            let (w, h) = (120 * scale, 76 * scale);
            let pixels = paint(&strip, metrics, false, scale, (w, h));
            assert_eq!(pixels.len(), (w * h * 4) as usize);
            // the marked zone is lit: its middle is the accent colour (blue first in each pixel), not the zone's grey
            let at = |x: i32, y: i32| ((y * w + x) * 4) as usize;
            let mid = at(30 * scale, 28 * scale);
            assert_eq!(pixels[mid], 230, "the accent blue");
            assert_eq!(pixels[mid + 2], 70, "the dark accent red");
            assert_eq!(pixels[mid + 3], 255);
        }
    }
}
