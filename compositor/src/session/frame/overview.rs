//! The overview (Super+W, or a corner): the windows of this desktop, on each screen, shrink into a grid of live pictures,
//! each with its title, and a strip above them shows the desktops by name. Choosing a picture (Return, Enter or a click)
//! goes to that window; the arrows and Tab move the mark; Delete, the small cross or a middle click closes a window; a
//! window dragged onto a desktop of the strip goes there; a desktop dragged onto another takes its place; a click on a desktop goes there. Escape or Super+W again leaves
//! everything as it was. Nothing is typed into a program while it is open, and it never opens on the lock screen.
//!
//! With the cube there is also a panel down the left (`side_panel.rs`): every open window of every desktop, by desktop.
//!
//! It takes no grab, like the window switcher: the keys and clicks are its own, and no program gets the pointer. The
//! windows are drawn shrunk, not copied, so their pictures are as live as they are on the desktop. The strip shows each
//! desktop small in the same way, with the windows where they are on it.

use std::{
    any::Any,
    cell::RefCell,
    ops::Range,
    time::{Duration, Instant},
};

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            Color32F, ContextId, ImportAll, ImportMem, Texture,
            element::{
                AsRenderElements, Id, Kind,
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
                solid::SolidColorRenderElement,
                surface::WaylandSurfaceRenderElement,
                texture::TextureRenderElement,
                utils::RescaleRenderElement,
            },
            utils::CommitCounter,
        },
    },
    desktop::Window,
    backend::input::TouchSlot,
    input::keyboard::keysyms as xkb,
    output::Output,
    reexports::{calloop::timer::{TimeoutAction, Timer}, wayland_server::protocol::wl_buffer::WlBuffer},
    utils::{IsAlive, Logical, Physical, Point, Rectangle, Scale, Size, Transform},
};

use super::{
    menu::rounded,
    picture::{Rgb, blend},
    side_panel::{self, Spot},
    switcher::title_of,
};
use crate::{
    animation,
    config::StripAt,
    desktops::MOST_NAME,
    render::{Drawn, Elements, Screen},
    state::State,
    toplevel_icon::icon_of,
    windows,
};

type Rect = Rectangle<i32, Logical>;

const BTN_LEFT: u32 = 0x110;
const BTN_MIDDLE: u32 = 0x112;
/// Room above each picture for its title, in points.
pub const LABEL: i32 = 22;
/// Between the pictures, and between the desktops of the strip.
const GAP: i32 = 12;
/// Between the screen's edge and the strip and the grid.
const MARGIN: i32 = 12;
/// The height of the strip of desktops, the room for the name at its foot, and round the small picture above it.
const STRIP: i32 = 96;
const NAME_BAND: i32 = 22;
const INSET: i32 = 5;
/// The widest a desktop of the strip is, and the room between them.
const STRIP_TILE: i32 = 200;
const STRIP_GAP: i32 = 8;
/// The side of the cross that closes a window.
const CROSS: i32 = 14;

/// The overview's sizes at a text size (`text_size`): the title above each picture, the strip of desktops, its names and
/// the widest desktop grow with the text. At 1 they are the sizes above.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    pub label: i32,
    pub strip: i32,
    pub name: i32,
    pub tile: i32,
    /// The text's size in points, before the interface scale.
    pub text: f32,
}

impl Band {
    pub fn at(text: f64) -> Self {
        let grow = |v: i32| (f64::from(v) * text).round() as i32;
        Self { label: grow(LABEL), strip: grow(STRIP), name: grow(NAME_BAND), tile: grow(STRIP_TILE), text: (f64::from(TEXT) * text) as f32 }
    }
}

/// The cross that removes an empty desktop from the strip.
const STRIP_CROSS: i32 = 12;

/// How long a tap on a desktop waits for a second one, which makes it a rename.
const DOUBLE: Duration = Duration::from_millis(350);
/// Room round a picture inside its overlay, for the frame of the chosen one.
const RING: i32 = 2;
/// The title's size in points, before the interface scale.
const TEXT: f32 = 13.0;
/// The title a window has when Smithay has none (`switcher::title_of`).
const UNTITLED: &str = "Untitled";
/// The longest title shown, in characters: a program may name itself as it likes.
const TITLE_MAX: usize = 80;
/// How far a press may move before it is a drag, in points.
const DRAG: f64 = 6.0;

/// One window's place in the grid: its title and picture together, and the picture alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub cell: Rect,
    pub picture: Rect,
}

/// The grid: how many columns, and where each window goes (in the order given).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arranged {
    pub cols: usize,
    pub cells: Vec<Cell>,
}

/// The largest size that a window of `size` can have in `room` and keep its proportions. A window is never shown larger
/// than it is.
pub fn fit(size: Size<i32, Logical>, room: Size<i32, Logical>) -> Size<i32, Logical> {
    let (sw, sh) = (f64::from(size.w.max(1)), f64::from(size.h.max(1)));
    let scale = (f64::from(room.w.max(0)) / sw).min(f64::from(room.h.max(0)) / sh).min(1.0);
    ((sw * scale).floor() as i32, (sh * scale).floor() as i32).into()
}

/// The size of a picture's cell in a grid of `cols` by `rows`, without its title: `None` when it has no room.
fn cell_size(area: Size<i32, Logical>, cols: usize, rows: usize, label: i32) -> Option<(i32, i32)> {
    let (cols, rows) = (cols as i32, rows as i32);
    let w = (area.w - (cols - 1) * GAP) / cols;
    let h = (area.h - (rows - 1) * GAP) / rows - label;
    (w > 0 && h > 0).then_some((w, h))
}

/// Lays `sizes` out in `area`: as many columns as make the pictures largest together. Each picture keeps its proportions
/// and is centred in its cell, the cells never overlap and lie inside `area`, and a short last row is centred. `None` when
/// there is no room for them at all.
pub fn arrange(area: Rect, sizes: &[Size<i32, Logical>], band: Band) -> Option<Arranged> {
    let n = sizes.len();
    if n == 0 {
        return Some(Arranged { cols: 1, cells: Vec::new() });
    }
    let mut best: Option<(f64, usize)> = None;
    for cols in 1..=n {
        let rows = n.div_ceil(cols);
        let Some((w, h)) = cell_size(area.size, cols, rows, band.label) else { continue };
        let score: f64 = sizes
            .iter()
            .map(|s| {
                let f = fit(*s, (w, h).into());
                f64::from(f.w) * f64::from(f.h)
            })
            .sum();
        if best.is_none_or(|(b, _)| score > b) {
            best = Some((score, cols));
        }
    }
    let cols = best?.1;
    let rows = n.div_ceil(cols);
    let (cw, ch) = cell_size(area.size, cols, rows, band.label)?;
    let total = rows as i32 * (ch + band.label) + (rows as i32 - 1) * GAP;
    let top = area.loc.y + (area.size.h - total) / 2;
    let mut cells = Vec::with_capacity(n);
    for row in 0..rows {
        let in_row = (n - row * cols).min(cols);
        let row_w = in_row as i32 * cw + (in_row as i32 - 1) * GAP;
        let left = area.loc.x + (area.size.w - row_w) / 2;
        let y = top + row as i32 * (ch + band.label + GAP);
        for col in 0..in_row {
            let x = left + col as i32 * (cw + GAP);
            let f = fit(sizes[row * cols + col], (cw, ch).into());
            let cell = Rectangle::new((x, y).into(), (cw, ch + band.label).into());
            let picture = Rectangle::new((x + (cw - f.w) / 2, y + band.label + (ch - f.h) / 2).into(), f);
            cells.push(Cell { cell, picture });
        }
    }
    Some(Arranged { cols, cells })
}

/// The desktops of the strip, side by side and centred in `area`.
pub fn desktop_tiles(area: Rect, count: usize, tile: i32) -> Vec<Rect> {
    if count == 0 {
        return Vec::new();
    }
    let n = count as i32;
    let w = ((area.size.w - (n - 1) * STRIP_GAP) / n).clamp(0, tile);
    let row = n * w + (n - 1) * STRIP_GAP;
    let left = area.loc.x + (area.size.w - row) / 2;
    (0..n).map(|i| Rectangle::new((left + i * (w + STRIP_GAP), area.loc.y).into(), (w, area.size.h).into())).collect()
}

/// The desktops one under another, centred in `area`: each `tile` wide, and lower the more there are.
pub fn desktop_column(area: Rect, count: usize, tile: i32, height: i32) -> Vec<Rect> {
    if count == 0 {
        return Vec::new();
    }
    let n = count as i32;
    let h = ((area.size.h - (n - 1) * STRIP_GAP) / n).clamp(0, height);
    let column = n * h + (n - 1) * STRIP_GAP;
    let top = area.loc.y + (area.size.h - column) / 2;
    (0..n).map(|i| Rectangle::new((area.loc.x, top + i * (h + STRIP_GAP)).into(), (tile.min(area.size.w), h).into())).collect()
}

/// The strip of desktops down the left of `usable` or along its top, and the grid of windows in the rest.
pub fn split(usable: Rect, desktops: usize, band: Band, at: StripAt) -> (Vec<Rect>, Rect) {
    let width = usable.size.w - 2 * MARGIN;
    let top = usable.loc.y + MARGIN;
    if at == StripAt::Side {
        let height = usable.size.h - 2 * MARGIN;
        let side = band.tile.min(width / 4);
        // the picture keeps the screen's shape, with the name under it
        let tile = (side - 2 * INSET) * usable.size.h / usable.size.w.max(1) + band.name + 2 * INSET;
        let strip = desktop_column(Rectangle::new((usable.loc.x + MARGIN, top).into(), (side, height).into()), desktops, side, tile);
        let grid = Rectangle::new((usable.loc.x + side + 2 * MARGIN, top).into(), (width - side - MARGIN, height).into());
        return (strip, grid);
    }
    let strip = desktop_tiles(Rectangle::new((usable.loc.x + MARGIN, top).into(), (width, band.strip).into()), desktops, band.tile);
    let grid_top = top + band.strip + MARGIN;
    let grid_h = usable.loc.y + usable.size.h - MARGIN - grid_top;
    (strip, Rectangle::new((usable.loc.x + MARGIN, grid_top).into(), (width, grid_h).into()))
}

/// The part of `usable` along its bottom where the cube's windows stand: under the cube, above the bar.
pub fn tray(usable: Rect) -> Rect {
    let height = usable.size.h / 5;
    Rectangle::new((usable.loc.x + MARGIN, usable.loc.y + usable.size.h - height - MARGIN / 2).into(), (usable.size.w - 2 * MARGIN, height).into())
}

/// The size a dragged picture shrinks to: it fits a desktop of the strip, so that it can be seen where it goes.
pub fn carried(picture: Size<i32, Logical>, band: Band) -> Size<i32, Logical> {
    fit(picture, (band.tile * 3 / 5, (band.strip - band.name) * 4 / 5).into())
}

/// Where a picture is between `from` and `to`, `p` of the way (0 to 1).
pub fn between(from: Rect, to: Rect, p: f64) -> Rect {
    let p = p.clamp(0.0, 1.0);
    let mix = |a: i32, b: i32| (f64::from(a) + f64::from(b - a) * p).round() as i32;
    Rectangle::new((mix(from.loc.x, to.loc.x), mix(from.loc.y, to.loc.y)).into(), (mix(from.size.w, to.size.w), mix(from.size.h, to.size.h)).into())
}

/// The cross that closes a window, in the top right of its title.
pub fn cross_at(picture: Rect, label: i32) -> Rect {
    Rectangle::new((picture.loc.x + picture.size.w - CROSS - 4, picture.loc.y - label + (label - CROSS) / 2).into(), (CROSS, CROSS).into())
}

/// The cross that removes an empty desktop: in the top right corner of its place in the strip.
fn strip_cross_at(tile: Rect) -> Rect {
    Rectangle::new((tile.loc.x + tile.size.w - STRIP_CROSS - 3, tile.loc.y + 3).into(), (STRIP_CROSS, STRIP_CROSS).into())
}

/// The title of a window as shown: its control characters become spaces and it is shortened.
pub fn clean_title(title: &str) -> String {
    title.chars().take(TITLE_MAX).map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// The keys the open overview takes for itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverviewKey {
    /// Tab: the next window, going round.
    Next,
    /// Shift+Tab: the one before.
    Previous,
    Left,
    Right,
    Up,
    Down,
    /// Return: goes to the marked window.
    Choose,
    /// Delete: closes the marked window.
    Close,
    /// Escape: leaves the overview as it was (while a desktop is being renamed: gives the rename up).
    Cancel,
    /// A typed character: only a desktop being renamed takes it.
    Text(char),
    /// Backspace: the last character of a name being typed.
    Backspace,
}

impl OverviewKey {
    pub fn of(raw: u32, shift: bool) -> Option<Self> {
        Some(match raw {
            xkb::KEY_Tab if shift => Self::Previous,
            xkb::KEY_ISO_Left_Tab => Self::Previous,
            xkb::KEY_Tab => Self::Next,
            xkb::KEY_Left => Self::Left,
            xkb::KEY_Right => Self::Right,
            xkb::KEY_Up => Self::Up,
            xkb::KEY_Down => Self::Down,
            xkb::KEY_Return | xkb::KEY_KP_Enter => Self::Choose,
            xkb::KEY_Delete | xkb::KEY_KP_Delete => Self::Close,
            xkb::KEY_Escape => Self::Cancel,
            xkb::KEY_BackSpace => Self::Backspace,
            _ => return None,
        })
    }
}

/// Where the mark goes for a key: `view` are the windows of the screen the mark is on, `cols` the columns there, and
/// `len` all the windows.
pub fn move_mark(chosen: usize, key: OverviewKey, view: Range<usize>, cols: usize, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let chosen = chosen.min(len - 1);
    match key {
        OverviewKey::Next => (chosen + 1) % len,
        OverviewKey::Previous => (chosen + len - 1) % len,
        OverviewKey::Left if chosen > view.start => chosen - 1,
        OverviewKey::Right if chosen + 1 < view.end => chosen + 1,
        OverviewKey::Up if cols > 0 && chosen >= view.start + cols => chosen - cols,
        OverviewKey::Down if cols > 0 && chosen + cols < view.end => chosen + cols,
        _ => chosen,
    }
}

/// What a point on the overview is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aim {
    Nothing,
    /// A window's cell, by its index.
    Tile(usize),
    /// A window's close cross, by its index.
    Cross(usize),
    /// A desktop of the strip.
    Desktop(usize),
    /// The plus at the end of the strip: a new desktop.
    Add,
    /// The cross on an empty desktop of the strip.
    Remove(usize),
    /// A window of the side panel, by its index in the list.
    PanelRow(usize),
    /// A desktop's part of the side panel, by its place in the list.
    PanelGroup(usize),
    /// The rest of the side panel.
    Panel,
}

fn inside(r: Rect, pos: Point<f64, Logical>) -> bool {
    pos.x >= f64::from(r.loc.x) && pos.x < f64::from(r.loc.x + r.size.w) && pos.y >= f64::from(r.loc.y) && pos.y < f64::from(r.loc.y + r.size.h)
}

/// What a point is on. `strips` are (desktop, its place), `marks` the (what, place) of the plus and the crosses, and
/// `tiles` the (cross, cell) of each window. A mark is looked at first, then a desktop, then each window's cross before
/// its cell.
pub fn aim_at(pos: Point<f64, Logical>, strips: &[(usize, Rect)], marks: &[(Aim, Rect)], tiles: &[(Rect, Rect)]) -> Aim {
    if let Some((a, _)) = marks.iter().find(|(_, r)| inside(*r, pos)) {
        return *a;
    }
    if let Some((d, _)) = strips.iter().find(|(_, r)| inside(*r, pos)) {
        return Aim::Desktop(*d);
    }
    for (i, (cross, cell)) in tiles.iter().enumerate() {
        if inside(*cross, pos) {
            return Aim::Cross(i);
        }
        if inside(*cell, pos) {
            return Aim::Tile(i);
        }
    }
    Aim::Nothing
}

/// A press on the overview, kept until it is let go.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Press {
    code: u32,
    at: Point<f64, Logical>,
    aim: Aim,
    moved: bool,
    /// When it became a drag: the window shrinks from then.
    since: Instant,
    /// The finger that presses; None for the mouse.
    finger: Option<TouchSlot>,
    /// Where the hand was last: a finger lifts without saying where.
    last: Point<f64, Logical>,
    /// How far the side panel was scrolled at the press, and whether this press scrolls it.
    scrolled: i32,
    scrolls: bool,
}

impl Press {
    fn new(code: u32, at: Point<f64, Logical>, aim: Aim, scrolled: i32) -> Self {
        Self { code, at, aim, moved: false, since: Instant::now(), finger: None, last: at, scrolled, scrolls: false }
    }

    /// Whether this press, now that it moves to `to`, scrolls the side panel rather than carrying what was pressed: the
    /// panel's ground always, and a window of the panel under a finger that goes up or down.
    fn would_scroll(&self, to: Point<f64, Logical>) -> bool {
        match self.aim {
            Aim::Panel | Aim::PanelGroup(_) => true,
            Aim::PanelRow(_) => self.finger.is_some() && (to.y - self.at.y).abs() > (to.x - self.at.x).abs(),
            _ => false,
        }
    }
}

/// One screen's part of the overview.
pub struct View {
    output: Output,
    /// The whole screen, and the part bars leave free of it.
    area: Rect,
    usable: Rect,
    /// The strip of desktops, one place each (the plus is not one of them), and how many of them there are.
    strip: Vec<Rect>,
    desktops: usize,
    /// The plus at the end of the strip, when a desktop can be added.
    add: Option<Rect>,
    /// The crosses of the empty desktops that can go.
    crosses: Vec<(usize, Rect)>,
    /// The windows of this screen are tiles `first` to `first + count` of the overview.
    first: usize,
    count: usize,
    cols: usize,
    backdrop: Id,
    strip_kept: Vec<Kept<StripKey>>,
    /// The side panel's place, with the cube.
    panel: Option<Rect>,
    panel_kept: Kept<PanelKey>,
}

/// One desktop's part of the side panel; `desktop` None is the windows that are on every desktop.
#[derive(Debug, Clone, PartialEq)]
pub struct SideGroup {
    desktop: Option<usize>,
    name: String,
    windows: Vec<SideWindow>,
}

#[derive(Debug, Clone, PartialEq)]
struct SideWindow {
    window: Window,
    label: String,
    icon: Option<WlBuffer>,
}

/// What a painted side panel was made from.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PanelKey {
    size: (i32, i32),
    scroll: i32,
    /// Each group's name, its windows' titles and whether they have an icon.
    groups: Vec<(String, Vec<(String, bool)>)>,
    front: Option<usize>,
    drop: Option<usize>,
    light: bool,
    k: i32,
    text: u32,
}

/// One window in the overview.
pub struct Tile {
    window: Window,
    /// Which view it is on.
    view: usize,
    /// Where it is drawn at the start of its movement, and where it goes.
    from: Rect,
    picture: Rect,
    cell: Rect,
    label: String,
    /// A window minimised: it is a plain card, with no picture, until it is chosen (which brings it back).
    minimised: bool,
    /// The program's own icon (its largest buffer), drawn beside the title; a letter on a coloured disc when none.
    icon: Option<WlBuffer>,
    /// Where the window is on its screen, when the overview is left: its picture goes back there.
    home: Option<Rect>,
    kept: Kept<TileKey>,
}

/// What a painted title and frame were made from.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TileKey {
    label: String,
    size: (i32, i32),
    chosen: bool,
    light: bool,
    card: bool,
    /// Whether the program has an icon (then the title's space is left for it, and nothing is painted there).
    icon: bool,
    k: i32,
    /// The text size, in thousandths.
    text: u32,
}

/// The screen a window's tile is on: the screen it is on, or for a minimised window with no screen, the first one.
/// `None` when it is on no screen and is not minimised, so it is left out.
pub fn home_view(on: Option<usize>, minimised: bool) -> Option<usize> {
    on.or(minimised.then_some(0))
}

/// What a painted desktop of the strip was made from.
#[derive(Debug, Clone, PartialEq, Eq)]
struct StripKey {
    name: String,
    size: (i32, i32),
    current: bool,
    aim: bool,
    removable: bool,
    light: bool,
    k: i32,
    text: u32,
}

/// The last picture painted, kept until its key changes.
type Kept<K> = RefCell<Option<(K, MemoryRenderBuffer)>>;

pub struct Overview {
    views: Vec<View>,
    tiles: Vec<Tile>,
    /// The sizes of the title and strip at the text size in use when it was laid out.
    band: Band,
    /// The marked window, an index into `tiles`.
    chosen: usize,
    /// When the windows began to move to their places.
    since: Instant,
    press: Option<Press>,
    /// The windows that were on the desktop when it was last laid out, so that a new one is noticed.
    known: Vec<Window>,
    /// The desktop whose name is typed, and the text so far.
    rename: Option<Rename>,
    /// The last tap on a desktop, which goes there unless a second tap comes soon.
    pending: Option<(usize, Instant)>,
    /// When the overview began to be left: the windows go back to their places, and then it ends.
    leaving: Option<Instant>,
    /// How far it is open while fingers on the touchpad hold it (0 to 1); None when it moves by the clock.
    held: Option<f64>,
    /// The full-screen windows when it was opened. A window full screen at the start stays so (its picture is shown in
    /// the grid); one that goes full screen after that ends the overview.
    full: Vec<Window>,
    /// Set when the overview shows the desktops as a cube (`cube_browse.rs`).
    pub cube: Option<crate::cube_browse::Browse>,
    /// The side panel's list (empty without one) and how far it is scrolled, in points.
    side: Vec<SideGroup>,
    scroll: i32,
}

/// A desktop's name being typed in the strip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rename {
    desktop: usize,
    text: String,
    /// Nothing typed yet: the old name is there as if marked, and the first key takes its place.
    untouched: bool,
}

impl Rename {
    fn typed(&mut self, c: char) {
        if c.is_control() {
            return;
        }
        if std::mem::take(&mut self.untouched) {
            self.text.clear();
        }
        if self.text.chars().count() < MOST_NAME {
            self.text.push(c);
        }
    }

    fn backspace(&mut self) {
        if std::mem::take(&mut self.untouched) {
            self.text.clear();
        }
        self.text.pop();
    }
}

impl Overview {
    /// How far the movement to the places has got, 0 to 1.
    fn progress(&self, length: Duration, animate: bool) -> f64 {
        if let Some(held) = self.held {
            return held;
        }
        if !animate || length.is_zero() {
            return 1.0;
        }
        animation::ease(self.since.elapsed().as_secs_f64() / length.as_secs_f64())
    }

    /// The windows of the screen the window at `i` is on, and the columns there.
    fn view_of(&self, i: usize) -> (Range<usize>, usize) {
        match self.tiles.get(i).and_then(|t| self.views.get(t.view)) {
            Some(v) => (v.first..v.first + v.count, v.cols),
            None => (0..0, 1),
        }
    }

    /// What a point on the overview is on.
    fn aim(&self, at: Point<f64, Logical>) -> Aim {
        let strips: Vec<(usize, Rect)> = self.views.iter().flat_map(|v| v.strip.iter().copied().enumerate()).collect();
        let mut marks: Vec<(Aim, Rect)> = Vec::new();
        for v in &self.views {
            marks.extend(v.crosses.iter().map(|(d, r)| (Aim::Remove(*d), *r)));
            marks.extend(v.add.iter().map(|r| (Aim::Add, *r)));
        }
        let tiles: Vec<(Rect, Rect)> = self.tiles.iter().map(|t| (cross_at(t.picture, self.band.label), t.cell)).collect();
        match aim_at(at, &strips, &marks, &tiles) {
            Aim::Nothing => self.panel_aim(at),
            aim => aim,
        }
    }

    /// The side panel's list: where its lines are, and its height.
    fn side_lines(&self) -> (Vec<side_panel::Entry>, i32) {
        let counts: Vec<usize> = self.side.iter().map(|g| g.windows.len()).collect();
        side_panel::list(&counts, self.band)
    }

    /// The furthest the list can be scrolled on a panel.
    fn most_scroll(&self, panel: Rect) -> i32 {
        side_panel::most_scroll(self.side_lines().1, side_panel::list_area(panel, self.band).size.h)
    }

    fn panel_aim(&self, at: Point<f64, Logical>) -> Aim {
        let lines = self.side_lines().0;
        for panel in self.views.iter().filter_map(|v| v.panel) {
            let scroll = self.scroll.min(self.most_scroll(panel));
            match side_panel::spot(at, panel, self.band, scroll, &lines) {
                Some(Spot::Row(i)) => return Aim::PanelRow(i),
                Some(Spot::Group(g)) => return Aim::PanelGroup(g),
                Some(Spot::Back) => return Aim::Panel,
                None => {}
            }
        }
        Aim::Nothing
    }

    /// The window at `i` of the panel's list, and its group.
    fn side_window(&self, i: usize) -> Option<(&SideGroup, &SideWindow)> {
        self.side.iter().flat_map(|g| g.windows.iter().map(move |w| (g, w))).nth(i)
    }

    /// The desktop something dropped here would go to.
    fn drop_desktop(&self, aim: Aim) -> Option<usize> {
        match aim {
            Aim::Desktop(d) => Some(d),
            Aim::PanelGroup(g) => self.side.get(g)?.desktop,
            Aim::PanelRow(i) => self.side_window(i)?.0.desktop,
            _ => None,
        }
    }

    /// The window of the panel being dragged, by its index in the list.
    fn dragged_row(&self) -> Option<usize> {
        let p = self.press?;
        match p.aim {
            Aim::PanelRow(i) if p.code == BTN_LEFT && p.moved && !p.scrolls => Some(i),
            _ => None,
        }
    }

    /// Where the hand that drags is.
    fn carried_at(&self, pointer: Point<f64, Logical>) -> Point<f64, Logical> {
        self.press.filter(|p| p.finger.is_some()).map_or(pointer, |p| p.last)
    }

    /// How far a dragged window has shrunk, 0 to 1.
    fn shrink(&self) -> f64 {
        self.press.map_or(0.0, |p| animation::ease(p.since.elapsed().as_secs_f64() / animation::duration().as_secs_f64()))
    }

    /// Whether a dragged window is still shrinking, so that frames go on being drawn.
    pub fn shrinking(&self) -> bool {
        self.cube.as_ref().is_some_and(|c| c.moving()) || self.dragged().is_some() && self.shrink() < 1.0
    }

    /// The window being dragged, when a press on it has moved.
    fn dragged(&self) -> Option<usize> {
        let p = self.press?;
        match p.aim {
            Aim::Tile(i) if p.code == BTN_LEFT && p.moved => Some(i),
            _ => None,
        }
    }
}

/// The part of the time after which `animation::ease` has come `share` of the way.
fn time_at(share: f64) -> f64 {
    1.0 - (1.0 - share.clamp(0.0, 1.0)).cbrt()
}

/// Writes where the side panel's parts are, for the tests that click on them.
fn log_panel(o: &Overview) {
    let Some(panel) = o.views.first().and_then(|v| v.panel) else { return };
    let (lines, _) = o.side_lines();
    let area = side_panel::list_area(panel, o.band);
    let scroll = o.scroll.min(o.most_scroll(panel));
    eprintln!("overview: panel at {} {} {} {}", panel.loc.x, panel.loc.y, panel.size.w, panel.size.h);
    let total: usize = o.side.iter().map(|g| g.windows.len()).sum();
    eprintln!("overview: panel lists {total} windows, scrolled {scroll}");
    for line in &lines {
        let r = side_panel::place(area, scroll, line);
        // only what can be clicked: a line wholly in sight
        if r.loc.y < area.loc.y || r.loc.y + r.size.h > area.loc.y + area.size.h {
            continue;
        }
        let on = |g: usize| o.side.get(g).and_then(|g| g.desktop).map_or(-1, |d| d as i64);
        let what = match line.line {
            side_panel::Line::Head(g) => format!("group {}", on(g)),
            side_panel::Line::Window(g, i) => format!("window {i} on {}", on(g)),
            side_panel::Line::Empty(_) => continue,
        };
        eprintln!("overview: panel {what} at {} {} {} {}", r.loc.x, r.loc.y, r.size.w, r.size.h);
    }
}

/// Writes where each picture and each desktop of the strip is, for the tests that click on them.
fn log_places(views: &[View], tiles: &[Tile]) {
    for (i, t) in tiles.iter().enumerate() {
        let p = t.picture;
        eprintln!("overview: tile {i} at {} {} {} {}", p.loc.x, p.loc.y, p.size.w, p.size.h);
    }
    if let Some(v) = views.first() {
        for (d, r) in v.strip.iter().enumerate() {
            eprintln!("overview: desktop {d} at {} {} {} {}", r.loc.x, r.loc.y, r.size.w, r.size.h);
        }
    }
}

/// The outcome of a click, worked out before anything changes.
enum Then {
    Nothing,
    Leave,
    Choose(usize),
    Close(usize),
    Move(usize, usize),
    /// A window of the side panel: gone to, or dragged to a desktop.
    Goto(usize),
    MoveRow(usize, usize),
    /// A tap on a desktop's part of the side panel: the cube turns to it.
    Turn(usize),
    /// A desktop dragged to the place of another.
    MoveDesktop(usize, usize),
    /// A tap on a desktop: it goes there, unless a second tap makes a rename.
    Tap(usize),
    Add,
    Remove(usize),
}

/// The name of a window in the overview: its title, cleaned.
fn label_of(window: &Window) -> String {
    clean_title(&title_of(window))
}

pub(super) fn text_width(font: &FontVec, label: &str, px: f32) -> f32 {
    let scaled = font.as_scaled(PxScale::from(px));
    label.chars().map(|c| scaled.h_advance(font.glyph_id(c))).sum()
}

/// The label as it fits in `room` points: cut at the end with an ellipsis when it is wider (a larger text size makes
/// titles and names wider). Without a font the label is left as it is.
pub(super) fn fitted(font: Option<&FontVec>, label: &str, px: f32, room: f32) -> String {
    let Some(font) = font else { return label.to_owned() };
    if text_width(font, label, px) <= room {
        return label.to_owned();
    }
    let mut kept: Vec<char> = label.chars().collect();
    while !kept.is_empty() && text_width(font, &format!("{}…", kept.iter().collect::<String>()), px) > room {
        kept.pop();
    }
    format!("{}…", kept.iter().collect::<String>())
}

/// Paints `label` between `x0` and `x1`, centred in the band from `top` for `height` pixels.
pub(super) fn text(pixels: &mut [u8], width: i32, font: Option<&FontVec>, label: &str, px: f32, (x0, x1): (i32, i32), (top, height): (i32, i32), ink: Rgb) {
    let Some(font) = font else { return };
    let size = PxScale::from(px);
    let scaled = font.as_scaled(size);
    let baseline = top as f32 + (height as f32 + scaled.ascent() + scaled.descent()) / 2.0;
    let mut x = x0 as f32;
    for c in label.chars() {
        let id = font.glyph_id(c);
        let glyph = id.with_scale_and_position(size, point(x, baseline));
        x += scaled.h_advance(id);
        if x > x1 as f32 {
            break;
        }
        if let Some(outline) = font.outline_glyph(glyph) {
            let bounds = outline.px_bounds();
            outline.draw(|gx, gy, coverage| blend(&mut *pixels, width, bounds.min.x as i32 + gx as i32, bounds.min.y as i32 + gy as i32, ink, coverage));
        }
    }
}

fn fill(pixels: &mut [u8], width: i32, (x0, y0, x1, y1): (i32, i32, i32, i32), colour: Rgb, alpha: f32) {
    for y in y0..y1 {
        for x in x0..x1 {
            blend(pixels, width, x, y, colour, alpha);
        }
    }
}

/// A cross of `c` pixels a side at `(cx, cy)`, drawn `k` times finer than points.
fn paint_cross(pixels: &mut [u8], width: i32, (cx, cy): (i32, i32), c: i32, ink: Rgb, k: i32) {
    let thick = 2.0 * k as f32;
    let side = c as f32;
    for y in 0..c {
        for x in 0..c {
            let (u, v) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = ((u - v).abs() / std::f32::consts::SQRT_2).min(((u + v) - side).abs() / std::f32::consts::SQRT_2);
            blend(pixels, width, cx + x, cy + y, ink, (thick / 2.0 - d + 0.5).clamp(0.0, 1.0));
        }
    }
}

/// The pixels of a window's title and frame: the title above the picture, a frame round it when chosen, and the cross.
/// `picture` is the picture's size in points; the buffer also has `RING` round it on every side. `k` is the scale.
fn paint_tile(font: Option<&FontVec>, label: &str, (w, h): (i32, i32), chosen: bool, card: bool, icon: bool, light: bool, k: i32, band: Band) -> Vec<u8> {
    let (bw, bh) = ((w + 2 * RING) * k, (h + band.label + 2 * RING) * k);
    let mut pixels = vec![0u8; bw.max(0) as usize * bh.max(0) as usize * 4];
    let (lit, ink): (Rgb, Rgb) = if light { ([30, 100, 220], [24, 24, 28]) } else { ([120, 165, 255], [235, 237, 245]) };
    let (px0, py0) = (RING * k, (band.label + RING) * k);
    let (px1, py1) = (px0 + w * k, py0 + h * k);
    let t = RING * k;
    if chosen {
        fill(&mut pixels, bw, (px0 - t, py0 - t, px1 + t, py0), lit, 1.0);
        fill(&mut pixels, bw, (px0 - t, py1, px1 + t, py1 + t), lit, 1.0);
        fill(&mut pixels, bw, (px0 - t, py0, px0, py1), lit, 1.0);
        fill(&mut pixels, bw, (px1, py0, px1 + t, py1), lit, 1.0);
    }
    if card {
        // a minimised window has no picture: a plain card with a word for it, in the middle
        let ground: Rgb = if light { [222, 226, 236] } else { [48, 52, 72] };
        fill(&mut pixels, bw, (px0, py0, px1, py1), ground, 1.0);
        let px = band.text * 1.2 * k as f32;
        let top = py0 + (h * k - band.label * k) / 2;
        text(&mut pixels, bw, font, "minimised", px, (px0 + 8 * k, px1 - 8 * k), (top, band.label * k), ink);
    }
    // the cross, in the top right of the title
    let (cx, cy) = (px1 - (CROSS + 4) * k, RING * k + (band.label - CROSS) / 2 * k);
    paint_cross(&mut pixels, bw, (cx, cy), CROSS * k, ink, k);
    // the icon's place is at the left of the title, then the text
    let mark = mark_size(band);
    let text_at = (RING + 2 + mark + 4) * k;
    if !icon {
        let side = mark * k;
        paint_badge(&mut pixels, bw, font, label, ((RING + 2) * k, RING * k + (band.label - mark) / 2 * k), side);
    }
    let px = band.text * 1.2 * k as f32;
    let shown = fitted(font, label, px, ((cx - 4 * k) - text_at) as f32);
    text(&mut pixels, bw, font, &shown, px, (text_at, cx - 4 * k), (RING * k, band.label * k), ink);
    pixels
}

/// The side of a program's icon in the title, in points.
fn mark_size(band: Band) -> i32 {
    band.label - 4
}

/// The colours a program with no icon of its own is given, by its name.
const BADGES: [Rgb; 8] = [[52, 120, 246], [88, 86, 214], [175, 82, 222], [255, 45, 85], [255, 149, 0], [52, 199, 89], [0, 150, 199], [142, 142, 147]];

/// The colour of a window's badge: the same for the same title.
pub fn badge_colour(title: &str) -> Rgb {
    let h = title.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(usize::from(b)));
    BADGES[h % BADGES.len()]
}

/// The letter on a window's badge: its first letter or digit, in capitals.
pub fn badge_initial(title: &str) -> Option<char> {
    title.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().next().unwrap_or(c))
}

/// A window with no icon of its own: a disc in its colour with its initial in white, `side` pixels across at `at`.
pub(super) fn paint_badge(pixels: &mut [u8], width: i32, font: Option<&FontVec>, title: &str, (x0, y0): (i32, i32), side: i32) {
    let Some(letter) = badge_initial(title) else { return };
    let colour = badge_colour(title);
    let radius = side as f32 / 2.0;
    for y in 0..side {
        for x in 0..side {
            let shape = rounded((x as f32 + 0.5, y as f32 + 0.5), (0.0, 0.0, side as f32, side as f32), radius);
            blend(pixels, width, x0 + x, y0 + y, colour, shape);
        }
    }
    let letter = letter.to_string();
    let px = side as f32 * 0.62;
    let at = font.map_or(0.0, |f| text_width(f, &letter, px));
    let left = x0 + ((side as f32 - at) / 2.0).max(0.0) as i32;
    text(pixels, width, font, &letter, px, (left, x0 + side), (y0, side), [255, 255, 255]);
}

/// A window's icon as it was last drawn, kept with the window: it stays one element from frame to frame (a new one each
/// time would damage its place for ever), and its pixels are uploaded once for each renderer.
struct IconArt {
    buffer: WlBuffer,
    id: Id,
    /// A `(ContextId<T>, T)` for each renderer that has drawn it.
    textures: Vec<Box<dyn Any>>,
}

type KeptIcon = RefCell<Option<IconArt>>;

/// A window's icon as a picture of `side` points at `at` on the screen: its buffer, drawn as a texture. None when the
/// renderer cannot take the buffer (the program has let it go).
pub(super) fn icon_element<R>(renderer: &mut R, window: &Window, buffer: &WlBuffer, at: Point<f64, Physical>, side: i32) -> Option<TextureRenderElement<R::TextureId>>
where
    R: ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    window.user_data().insert_if_missing(KeptIcon::default);
    let mut kept = window.user_data().get::<KeptIcon>()?.borrow_mut();
    if kept.as_ref().is_none_or(|art| art.buffer != *buffer) {
        *kept = Some(IconArt { buffer: buffer.clone(), id: Id::new(), textures: Vec::new() });
    }
    let art = kept.as_mut()?;
    let context = renderer.context_id();
    let found = art.textures.iter().filter_map(|t| t.downcast_ref::<(ContextId<R::TextureId>, R::TextureId)>()).find(|(c, _)| *c == context);
    let texture = match found {
        Some((_, texture)) => texture.clone(),
        None => {
            let texture = renderer.import_buffer(buffer, None, &[])?.ok()?;
            art.textures.push(Box::new((context.clone(), texture.clone())));
            texture
        }
    };
    Some(icon_picture(art.id.clone(), context, at, texture, side))
}

/// The whole of `texture` made `side` points across. The source is given: without it Smithay takes only the top left
/// `side` pixels of the texture.
fn icon_picture<T: Texture + Clone>(id: Id, context: ContextId<T>, at: Point<f64, Physical>, texture: T, side: i32) -> TextureRenderElement<T> {
    let whole = texture.size().to_logical(1, Transform::Normal).to_f64();
    let size = Size::<i32, Logical>::from((side, side));
    TextureRenderElement::from_static_texture(id, context, at, texture, 1, Transform::Normal, None, Some(Rectangle::from_size(whole)), Some(size), None, Kind::Unspecified)
}

/// The pixels of a desktop of the strip: its name, the current one lit, a frame while a window is dropped on it, and a
/// cross when it is empty and can go. `marks` is (current, aim, removable).
fn paint_strip(font: Option<&FontVec>, name: &str, (w, h): (i32, i32), marks: (bool, bool, bool), light: bool, k: i32, band: Band) -> Vec<u8> {
    let (current, aim, removable) = marks;
    let (bw, bh) = (w * k, h * k);
    let mut pixels = vec![0u8; bw.max(0) as usize * bh.max(0) as usize * 4];
    let (ground, lit, accent, ink): (Rgb, Rgb, Rgb, Rgb) = if light {
        ([244, 245, 248], [214, 218, 232], [30, 100, 220], [24, 24, 28])
    } else {
        ([38, 40, 58], [70, 74, 104], [120, 165, 255], [255, 255, 255])
    };
    let (fw, fh) = (bw as f32, bh as f32);
    let radius = (10 * k) as f32;
    let edge = 2 * k;
    for y in 0..bh {
        for x in 0..bw {
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            let shape = rounded(p, (0.0, 0.0, fw, fh), radius);
            blend(&mut pixels, bw, x, y, if current { lit } else { ground }, shape);
            if aim && (x < edge || y < edge || x >= bw - edge || y >= bh - edge) {
                blend(&mut pixels, bw, x, y, accent, shape);
            }
        }
    }
    if removable {
        let c = STRIP_CROSS * k;
        paint_cross(&mut pixels, bw, (bw - c - 3 * k, 3 * k), c, ink, k);
    }
    let px = band.text * 1.2 * k as f32;
    let name = fitted(font, name, px, fw - 8.0 * k as f32);
    let width = font.map_or(0.0, |f| text_width(f, &name, px));
    let x0 = ((fw - width) / 2.0).max(4.0 * k as f32) as i32;
    let name_band = (band.name * k).min(bh);
    text(&mut pixels, bw, font, &name, px, (x0, bw - 4 * k), (bh - name_band, name_band), ink);
    pixels
}

/// How a screen of `area` is shown small above the name in `tile`: its top left corner and how much smaller.
pub fn miniature(tile: Rect, area: Rect, band: Band) -> (Point<i32, Logical>, f64) {
    let room = Size::<i32, Logical>::from(((tile.size.w - 2 * INSET).max(0), (tile.size.h - band.name - INSET).max(0)));
    let small = fit(area.size, room);
    let by = f64::from(small.w) / f64::from(area.size.w.max(1));
    ((tile.loc.x + (tile.size.w - small.w) / 2, tile.loc.y + INSET + (room.h - small.h) / 2).into(), by)
}

/// A window drawn with its geometry's corner at `corner` and `by` times its size, at the end of `out`. It is dark in a
/// capture when it is kept out of captures.
pub(super) fn small_window<R>(renderer: &mut R, screen: &Screen, window: &Window, corner: Point<f64, Logical>, from: Point<i32, Logical>, by: f64, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let scale = Scale::from(screen.scale);
    // `from` is where the window is from that corner, before it is made smaller
    let origin: Point<i32, Physical> = corner.to_physical(scale).to_i32_round();
    let at = origin + (from - window.geometry().loc).to_f64().to_physical(scale).to_i32_round::<i32>();
    let parts: Vec<WaylandSurfaceRenderElement<R>> = window.render_elements(renderer, at, scale, 1.0);
    let first = out.len();
    out.extend(parts.into_iter().map(|p| Elements::StretchedSurface(RescaleRenderElement::from_element(p, origin, Scale::from(by)))));
    if screen.capture && windows::hidden_from_capture(window) {
        crate::render::blank(out, first, screen.scale);
    }
}

/// The screen's wallpaper `by` times its size with its corner at `corner`, when it has one.
fn small_wallpaper<R>(renderer: &mut R, state: &State, screen: &Screen, corner: Point<f64, Logical>, by: f64, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let (w, h) = (screen.pixels.w, screen.pixels.h);
    let Some(picture) = state.wallpaper.on(&screen.output.name(), (w, h)) else { return };
    let whole = Rectangle::from_size((f64::from(w), f64::from(h)).into());
    let size = Size::<i32, Logical>::from(((f64::from(screen.area.size.w) * by).round() as i32, (f64::from(screen.area.size.h) * by).round() as i32));
    if size.w <= 0 || size.h <= 0 {
        return;
    }
    let at = corner.to_physical(Scale::from(screen.scale));
    if let Ok(element) = MemoryRenderBufferRenderElement::from_buffer(renderer, at, picture, None, Some(whole), Some(size), Kind::Unspecified) {
        out.push(Elements::Picture(element));
    }
}

pub fn draw<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let band = Band::at(state.frames.text);
    let text_key = (state.frames.text * 1000.0).round() as u32;
    let Some(o) = state.overview.as_ref() else { return };
    let Some(vi) = o.views.iter().position(|v| v.area == screen.area) else { return };
    let view = &o.views[vi];
    let k = screen.scale.ceil().max(1.0) as i32;
    let pointer = o.carried_at(state.pointer_location);
    let dragged = o.dragged();
    let row = o.dragged_row();
    // everything here is from the front to the back: the dragged window, the strip, the others, then what covers the desktop
    if let Some(i) = dragged.filter(|_| screen.area.to_f64().contains(pointer)) {
        draw_tile(renderer, state, screen, o, i, true, out);
    }
    if let Some(i) = row.filter(|_| screen.area.to_f64().contains(pointer)) {
        draw_carried_row(renderer, screen, o, i, pointer, out);
    }
    // the desktop a dragged window would be dropped on, which is not the one it is on
    let from = match (dragged, row) {
        (Some(_), _) => Some(state.overview_desktop()),
        (None, Some(i)) => o.side_window(i).and_then(|(g, _)| g.desktop),
        (None, None) => None,
    };
    let drop = (dragged.is_some() || row.is_some()).then(|| o.drop_desktop(o.aim(pointer))).flatten().filter(|d| Some(*d) != from);
    // the desktops, then the plus at the end of the strip (which is not a desktop: it has the number of them)
    let places = view.strip.iter().copied().enumerate().chain(view.add.map(|r| (view.desktops, r)));
    for (d, rect) in places {
        let Some(kept) = view.strip_kept.get(d) else { continue };
        let size = (rect.size.w, rect.size.h);
        // no room for a desktop's place: it is not drawn
        if size.0 <= 0 || size.1 <= 0 {
            continue;
        }
        let real = d < view.desktops;
        let current = real && d == state.desktop;
        // the cube's front desktop is the one marked
        let marked = o.cube.as_ref().map_or(current, |c| real && d == c.front());
        // its windows, where they are on it, the front one first
        let windows: Vec<&Window> = match current {
            true => state.space.elements().rev().collect(),
            false => state.parked.iter().rev().filter(|w| windows::desktop_of(w) == d).collect(),
        };
        let (corner, by) = miniature(rect, view.area, band);
        for window in windows {
            if !window.alive() || state.output_for(window).as_ref() != Some(&view.output) {
                continue;
            }
            let from = state.place_of(window) - view.area.loc;
            small_window(renderer, screen, window, (corner - screen.area.loc).to_f64(), from, by, out);
        }
        // the desktop's own picture behind its windows; the plus is not a desktop
        if real {
            small_wallpaper(renderer, state, screen, (corner - screen.area.loc).to_f64(), by, out);
        }
        let name = match (real, o.rename.as_ref().filter(|r| r.desktop == d)) {
            (false, _) => "+".to_owned(),
            (true, Some(r)) => format!("{}|", r.text),
            (true, None) => state.layout.label(d),
        };
        let aim = drop == Some(d);
        let removable = view.crosses.iter().any(|(e, _)| *e == d);
        let light = state.frames.metrics.light;
        let key = StripKey { name: name.clone(), size, current: marked, aim, removable, light, k, text: text_key };
        let mut kept = kept.borrow_mut();
        if kept.as_ref().is_none_or(|(old, _)| *old != key) {
            let pixels = paint_strip(state.frames.pictures.font.as_ref(), &name, size, (marked, aim, removable), light, k, band);
            let buffer = MemoryRenderBuffer::from_slice(&pixels, Fourcc::Argb8888, (size.0 * k, size.1 * k), k, Transform::Normal, None);
            *kept = Some((key, buffer));
        }
        if let Some((_, buffer)) = kept.as_ref() {
            let at = (rect.loc - screen.area.loc).to_f64().to_physical(screen.scale);
            if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(renderer, at, buffer, None, None, None, Kind::Unspecified) {
                out.push(Elements::Picture(e));
            }
        }
    }
    for (i, tile) in o.tiles.iter().enumerate() {
        if tile.view == vi && Some(i) != dragged {
            draw_tile(renderer, state, screen, o, i, false, out);
        }
    }
    if !o.side.is_empty() {
        draw_panel(renderer, state, screen, o, view, drop, out);
    }
    // covers the screen's windows and wallpaper, under the bars and notices that are drawn before it
    let shade = if state.frames.metrics.light { Color32F::new(0.93, 0.94, 0.96, 1.0) } else { Color32F::new(0.09, 0.10, 0.13, 1.0) };
    let backdrop = Rectangle::new(view.usable.loc - screen.area.loc, view.usable.size).to_physical_precise_round(Scale::from(screen.scale));
    // with the cube nothing covers it: what is behind it is drawn by `render/cube.rs`
    if o.cube.is_none() {
        out.push(Elements::Solid(SolidColorRenderElement::new(view.backdrop.clone(), backdrop, CommitCounter::default(), shade, Kind::Unspecified)));
    }
}

/// One window's title, frame and picture: at its place, or under the pointer while it is dragged.
fn draw_tile<R>(renderer: &mut R, state: &State, screen: &Screen, o: &Overview, i: usize, is_drag: bool, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let Some(tile) = o.tiles.get(i).filter(|t| t.window.alive()) else { return };
    let k = screen.scale.ceil().max(1.0) as i32;
    let light = state.frames.metrics.light;
    let pointer = o.carried_at(state.pointer_location);
    let (w, h) = (tile.picture.size.w.max(0), tile.picture.size.h.max(0));
    let rect = if is_drag {
        let p = if state.animations_on() { o.shrink() } else { 1.0 };
        let around = |w: i32, h: i32| Rectangle::new(((pointer.x.round() as i32) - w / 2, (pointer.y.round() as i32) - h / 2).into(), (w, h).into());
        let small = carried(tile.picture.size, Band::at(state.frames.text));
        between(around(w, h), around(small.w, small.h), p)
    } else if let (Some(at), Some(home)) = (o.leaving, tile.home) {
        // going back to its place on the screen
        between(tile.picture, home, animation::ease(at.elapsed().as_secs_f64() / animation::duration().as_secs_f64()))
    } else {
        between(tile.from, tile.picture, o.progress(animation::duration(), state.animations_on()))
    };
    let first = out.len();
    let band = Band::at(state.frames.text);
    // a carried window is its picture alone: its title would be wider than it
    if is_drag && !tile.minimised {
        if screen.capture && windows::hidden_from_capture(&tile.window) {
            return;
        }
        let by = f64::from(rect.size.w) / f64::from(tile.window.geometry().size.w.max(1));
        small_window(renderer, screen, &tile.window, (rect.loc - screen.area.loc).to_f64(), Point::default(), by, out);
        return;
    }
    let text_key = (state.frames.text * 1000.0).round() as u32;
    let key = TileKey { label: tile.label.clone(), size: (w, h), chosen: i == o.chosen, card: tile.minimised, icon: tile.icon.is_some(), light, k, text: text_key };
    let mut kept = tile.kept.borrow_mut();
    if kept.as_ref().is_none_or(|(old, _)| *old != key) {
        let pixels = paint_tile(state.frames.pictures.font.as_ref(), &key.label, (w, h), key.chosen || is_drag, key.card, key.icon, light, k, band);
        let buffer = MemoryRenderBuffer::from_slice(&pixels, Fourcc::Argb8888, ((w + 2 * RING) * k, (h + band.label + 2 * RING) * k), k, Transform::Normal, None);
        *kept = Some((key, buffer));
    }
    if let Some((_, buffer)) = kept.as_ref() {
        let at = (rect.loc - screen.area.loc - Point::from((RING, band.label + RING))).to_f64().to_physical(screen.scale);
        if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(renderer, at, buffer, None, None, None, Kind::Unspecified) {
            out.push(Elements::Picture(e));
        }
    }
    // the program's icon, at the left of the title
    if let Some(buffer) = tile.icon.as_ref() {
        let side = mark_size(band);
        let at = Point::<i32, Logical>::from((rect.loc.x - screen.area.loc.x + 2, rect.loc.y - screen.area.loc.y - band.label + (band.label - side) / 2));
        if let Some(e) = icon_element(renderer, &tile.window, buffer, at.to_f64().to_physical(screen.scale), side) {
            out.push(Elements::Icon(e));
        }
    }
    // the title of a window kept out of captures is dark there too
    if screen.capture && windows::hidden_from_capture(&tile.window) {
        crate::render::blank(out, first, screen.scale);
    }
    if tile.minimised {
        return;
    }
    let by = f64::from(rect.size.w) / f64::from(tile.window.geometry().size.w.max(1));
    small_window(renderer, screen, &tile.window, (rect.loc - screen.area.loc).to_f64(), Point::default(), by, out);
}

/// A window of the side panel carried by the hand: a small picture of it under the hand.
fn draw_carried_row<R>(renderer: &mut R, screen: &Screen, o: &Overview, i: usize, at: Point<f64, Logical>, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let Some((_, shown)) = o.side_window(i).filter(|(_, w)| w.window.alive()) else { return };
    if screen.capture && windows::hidden_from_capture(&shown.window) {
        return;
    }
    let size = shown.window.geometry().size;
    let small = carried(size, o.band);
    let by = f64::from(small.w) / f64::from(size.w.max(1));
    let corner = at - Point::from((f64::from(small.w) / 2.0, f64::from(small.h) / 2.0)) - screen.area.loc.to_f64();
    small_window(renderer, screen, &shown.window, corner, Point::default(), by, out);
}

/// The side panel: its icons, and under them the painted panel.
fn draw_panel<R>(renderer: &mut R, state: &State, screen: &Screen, o: &Overview, view: &View, drop: Option<usize>, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let Some(panel) = view.panel else { return };
    let band = o.band;
    let k = screen.scale.ceil().max(1.0) as i32;
    let area = side_panel::list_area(panel, band);
    let scroll = o.scroll.min(o.most_scroll(panel));
    let (lines, _) = o.side_lines();
    for line in &lines {
        let side_panel::Line::Window(_, i) = line.line else { continue };
        let Some((_, shown)) = o.side_window(i).filter(|(_, w)| w.window.alive()) else { continue };
        let Some(buffer) = shown.icon.as_ref() else { continue };
        let at = side_panel::icon_at(side_panel::place(area, scroll, line), band);
        let side = side_panel::icon_side(band);
        // an icon half out of the list is not drawn
        if at.y < area.loc.y || at.y + side > area.loc.y + area.size.h {
            continue;
        }
        let first = out.len();
        if let Some(e) = icon_element(renderer, &shown.window, buffer, (at - screen.area.loc).to_f64().to_physical(screen.scale), side) {
            out.push(Elements::Icon(e));
        }
        if screen.capture && windows::hidden_from_capture(&shown.window) {
            crate::render::blank(out, first, screen.scale);
        }
    }
    let group_of = |d: Option<usize>| d.and_then(|d| o.side.iter().position(|g| g.desktop == Some(d)));
    let groups: Vec<side_panel::Shown> = o
        .side
        .iter()
        .map(|g| {
            let windows = g.windows.iter().map(|w| {
                // the title of a window kept out of captures is not in them
                let label = if screen.capture && windows::hidden_from_capture(&w.window) { String::new() } else { w.label.clone() };
                (label, w.icon.is_some())
            });
            (g.name.clone(), windows.collect())
        })
        .collect();
    let light = state.frames.metrics.light;
    let size = (panel.size.w, panel.size.h);
    let key = PanelKey {
        size,
        scroll,
        groups,
        front: group_of(o.cube.as_ref().map(|c| c.front())),
        drop: group_of(drop),
        light,
        k,
        text: (state.frames.text * 1000.0).round() as u32,
    };
    let mut kept = view.panel_kept.borrow_mut();
    if kept.as_ref().is_none_or(|(old, _)| *old != key) {
        let pixels = side_panel::paint(state.frames.pictures.font.as_ref(), size, &key.groups, scroll, (key.front, key.drop), light, k, band);
        let buffer = MemoryRenderBuffer::from_slice(&pixels, Fourcc::Argb8888, (size.0 * k, size.1 * k), k, Transform::Normal, None);
        *kept = Some((key, buffer));
    }
    if let Some((_, buffer)) = kept.as_ref() {
        let at = (panel.loc - screen.area.loc).to_f64().to_physical(screen.scale);
        if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(renderer, at, buffer, None, None, None, Kind::Unspecified) {
            out.push(Elements::Picture(e));
        }
    }
}

impl State {
    /// Super+W or a corner: opens the overview, or leaves it when it is open.
    pub fn toggle_overview(&mut self) {
        if self.overview.is_some() {
            self.leave_overview();
        } else {
            self.open_overview();
        }
    }

    /// Opens the overview of this desktop. Not on the lock screen, nor while a screen part, a screen layout or a move is
    /// being chosen, nor while a button is held or a drag is under way. A full-screen window stays full screen under it.
    pub fn open_overview(&mut self) {
        if self.overview.is_some() || self.lock.locked || self.choosing() || self.displays.is_some() || self.key_move.is_some() {
            return;
        }
        // a button held or a drag under way would lose its release to the overview: not then
        let grabbed = self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) || self.seat.get_touch().is_some_and(|t| t.is_grabbed());
        if self.buttons_down > 0 || grabbed {
            return;
        }
        self.close_window_menu();
        self.close_switcher();
        self.close_snap_assist();
        self.close_layouts();
        self.dismiss_popups();
        let items: Vec<(Window, Rect)> = self.windows_of_desktop().into_iter().filter_map(|w| Some((w.clone(), self.overview_rect(&w)?))).collect();
        let known = items.iter().map(|(w, _)| w.clone()).collect();
        let cube = self.cubes().then(|| crate::cube_browse::Browse::new(self.desktop, self.layout.count()));
        // the cube's tray comes with the cube: the pictures do not fly there from the screen
        let (views, tiles) = self.lay_out(&items, self.animations_on() && cube.is_none(), cube.is_some());
        eprintln!("overview: opened with {} windows on {} screens", tiles.len(), views.len());
        log_places(&views, &tiles);
        let side = if cube.is_some() { self.side_groups() } else { Vec::new() };
        let band = Band::at(self.frames.text);
        let full = self.space.outputs().filter_map(|o| self.fullscreen_on(o)).collect();
        self.overview = Some(Overview { views, tiles, band, chosen: 0, since: Instant::now(), press: None, known, rename: None, pending: None, leaving: None, held: None, full, cube, side, scroll: 0 });
        if let Some(o) = self.overview.as_ref() {
            log_panel(o);
        }
        self.pointer_back();
    }

    /// The marked window's index, while the overview is open (0 otherwise).
    pub fn overview_mark(&self) -> usize {
        self.overview.as_ref().map_or(0, |o| o.chosen)
    }

    /// The desktops were renumbered (dynamic ones came or went): a name being typed and a waiting tap follow theirs.
    pub fn overview_renumber(&mut self, keep: &[Option<usize>]) {
        let Some(o) = self.overview.as_mut() else { return };
        let to = |d: usize| keep.iter().position(|k| *k == Some(d));
        o.rename = o.rename.take().and_then(|r| to(r.desktop).map(|desktop| Rename { desktop, ..r }));
        o.pending = o.pending.and_then(|(d, at)| to(d).map(|d| (d, at)));
    }

    /// Whether a desktop's name is being typed in the open overview.
    pub fn overview_renaming(&self) -> bool {
        self.overview.as_ref().is_some_and(|o| o.rename.is_some())
    }

    /// Leaves the overview and changes nothing but the places of its windows: they go back to where they are, and the
    /// overview ends when they have got there (`check_overview`). Without animations it ends at once.
    pub fn leave_overview(&mut self) {
        if self.browsing_cube() {
            self.cube_leave();
            return;
        }
        let duration = animation::duration();
        let Some(o) = self.overview.as_ref() else { return };
        if o.leaving.is_some() {
            return;
        }
        let homes: Vec<Option<Rect>> = o.tiles.iter().map(|t| if t.minimised { None } else { self.real_rect(&t.window) }).collect();
        if !self.animations_on() || duration.is_zero() || homes.iter().all(Option::is_none) {
            self.close_overview();
            return;
        }
        if let Some(o) = self.overview.as_mut() {
            for (tile, home) in o.tiles.iter_mut().zip(homes) {
                tile.home = home;
            }
            o.press = None;
            o.rename = None;
            o.pending = None;
            // fingers that held it no longer do: it goes back by the clock
            o.held = None;
            o.leaving = Some(Instant::now());
        }
        eprintln!("overview: leaving");
        // as for a tap on a desktop: a timer brings the round that ends it, should nothing else wake the session
        if let Err(e) = self.handle.insert_source(Timer::from_duration(duration), |_, _, _| TimeoutAction::Drop) {
            eprintln!("zohara-session: no timer to leave the overview: {e}");
            self.close_overview();
        }
    }

    /// Fingers take hold of an open overview: from now it is as far open as they say. False when it cannot be held.
    pub fn overview_hold(&mut self, share: f64) -> bool {
        let homes: Vec<Option<Rect>> = self.overview.as_ref().map_or_else(Vec::new, |o| o.tiles.iter().map(|t| if t.minimised { None } else { self.real_rect(&t.window) }).collect());
        let Some(o) = self.overview.as_mut().filter(|o| o.leaving.is_none()) else { return false };
        if o.held.is_none() {
            for (tile, home) in o.tiles.iter_mut().zip(homes) {
                if let Some(home) = home {
                    tile.from = home;
                }
            }
            o.press = None;
        }
        o.held = Some(share.clamp(0.0, 1.0));
        true
    }

    /// The fingers let go: the overview goes on from where it is, open or closed.
    pub fn overview_let_go(&mut self, open: bool) {
        let Some(share) = self.overview.as_mut().and_then(|o| o.held.take()) else { return };
        if !open {
            self.leave_overview();
        }
        let length = animation::duration();
        let now = Instant::now();
        // the clock is set back to where the movement already is
        let back = |share: f64| now.checked_sub(length.mul_f64(time_at(share))).unwrap_or(now);
        if let Some(o) = self.overview.as_mut() {
            match o.leaving {
                Some(_) => o.leaving = Some(back(1.0 - share)),
                None => o.since = back(share),
            }
        }
    }

    /// Leaves the overview and changes nothing. True when it was open.
    pub fn close_overview(&mut self) -> bool {
        if self.overview.take().is_none() {
            return false;
        }
        eprintln!("overview: closed");
        self.pointer_back();
        true
    }

    /// Where a window is on the screen, without its title bar: the rectangle of its own geometry.
    fn real_rect(&self, window: &Window) -> Option<Rect> {
        Some(Rectangle::new(self.space.element_location(window)?, window.geometry().size))
    }

    /// Where a window of the overview is: on the screens, or for a minimised one where it will come back to.
    fn overview_rect(&self, window: &Window) -> Option<Rect> {
        if self.minimized.contains(window) {
            // one sent to another desktop is not of this grid any more
            return (windows::desktop_of(window) == self.desktop).then(|| Rectangle::new(self.place_of(window), window.geometry().size));
        }
        // the cube's tray shows a desktop that is not on the screens
        self.real_rect(window).or_else(|| (self.browsing_cube() && windows::desktop_of(window) == self.overview_desktop()).then(|| Rectangle::new(self.place_of(window), window.geometry().size)))
    }

    /// The desktop whose windows the overview shows: the one on the screens, or the one at the front of the cube.
    fn overview_desktop(&self) -> usize {
        self.overview.as_ref().and_then(|o| o.cube.as_ref()).map_or(self.desktop, |c| c.front())
    }

    /// The windows of `desktop`, shown or not, with their places.
    fn windows_for_tray(&self, desktop: usize) -> Vec<(Window, Rect)> {
        let list: Vec<Window> = if desktop == self.desktop {
            self.windows_of_desktop()
        } else {
            self.parked.iter().rev().chain(self.minimized.iter()).filter(|w| w.alive() && windows::desktop_of(w) == desktop).cloned().collect()
        };
        list.into_iter().filter(|w| w.geometry().size.w > 0).map(|w| {
            let at = Rectangle::new(self.place_of(&w), w.geometry().size);
            (w, at)
        }).collect()
    }

    /// The side panel's list: every desktop's windows, then those on every desktop. Empty when there is no panel.
    fn side_groups(&self) -> Vec<SideGroup> {
        if !self.config.desktops.cube_side_panel {
            return Vec::new();
        }
        let entry = |window: Window| SideWindow { label: label_of(&window), icon: icon_of(&window), window };
        let mut groups: Vec<SideGroup> = Vec::new();
        let mut everywhere = Vec::new();
        for d in 0..self.layout.count() {
            let (sticky, own): (Vec<Window>, Vec<Window>) = self.windows_for_tray(d).into_iter().map(|(w, _)| w).partition(|w| windows::is_sticky(w));
            everywhere.extend(sticky.into_iter().map(entry));
            groups.push(SideGroup { desktop: Some(d), name: self.layout.label(d), windows: own.into_iter().map(entry).collect() });
        }
        if !everywhere.is_empty() {
            groups.push(SideGroup { desktop: None, name: "On every desktop".to_owned(), windows: everywhere });
        }
        groups
    }

    /// The part of a screen's width that the side panel takes from the cube.
    pub fn cube_panel_share(&self, area: Rect) -> f64 {
        let panel = self.overview.as_ref().and_then(|o| o.views.iter().find(|v| v.area == area)).and_then(|v| v.panel);
        panel.map_or(0.0, |p| f64::from(p.loc.x + p.size.w - area.loc.x) / f64::from(area.size.w.max(1)))
    }

    /// The wheel over the side panel scrolls its list. False when the pointer is not on the panel.
    pub fn panel_scroll(&mut self, amount: f64) -> bool {
        let at = self.pointer_location;
        let Some(o) = self.overview.as_mut() else { return false };
        let Some(panel) = o.views.iter().filter_map(|v| v.panel).find(|p| p.to_f64().contains(at)) else { return false };
        // a wheel notch (15) moves about a line
        let to = o.scroll + (amount * 3.0).round() as i32;
        let to = to.clamp(0, o.most_scroll(panel));
        if to != o.scroll {
            o.scroll = to;
            log_panel(o);
        }
        true
    }

    /// A finger that pressed on the side panel moved. False when no finger is on the panel.
    pub fn panel_finger_motion(&mut self, slot: TouchSlot, at: Point<f64, Logical>) -> bool {
        let Some(finger) = self.overview.as_ref().and_then(|o| o.press).and_then(|p| p.finger) else { return false };
        if finger == slot {
            self.press_moved(at);
        }
        true
    }

    /// A finger is lifted: true when it was the one on the side panel.
    pub fn panel_finger_lift(&mut self, slot: TouchSlot) -> bool {
        let Some(o) = self.overview.as_mut() else { return false };
        let Some(press) = o.press.filter(|p| p.finger == Some(slot)) else { return false };
        o.press = None;
        self.overview_release(press, press.last);
        true
    }

    pub fn panel_finger_cancel(&mut self) {
        if let Some(o) = self.overview.as_mut() {
            o.press = o.press.filter(|p| p.finger.is_none());
        }
    }

    /// Makes the cube's tray again for the desktop now at the front, and after windows came or went.
    fn cube_tray(&mut self, desktop: usize) {
        let items = self.windows_for_tray(desktop);
        let (views, tiles) = self.lay_out(&items, false, true);
        log_places(&views, &tiles);
        let side = self.side_groups();
        if let Some(o) = self.overview.as_mut() {
            o.views = views;
            o.tiles = tiles;
            o.chosen = 0;
            o.press = None;
            if let Some(c) = o.cube.as_mut() {
                c.tray = desktop;
            }
            o.side = side;
            log_panel(o);
        }
    }

    /// The index of the screen a window is on, in the order the screens are listed.
    fn screen_index(&self, window: &Window) -> Option<usize> {
        let at = self.output_for(window)?;
        self.space.outputs().position(|o| *o == at)
    }

    /// The views and tiles for these windows, each screen's own. Its windows start from where they are, or at their
    /// places when `animate` is off.
    fn lay_out(&self, items: &[(Window, Rect)], animate: bool, cube: bool) -> (Vec<View>, Vec<Tile>) {
        let mut views = Vec::new();
        let mut tiles = Vec::new();
        let band = Band::at(self.frames.text);
        for output in self.space.outputs() {
            let Some(area) = self.space.output_geometry(output) else { continue };
            let mut usable = self.usable(output);
            let whole = usable;
            // with the cube the side panel stands down the left, and the strip and the tray beside it
            let panel = (cube && self.config.desktops.cube_side_panel).then(|| side_panel::width(usable.size.w, self.frames.text)).flatten().map(|w| {
                let panel = Rectangle::new((usable.loc.x + MARGIN, usable.loc.y + MARGIN).into(), (w, usable.size.h - 2 * MARGIN).into());
                usable.loc.x += w + MARGIN;
                usable.size.w -= w + MARGIN;
                panel
            });
            let count = self.layout.count();
            let plus = self.layout.can_add();
            // with the cube the desktops stand along the top and the windows in a tray along the bottom
            let at = if cube { StripAt::Top } else { self.config.desktops.overview_strip };
            let (mut strip, mut grid) = split(usable, count + usize::from(plus), band, at);
            if cube {
                grid = tray(usable);
            }
            let add = if plus { strip.pop() } else { None };
            let shown = self.desktop;
            let busy = self.occupied();
            let crosses: Vec<(usize, Rect)> = (0..count)
                .filter(|&d| self.layout.can_remove(d, shown) && !busy.get(d).copied().unwrap_or(true))
                .map(|d| (d, strip_cross_at(strip[d])))
                .collect();
            // a minimised window with no screen of its own is on the first one
            let me = self.space.outputs().position(|o| o == output);
            let members: Vec<(Window, Rect)> = items.iter().filter(|(w, _)| home_view(self.screen_index(w), self.minimized.contains(w)) == me).cloned().collect();
            let sizes: Vec<Size<i32, Logical>> = members.iter().map(|(w, _)| w.geometry().size).collect();
            // no room for a grid: the screen keeps its view, with no windows on it, so that it is not laid out again each round
            let arranged = arrange(grid, &sizes, band).unwrap_or(Arranged { cols: 1, cells: Vec::new() });
            let view = views.len();
            let first = tiles.len();
            for ((window, from), cell) in members.iter().zip(arranged.cells.iter()) {
                let minimised = self.minimized.contains(window);
                tiles.push(Tile {
                    window: window.clone(),
                    view,
                    from: if animate && !minimised { *from } else { cell.picture },
                    picture: cell.picture,
                    cell: cell.cell,
                    label: label_of(window),
                    minimised,
                    icon: icon_of(window),
                    home: None,
                    kept: RefCell::default(),
                });
            }
            views.push(View {
                output: output.clone(),
                area,
                usable: whole,
                strip,
                desktops: count,
                add,
                crosses,
                first,
                count: members.len(),
                cols: arranged.cols,
                backdrop: Id::new(),
                strip_kept: (0..=count).map(|_| RefCell::default()).collect(),
                panel,
                panel_kept: RefCell::default(),
            });
        }
        (views, tiles)
    }

    /// Lays the overview out again for the windows it has and any new ones: those that closed, moved or went away leave it. The marked
    /// window stays marked when it is still there, else the mark stays at `index`. It ends when the last window goes, but
    /// an overview that had no window (on an empty desktop) stays, for its strip.
    pub fn overview_relayout(&mut self, gone: Option<&Window>, keep: Option<Window>, index: usize) {
        // the cube keeps its strip above and its tray below: after a window is closed or moved too
        if self.browsing_cube() {
            let front = self.overview_desktop();
            self.cube_tray(front);
            return;
        }
        let Some(old) = self.overview.take() else { return };
        let now = Instant::now();
        let had = !old.tiles.is_empty();
        // held by fingers, the windows keep where they start from: the fingers still say how far they are
        let p = if old.held.is_some() { 0.0 } else { old.progress(animation::duration(), self.animations_on()) };
        let mut items: Vec<(Window, Rect)> = old
            .tiles
            .iter()
            .filter(|t| t.window.alive() && self.overview_rect(&t.window).is_some() && gone.is_none_or(|g| *g != t.window))
            .map(|t| (t.window.clone(), between(t.from, t.picture, p)))
            .collect();
        let mut known = old.known.clone();
        known.retain(|w| w.alive());
        // one with no picture yet waits for a later round: it has no size to lay out
        let on_desktop = self.minimized.iter().filter(|w| windows::desktop_of(w) == self.desktop && !self.under_minimised(w));
        let new: Vec<Window> = self.space.elements().chain(on_desktop).filter(|w| !known.contains(w) && w.geometry().size.w > 0).cloned().collect();
        for window in new {
            if let Some(rect) = self.overview_rect(&window) {
                known.push(window.clone());
                items.push((window, rect));
            }
        }
        let (views, mut tiles) = self.lay_out(&items, self.animations_on(), false);
        // a program that took its picture away has lost its title in Smithay: the title it had is kept
        for tile in tiles.iter_mut().filter(|t| t.label == UNTITLED) {
            if let Some(known) = old.tiles.iter().find(|o| o.window == tile.window && o.label != UNTITLED) {
                tile.label = known.label.clone();
            }
        }
        if tiles.is_empty() && had {
            eprintln!("overview: closed");
            self.pointer_back();
            return;
        }
        let chosen = keep.and_then(|w| tiles.iter().position(|t| t.window == w)).unwrap_or(index.min(tiles.len().saturating_sub(1)));
        let band = Band::at(self.frames.text);
        self.overview = Some(Overview { views, tiles, band, chosen, since: now, press: None, known, rename: old.rename, pending: old.pending, leaving: None, held: old.held, full: old.full, cube: old.cube, side: old.side, scroll: old.scroll });
    }

    /// The keys while a desktop's name is typed: letters and Backspace change it, Return keeps it, Escape gives it up.
    fn rename_key(&mut self, key: OverviewKey) {
        match key {
            OverviewKey::Text(c) => {
                if let Some(r) = self.overview.as_mut().and_then(|o| o.rename.as_mut()) {
                    r.typed(c);
                }
            }
            OverviewKey::Backspace => {
                if let Some(r) = self.overview.as_mut().and_then(|o| o.rename.as_mut()) {
                    r.backspace();
                }
            }
            OverviewKey::Choose => self.commit_rename(),
            OverviewKey::Cancel => {
                if let Some(o) = self.overview.as_mut() {
                    o.rename = None;
                }
            }
            _ => {}
        }
    }

    /// Keeps the name typed for a desktop.
    fn commit_rename(&mut self) {
        let Some(r) = self.overview.as_mut().and_then(|o| o.rename.take()) else { return };
        self.name_desktop(r.desktop, &r.text);
    }

    /// Starts typing a desktop's name in the strip, with the name it has.
    fn begin_rename(&mut self, desktop: usize) {
        let text = self.layout.names.get(desktop).cloned().unwrap_or_default();
        if let Some(o) = self.overview.as_mut() {
            o.pending = None;
            o.rename = Some(Rename { desktop, text, untouched: true });
        }
    }

    /// A tap on a desktop of the strip: a second one soon after makes a rename, and a single one goes there once no second
    /// comes (see `check_overview`).
    fn tap_desktop(&mut self, desktop: usize) {
        if self.browsing_cube() {
            self.cube_tap(desktop);
            return;
        }
        let Some(pending) = self.overview.as_ref().map(|o| o.pending) else { return };
        if pending.is_some_and(|(d, at)| d == desktop && at.elapsed() < DOUBLE) {
            self.begin_rename(desktop);
        } else if let Some(o) = self.overview.as_mut() {
            o.pending = Some((desktop, Instant::now()));
            // nothing else may happen to wake the session: a timer brings the round that goes there (`check_overview`)
            if let Err(e) = self.handle.insert_source(Timer::from_duration(DOUBLE), |_, _, _| TimeoutAction::Drop) {
                eprintln!("zohara-session: no timer for a tap on a desktop: {e}");
                self.go_desktop(desktop);
            }
        }
    }

    /// Goes to a desktop of the strip and leaves the overview.
    fn go_desktop(&mut self, desktop: usize) {
        if self.browsing_cube() {
            self.cube_tap(desktop);
            return;
        }
        eprintln!("overview: went to desktop {desktop}");
        self.close_overview();
        self.switch_desktop(desktop);
    }

    /// The keys of the open overview.
    pub fn overview_key(&mut self, key: OverviewKey) {
        if self.browsing_cube() {
            self.cube_key(key);
            return;
        }
        if self.overview.as_ref().is_some_and(|o| o.leaving.is_some()) {
            return;
        }
        if self.overview.as_ref().is_some_and(|o| o.rename.is_some()) {
            self.rename_key(key);
            return;
        }
        match key {
            OverviewKey::Cancel => {
                self.leave_overview();
            }
            OverviewKey::Choose => {
                let chosen = self.overview.as_ref().map(|o| o.chosen).unwrap_or(0);
                self.choose_tile(chosen);
            }
            OverviewKey::Close => {
                let chosen = self.overview.as_ref().map(|o| o.chosen).unwrap_or(0);
                self.close_tile(chosen);
            }
            _ => {
                let Some(o) = self.overview.as_mut() else { return };
                let (view, cols) = o.view_of(o.chosen);
                o.chosen = move_mark(o.chosen, key, view, cols, o.tiles.len());
            }
        }
    }

    /// Goes to the window of tile `i` and leaves the overview.
    fn choose_tile(&mut self, i: usize) {
        let window = self.overview.as_ref().and_then(|o| o.tiles.get(i)).map(|t| t.window.clone());
        eprintln!("overview: chose tile {i}");
        self.choose_window(window);
    }

    /// Leaves the overview and goes to `window`, whichever desktop it is on.
    fn choose_window(&mut self, window: Option<Window>) {
        let cube = self.browsing_cube();
        self.close_overview();
        if let Some(window) = window.filter(|w| w.alive()) {
            self.focus_window(&window);
            // the cube has been looked at enough: the desktop is there at once
            if cube {
                self.cube = None;
                self.sliding.clear();
                self.leaving.retain(|l| l.sideways.is_none());
            }
        }
    }

    /// Moves a window of the side panel to desktop `to`, with its dialogs; the overview stays.
    fn move_row(&mut self, i: usize, to: usize) {
        let Some((from, window)) = self.overview.as_ref().and_then(|o| o.side_window(i)).map(|(g, w)| (g.desktop, w.window.clone())) else { return };
        if from == Some(to) || to >= self.layout.count() || !window.alive() {
            return;
        }
        eprintln!("overview: moved panel window {i} to desktop {to}");
        if to == self.desktop {
            // onto the desktop on the screens: it comes from where it waits
            for w in self.family_of(&window) {
                windows::set_sticky(&w, false);
                windows::set_desktop(&w, to);
            }
            self.show_here();
            self.settle_desktops();
        } else {
            self.send_to_desktop(&window, to, false);
        }
        if self.overview.is_some() {
            let front = self.overview_desktop();
            self.cube_tray(front);
        }
    }

    /// Asks the window of tile `i` to close, and takes it out of the overview.
    fn close_tile(&mut self, i: usize) {
        let Some(window) = self.overview.as_ref().and_then(|o| o.tiles.get(i)).map(|t| t.window.clone()) else { return };
        eprintln!("overview: closed tile {i}");
        windows::close(&window);
        self.overview_relayout(Some(&window), None, i);
    }

    /// Sends the window of tile `i` to desktop `to`, and it leaves the overview; the others keep their places.
    fn move_tile(&mut self, i: usize, to: usize) {
        let Some(window) = self.overview.as_ref().and_then(|o| o.tiles.get(i)).map(|t| t.window.clone()) else { return };
        eprintln!("overview: moved tile {i} to desktop {to}");
        if to == self.desktop && self.space.element_location(&window).is_none() {
            // from the tray of another desktop back to the one on the screens
            for w in self.family_of(&window) {
                windows::set_desktop(&w, to);
            }
            self.show_here();
        } else {
            self.send_to_desktop(&window, to, false);
        }
        self.overview_relayout(Some(&window), None, i);
    }

    /// A pointer button while the overview is open. It takes every button: a click chooses, closes or moves, and a click
    /// on nothing leaves it. True, always, while the overview is open.
    pub fn overview_button(&mut self, code: u32, pressed: bool) -> bool {
        let at = self.pointer_location;
        // the strip and the tray are pressed as ever; everywhere else is the cube's
        if self.browsing_cube() && self.overview.as_ref().is_some_and(|o| if pressed { o.aim(at) == Aim::Nothing } else { o.press.is_none_or(|p| p.finger.is_some()) }) {
            if code == BTN_LEFT {
                if pressed { self.cube_press(at) } else { self.cube_release(at) }
            }
            return true;
        }
        // a press while a name is typed keeps the name and goes no further
        if pressed && self.overview.as_ref().is_some_and(|o| o.rename.is_some()) {
            self.commit_rename();
            return true;
        }
        let Some(o) = self.overview.as_mut() else { return false };
        if o.leaving.is_some() {
            return true;
        }
        if pressed {
            let aim = o.aim(at);
            o.press = Some(Press::new(code, at, aim, o.scroll));
            return true;
        }
        let Some(press) = o.press.filter(|p| p.code == code && p.finger.is_none()) else { return true };
        o.press = None;
        self.overview_release(press, at);
        true
    }

    /// What a press does when it is let go at `at`.
    fn overview_release(&mut self, press: Press, at: Point<f64, Logical>) {
        let shown = self.overview_desktop();
        let Some(o) = self.overview.as_ref() else { return };
        let release = o.aim(at);
        let target = o.drop_desktop(release);
        // a press that scrolled the panel does nothing more
        if press.scrolls {
            return;
        }
        let then = match (press.code, press.aim, release) {
            (BTN_LEFT | BTN_MIDDLE, Aim::Cross(i), Aim::Cross(j)) if i == j => Then::Close(i),
            (BTN_MIDDLE, Aim::Tile(i), Aim::Tile(j)) if i == j => Then::Close(i),
            (BTN_LEFT, Aim::Tile(i), Aim::Tile(j)) if i == j && !press.moved => Then::Choose(i),
            (BTN_LEFT, Aim::Tile(i), _) if press.moved && target.is_some_and(|d| d != shown) => Then::Move(i, target.unwrap_or(shown)),
            (BTN_LEFT, Aim::PanelRow(i), Aim::PanelRow(j)) if i == j && !press.moved => Then::Goto(i),
            (BTN_LEFT, Aim::PanelRow(i), _) if press.moved && target.is_some() => Then::MoveRow(i, target.unwrap_or(shown)),
            (BTN_LEFT, Aim::PanelGroup(g), Aim::PanelGroup(h)) if g == h && !press.moved => o.side.get(g).and_then(|g| g.desktop).map_or(Then::Nothing, Then::Turn),
            (BTN_LEFT, Aim::Desktop(d), Aim::Desktop(e)) if d == e => Then::Tap(d),
            (BTN_LEFT, Aim::Desktop(d), Aim::Desktop(e)) if press.moved => Then::MoveDesktop(d, e),
            (BTN_LEFT, Aim::Add, Aim::Add) => Then::Add,
            (BTN_LEFT, Aim::Remove(d), Aim::Remove(e)) if d == e => Then::Remove(d),
            (BTN_LEFT | BTN_MIDDLE, Aim::Nothing, Aim::Nothing) => Then::Leave,
            _ => Then::Nothing,
        };
        match then {
            Then::Nothing => {}
            Then::Leave => {
                self.leave_overview();
            }
            Then::Choose(i) => self.choose_tile(i),
            Then::Close(i) => self.close_tile(i),
            Then::Move(i, d) => self.move_tile(i, d),
            Then::MoveRow(i, d) => self.move_row(i, d),
            Then::Goto(i) => {
                let window = self.overview.as_ref().and_then(|o| o.side_window(i)).map(|(_, w)| w.window.clone());
                eprintln!("overview: chose panel window {i}");
                self.choose_window(window);
            }
            Then::Turn(d) => self.cube_tap(d),
            Then::Tap(d) => self.tap_desktop(d),
            Then::MoveDesktop(d, e) => {
                // a tap still waiting was meant for the strip as it was
                if let Some(o) = self.overview.as_mut() {
                    o.pending = None;
                }
                self.move_desktop(d, e);
            }
            Then::Add | Then::Remove(_) => {
                // a tap still waiting was meant for the strip as it was
                if let Some(o) = self.overview.as_mut() {
                    o.pending = None;
                }
                match then {
                    Then::Remove(d) => self.remove_desktop(d),
                    _ => self.add_desktop(),
                }
            }
        }
    }

    /// A finger put down while the overview is open: a tap goes to, closes or leaves as a click does. True when it was open.
    pub fn overview_touch(&mut self, slot: TouchSlot, at: Point<f64, Logical>) -> bool {
        // one finger on the side panel at a time: others wait until it is lifted
        if self.overview.as_ref().and_then(|o| o.press).is_some_and(|p| p.finger.is_some_and(|f| f != slot)) {
            return true;
        }
        if self.browsing_cube() && self.overview.as_ref().is_some_and(|o| o.aim(at) == Aim::Nothing) {
            self.cube_press(at);
            return true;
        }
        if self.overview.as_ref().is_some_and(|o| o.rename.is_some()) {
            self.commit_rename();
            return true;
        }
        if self.overview.as_ref().is_some_and(|o| o.leaving.is_some()) {
            return true;
        }
        let Some(aim) = self.overview.as_ref().map(|o| o.aim(at)) else { return false };
        match aim {
            Aim::Tile(i) => self.choose_tile(i),
            Aim::Cross(i) => self.close_tile(i),
            Aim::Desktop(d) => self.go_desktop(d),
            Aim::Add => self.add_desktop(),
            Aim::Remove(d) => self.remove_desktop(d),
            Aim::Nothing => self.leave_overview(),
            // the side panel: what the finger does is known when it moves or lifts
            Aim::PanelRow(_) | Aim::PanelGroup(_) | Aim::Panel => {
                if let Some(o) = self.overview.as_mut() {
                    o.press = Some(Press { finger: Some(slot), ..Press::new(BTN_LEFT, at, aim, o.scroll) });
                }
            }
        }
        true
    }

    /// The pointer moved: the cube follows a press on it, and a press on anything else becomes a drag or a scroll.
    pub fn overview_motion(&mut self, at: Point<f64, Logical>) {
        if self.browsing_cube() && self.overview.as_ref().is_some_and(|o| o.press.is_none()) {
            self.cube_motion(at);
            return;
        }
        // the mouse does not move what a finger holds
        if self.overview.as_ref().and_then(|o| o.press).is_some_and(|p| p.finger.is_none()) {
            self.press_moved(at);
        }
    }

    /// Records how far a press has moved, so that a press on a window that moves is a drag.
    fn press_moved(&mut self, at: Point<f64, Logical>) {
        let Some(o) = self.overview.as_mut().filter(|o| o.leaving.is_none()) else { return };
        let Some(mut p) = o.press else { return };
        p.last = at;
        if !p.moved && (at.x - p.at.x).hypot(at.y - p.at.y) > DRAG {
            p.moved = true;
            p.since = Instant::now();
            p.scrolls = p.would_scroll(at);
        }
        o.press = Some(p);
        if p.scrolls {
            let panel = o.views.iter().filter_map(|v| v.panel).find(|r| r.to_f64().contains(p.at));
            let Some(panel) = panel else { return };
            let to = (p.scrolled - (at.y - p.at.y).round() as i32).clamp(0, o.most_scroll(panel));
            if to != o.scroll {
                o.scroll = to;
                log_panel(o);
            }
        }
    }

    /// Called every round: the overview ends when the screen locks, a window is full screen, or no window and no screen
    /// it was made for is left. Windows that closed or left the desktop are taken out of it.
    pub fn check_overview(&mut self) {
        self.cube_browse_round();
        let Some(o) = self.overview.as_ref() else { return };
        let locked = self.lock.locked;
        let full = self.space.outputs().filter_map(|out| self.fullscreen_on(out)).any(|w| !o.full.contains(&w));
        // a launcher or a password question of the shell's must be typed into
        if locked || full || self.shell_menu_has_keyboard() {
            self.close_overview();
            return;
        }
        // leaving: the windows have gone back to their places when the time is up
        if let Some(at) = o.leaving {
            if at.elapsed() >= animation::duration() {
                self.close_overview();
            }
            return;
        }
        // a single tap on a desktop goes there once no second tap has come
        if let Some((d, _)) = o.pending.filter(|(_, at)| at.elapsed() >= DOUBLE) {
            self.go_desktop(d);
            return;
        }
        if let Some(front) = o.cube.as_ref().map(|c| (c.front(), c.tray)) {
            let (desktop, shown) = front;
            let now: Vec<Window> = self.windows_for_tray(desktop).into_iter().map(|(w, _)| w).collect();
            let changed = desktop != shown || now.len() != o.tiles.len() || o.tiles.iter().any(|t| !now.contains(&t.window) || t.minimised != self.minimized.contains(&t.window));
            let side = self.side_groups();
            // not under a press: what is being dragged stays in the hand
            if o.press.is_none() && changed {
                self.cube_tray(desktop);
            } else if o.press.is_none() && o.side != side {
                if let Some(o) = self.overview.as_mut() {
                    o.side = side;
                    log_panel(o);
                }
            }
            return;
        }
        // a window that closed, left the desktop, or was minimised or brought back since the grid was made
        let gone = o.tiles.iter().any(|t| !t.window.alive() || self.overview_rect(&t.window).is_none() || t.minimised != self.minimized.contains(&t.window));
        let screens = o.views.iter().any(|v| self.space.output_geometry(&v.output) != Some(v.area)) || self.space.outputs().count() != o.views.len();
        let new = self.space.elements().any(|w| w.alive() && w.geometry().size.w > 0 && !o.known.contains(w));
        if gone || screens || new {
            let keep = o.tiles.get(o.chosen).map(|t| t.window.clone());
            let index = o.chosen;
            self.overview_relayout(None, keep, index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktops;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    fn size(w: i32, h: i32) -> Size<i32, Logical> {
        (w, h).into()
    }

    fn inside_rect(outer: Rect, inner: Rect) -> bool {
        inner.loc.x >= outer.loc.x
            && inner.loc.y >= outer.loc.y
            && inner.loc.x + inner.size.w <= outer.loc.x + outer.size.w
            && inner.loc.y + inner.size.h <= outer.loc.y + outer.size.h
    }

    fn overlap(a: Rect, b: Rect) -> bool {
        a.loc.x < b.loc.x + b.size.w && b.loc.x < a.loc.x + a.size.w && a.loc.y < b.loc.y + b.size.h && b.loc.y < a.loc.y + a.size.h
    }

    /// The layout checked the same way for any number of windows.
    fn check_layout(area: Rect, sizes: &[Size<i32, Logical>]) -> Arranged {
        let a = arrange(area, sizes, Band::at(1.0)).expect("room for the windows");
        assert_eq!(a.cells.len(), sizes.len());
        for (i, c) in a.cells.iter().enumerate() {
            assert!(inside_rect(area, c.cell), "cell {i} is inside the area: {c:?}");
            assert!(inside_rect(c.cell, c.picture), "picture {i} is inside its cell: {c:?}");
            assert!(c.picture.size.w > 0 && c.picture.size.h > 0, "picture {i} has a size");
            for (j, d) in a.cells.iter().enumerate().skip(i + 1) {
                assert!(!overlap(c.cell, d.cell), "cells {i} and {j} do not overlap");
            }
            let (sw, sh) = (f64::from(sizes[i].w), f64::from(sizes[i].h));
            // a picture smaller than the window keeps its proportions (small ones are rounded more)
            if c.picture.size.w >= 50 && c.picture.size.h >= 50 && sw >= 50.0 && sh >= 50.0 {
                let (pw, ph) = (f64::from(c.picture.size.w), f64::from(c.picture.size.h));
                assert!(((pw / ph) / (sw / sh) - 1.0).abs() < 0.03, "proportions of {i}: {pw}x{ph} for {sw}x{sh}");
            }
        }
        a
    }

    #[test]
    fn the_first_key_of_a_rename_takes_the_old_names_place() {
        let mut r = Rename { desktop: 0, text: "Mail".into(), untouched: true };
        "Home".chars().for_each(|c| r.typed(c));
        assert_eq!(r.text, "Home");
        r.backspace();
        assert_eq!(r.text, "Hom");
        let mut r = Rename { desktop: 0, text: "Mail".into(), untouched: true };
        r.typed('\n');
        assert_eq!(r.text, "Mail", "a control character is not typing");
        r.backspace();
        assert_eq!(r.text, "");
    }

    #[test]
    fn a_held_overview_goes_on_from_where_it_is() {
        for share in [0.0, 0.3, 0.9, 1.0] {
            assert!((animation::ease(time_at(share)) - share).abs() < 1e-9);
        }
    }

    #[test]
    fn the_desktops_stand_down_the_left_and_the_windows_beside_them() {
        let usable = rect(0, 0, 1920, 1032);
        for count in [1, 4, 12] {
            let (strip, grid) = split(usable, count, Band::at(1.0), StripAt::Side);
            assert_eq!(strip.len(), count);
            assert!(strip.iter().all(|r| inside_rect(usable, *r) && r.size.h > 0 && r.loc.x + r.size.w <= grid.loc.x), "{strip:?} {grid:?}");
            assert!(strip.windows(2).all(|w| w[0].loc.y + w[0].size.h <= w[1].loc.y), "{strip:?}");
            assert!(inside_rect(usable, grid));
        }
    }

    #[test]
    fn a_carried_window_is_small_and_keeps_its_shape() {
        let picture = size(800, 500);
        let small = carried(picture, Band::at(1.0));
        assert!(small.w <= STRIP_TILE * 3 / 5 && small.h < picture.h / 3, "{small:?}");
        assert!((f64::from(small.w) / f64::from(small.h) - 1.6).abs() < 0.1, "{small:?}");
    }

    #[test]
    fn no_window_no_grid() {
        let a = arrange(rect(0, 0, 1280, 800), &[], Band::at(1.0)).expect("nothing to place");
        assert!(a.cells.is_empty());
    }

    #[test]
    fn one_window_is_centred_in_the_area_and_never_grown() {
        let area = rect(0, 0, 1280, 800);
        let a = check_layout(area, &[size(640, 400)]);
        assert_eq!(a.cols, 1);
        let p = a.cells[0].picture;
        assert_eq!(p.size, size(640, 400), "at its own size when it fits");
        let big = check_layout(area, &[size(2560, 1600)]);
        assert!(big.cells[0].picture.size.w <= 1280 && big.cells[0].picture.size.w > 600, "shrunk to fit: {:?}", big.cells[0]);
    }

    #[test]
    fn two_windows_side_by_side_on_a_wide_screen() {
        let area = rect(0, 0, 1280, 800);
        let a = check_layout(area, &[size(1280, 800), size(1280, 800)]);
        assert_eq!(a.cols, 2, "two columns beat two rows on a wide screen");
        assert_eq!(a.cells[0].cell.loc.y, a.cells[1].cell.loc.y);
    }

    #[test]
    fn seven_and_forty_windows_fit_without_overlap() {
        let area = rect(0, 0, 1280, 800);
        let mixed = [size(1280, 800), size(800, 1000), size(400, 300), size(1920, 1080), size(640, 480), size(300, 900), size(1024, 768)];
        check_layout(area, &mixed);
        let forty: Vec<Size<i32, Logical>> = (0..40).map(|i| if i % 3 == 0 { size(1280, 800) } else { size(800, 500) }).collect();
        let a = check_layout(area, &forty);
        assert_eq!(a.cells.len(), 40);
    }

    #[test]
    fn a_grid_inside_a_screen_with_a_bar_and_a_strip_keeps_to_its_room() {
        let usable = rect(0, 44, 1280, 756);
        let (strip, grid) = split(usable, desktops::DEFAULT, Band::at(1.0), StripAt::Top);
        assert_eq!(strip.len(), desktops::DEFAULT);
        assert!(strip.iter().all(|r| inside_rect(usable, *r)));
        assert!(inside_rect(usable, grid));
        assert!(strip.iter().all(|r| !overlap(*r, grid)), "the strip is above the grid");
        let sizes: Vec<Size<i32, Logical>> = (0..9).map(|_| size(1280, 800)).collect();
        let a = check_layout(grid, &sizes);
        assert!(a.cells.iter().all(|c| inside_rect(grid, c.cell)));
    }

    #[test]
    fn a_program_without_an_icon_gets_its_initial_on_a_disc() {
        assert_eq!(badge_initial("  firefox"), Some('F'));
        assert_eq!(badge_initial("9 files"), Some('9'));
        assert_eq!(badge_initial("--- ..."), None, "no letter: no badge letter");
        assert_eq!(badge_colour("Terminal"), badge_colour("Terminal"), "the same title, the same colour");
        assert!(BADGES.contains(&badge_colour("anything at all")));
    }

    #[derive(Debug, Clone)]
    struct Pixels(i32);

    impl Texture for Pixels {
        fn width(&self) -> u32 {
            self.0 as u32
        }

        fn height(&self) -> u32 {
            self.0 as u32
        }

        fn format(&self) -> Option<Fourcc> {
            None
        }
    }

    #[test]
    fn the_whole_icon_is_drawn_at_the_marks_size() {
        use smithay::backend::renderer::element::Element;
        for pixels in [16, 64, 512] {
            let e = icon_picture(Id::new(), ContextId::new(), (0.0, 0.0).into(), Pixels(pixels), 18);
            let whole = f64::from(pixels);
            assert_eq!(e.src(), Rectangle::new((0.0, 0.0).into(), (whole, whole).into()), "all of a {pixels} pixel icon");
            assert_eq!(e.geometry(Scale::from(2.0)).size, (36, 36).into(), "at its size on the screen");
        }
    }

    #[test]
    fn a_minimised_window_is_on_its_screen_or_the_first_one() {
        assert_eq!(home_view(Some(1), false), Some(1));
        assert_eq!(home_view(Some(1), true), Some(1), "a minimised window keeps its screen");
        assert_eq!(home_view(None, true), Some(0), "with no screen, the first one");
        assert_eq!(home_view(None, false), None, "a window on no screen is left out");
    }

    #[test]
    fn leaving_puts_each_picture_back_on_its_window() {
        let (picture, home) = (rect(100, 100, 200, 120), rect(0, 40, 1280, 760));
        assert_eq!(between(picture, home, animation::ease(0.0)), picture, "it starts where the grid has it");
        assert_eq!(between(picture, home, animation::ease(1.0)), home, "and ends where the window is");
        let middle = between(picture, home, 0.5);
        assert!(middle.size.w > picture.size.w && middle.size.w < home.size.w, "it grows on the way");
    }

    #[test]
    fn no_room_means_no_grid() {
        assert!(arrange(rect(0, 0, 10, 10), &[size(100, 100); 3], Band::at(1.0)).is_none());
    }

    #[test]
    fn a_window_is_never_shown_larger_than_it_is() {
        assert_eq!(fit(size(100, 50), size(500, 500)), size(100, 50));
        assert_eq!(fit(size(1000, 500), size(500, 500)), size(500, 250));
        assert_eq!(fit(size(500, 1000), size(500, 500)), size(250, 500));
        assert_eq!(fit(size(0, 0), size(10, 10)), size(1, 1), "a window with no size counts as one point");
    }

    #[test]
    fn the_strip_has_a_tile_for_each_desktop_inside_its_place() {
        let area = rect(0, 0, 1000, 48);
        let tiles = desktop_tiles(area, desktops::DEFAULT, STRIP_TILE);
        assert_eq!(tiles.len(), desktops::DEFAULT);
        assert!(tiles.iter().all(|t| inside_rect(area, *t)));
        assert!(tiles.windows(2).all(|p| !overlap(p[0], p[1])));
        assert!(desktop_tiles(area, 0, STRIP_TILE).is_empty());
        assert_eq!(desktop_tiles(rect(0, 0, 100000, 48), 1, STRIP_TILE)[0].size.w, STRIP_TILE, "the widest is capped");
    }

    #[test]
    fn a_picture_moves_from_its_place_to_its_cell() {
        let from = rect(100, 100, 400, 300);
        let to = rect(20, 60, 200, 150);
        assert_eq!(between(from, to, 0.0), from);
        assert_eq!(between(from, to, 1.0), to);
        assert_eq!(between(from, to, 0.5), rect(60, 80, 300, 225));
        assert_eq!(between(from, to, 3.0), to, "past the end stays there");
    }

    #[test]
    fn the_cross_is_in_the_top_right_of_the_title() {
        let picture = rect(100, 100, 200, 150);
        let cross = cross_at(picture, LABEL);
        assert_eq!(cross.size, size(CROSS, CROSS));
        assert!(cross.loc.y >= picture.loc.y - LABEL && cross.loc.y + CROSS <= picture.loc.y);
        assert!(cross.loc.x + CROSS <= picture.loc.x + picture.size.w);
    }

    #[test]
    fn the_mark_moves_within_its_screen_and_wraps_for_tab() {
        let view = 0..6;
        assert_eq!(move_mark(0, OverviewKey::Right, view.clone(), 3, 6), 1);
        assert_eq!(move_mark(5, OverviewKey::Right, view.clone(), 3, 6), 5, "stops at the last");
        assert_eq!(move_mark(0, OverviewKey::Left, view.clone(), 3, 6), 0);
        assert_eq!(move_mark(4, OverviewKey::Up, view.clone(), 3, 6), 1);
        assert_eq!(move_mark(1, OverviewKey::Up, view.clone(), 3, 6), 1, "no row above");
        assert_eq!(move_mark(1, OverviewKey::Down, view.clone(), 3, 6), 4);
        assert_eq!(move_mark(5, OverviewKey::Next, view.clone(), 3, 6), 0, "Tab goes round");
        assert_eq!(move_mark(0, OverviewKey::Previous, view.clone(), 3, 6), 5);
        assert_eq!(move_mark(0, OverviewKey::Next, 0..0, 1, 0), 0, "no window");
    }

    #[test]
    fn a_view_on_a_second_screen_is_not_left_by_the_arrows() {
        // windows 2 to 4 are on the second screen, one row of three
        assert_eq!(move_mark(2, OverviewKey::Left, 2..5, 3, 5), 2);
        assert_eq!(move_mark(4, OverviewKey::Right, 2..5, 3, 5), 4);
        assert_eq!(move_mark(4, OverviewKey::Down, 2..5, 3, 5), 4);
    }

    #[test]
    fn keys_are_recognised() {
        assert_eq!(OverviewKey::of(xkb::KEY_Tab, false), Some(OverviewKey::Next));
        assert_eq!(OverviewKey::of(xkb::KEY_Tab, true), Some(OverviewKey::Previous));
        assert_eq!(OverviewKey::of(xkb::KEY_ISO_Left_Tab, true), Some(OverviewKey::Previous));
        assert_eq!(OverviewKey::of(xkb::KEY_Return, false), Some(OverviewKey::Choose));
        assert_eq!(OverviewKey::of(xkb::KEY_KP_Enter, false), Some(OverviewKey::Choose));
        assert_eq!(OverviewKey::of(xkb::KEY_Delete, false), Some(OverviewKey::Close));
        assert_eq!(OverviewKey::of(xkb::KEY_Escape, false), Some(OverviewKey::Cancel));
        assert_eq!(OverviewKey::of(xkb::KEY_Up, false), Some(OverviewKey::Up));
        assert_eq!(OverviewKey::of(xkb::KEY_a, false), None, "typed letters are not the overview's");
    }

    #[test]
    fn a_point_is_on_a_desktop_then_a_cross_then_a_cell() {
        let strips = [(0, rect(0, 0, 100, 48)), (1, rect(108, 0, 100, 48))];
        let tiles = [(rect(180, 80, 14, 14), rect(100, 60, 200, 200))];
        let at = |x: f64, y: f64| (x, y).into();
        assert_eq!(aim_at(at(120.0, 10.0), &strips, &[], &tiles), Aim::Desktop(1));
        assert_eq!(aim_at(at(185.0, 85.0), &strips, &[], &tiles), Aim::Cross(0));
        assert_eq!(aim_at(at(150.0, 150.0), &strips, &[], &tiles), Aim::Tile(0));
        assert_eq!(aim_at(at(10.0, 300.0), &strips, &[], &tiles), Aim::Nothing);
        assert_eq!(aim_at(at(100.0, 48.0), &strips, &[], &tiles), Aim::Nothing, "the edge is past the strip");
    }

    #[test]
    fn a_desktop_is_shown_small_above_its_name() {
        let tile = rect(100, 0, 200, 96);
        let (corner, by) = miniature(tile, rect(0, 0, 1280, 800), Band::at(1.0));
        let small = rect(corner.x, corner.y, (1280.0 * by) as i32, (800.0 * by) as i32);
        assert!(by > 0.05 && by < 0.2);
        assert!(inside_rect(rect(100, 0, 200, 96 - NAME_BAND), small), "{small:?}");
    }

    #[test]
    fn titles_are_cleaned_and_shortened() {
        assert_eq!(clean_title("a\nb\u{7}c"), "a b c");
        assert_eq!(clean_title(&"x".repeat(500)).chars().count(), TITLE_MAX);
    }

    #[test]
    fn the_pictures_are_painted_at_their_size_with_no_font() {
        let k = 2;
        let pixels = paint_tile(None, "Title", (100, 50), true, false, false, false, k, Band::at(1.0));
        let (bw, bh) = ((100 + 2 * RING) * k, (50 + LABEL + 2 * RING) * k);
        assert_eq!(pixels.len(), (bw * bh * 4) as usize);
        assert!(pixels.iter().any(|b| *b != 0), "the frame and the cross are drawn");
        let strip = paint_strip(None, "Work", (120, 48), (true, true, true), false, 1, Band::at(1.0));
        assert_eq!(strip.len(), 120 * 48 * 4);
    }

    #[test]
    fn the_plus_and_the_crosses_are_looked_at_before_the_desktops() {
        let strips = [(0, rect(0, 0, 100, 48)), (1, rect(108, 0, 100, 48))];
        let plus = rect(216, 0, 60, 48);
        let cross = strip_cross_at(strips[1].1);
        let marks = [(Aim::Add, plus), (Aim::Remove(1), cross)];
        let at = |x: f64, y: f64| (x, y).into();
        assert_eq!(aim_at(at(240.0, 20.0), &strips, &marks, &[]), Aim::Add);
        assert_eq!(aim_at(at(200.0, 20.0), &strips, &marks, &[]), Aim::Desktop(1), "a desktop away from the marks");
        assert_eq!(aim_at(at(cross.loc.x as f64 + 6.0, cross.loc.y as f64 + 6.0), &strips, &marks, &[]), Aim::Remove(1));
    }

    #[test]
    fn a_strip_cross_is_in_the_top_right_of_its_desktop() {
        let tile = rect(100, 40, 80, 96);
        let c = strip_cross_at(tile);
        assert_eq!(c.size, size(STRIP_CROSS, STRIP_CROSS));
        assert!(inside_rect(tile, c), "inside the desktop's place");
        assert!(c.loc.x + c.size.w > tile.loc.x + tile.size.w - 16 && c.loc.y < tile.loc.y + 8, "in the top right corner");
    }

    #[test]
    fn a_label_without_a_font_is_left_as_it_is() {
        assert_eq!(fitted(None, "A long window title", 20.0, 10.0), "A long window title");
    }

    #[test]
    fn the_overview_band_grows_with_the_text_and_is_the_usual_at_one() {
        let one = Band::at(1.0);
        assert_eq!((one.label, one.strip, one.name, one.tile), (LABEL, STRIP, NAME_BAND, STRIP_TILE));
        let two = Band::at(2.0);
        assert_eq!((two.label, two.strip, two.name, two.tile), (LABEL * 2, STRIP * 2, NAME_BAND * 2, STRIP_TILE * 2));
        // the name's letters fit the band: a line of the text size and its height
        assert!(two.label as f32 >= two.text * 1.2 * 0.8, "{two:?}");
    }

    #[test]
    fn at_two_the_grid_still_lays_out_inside_the_screen() {
        let band = Band::at(2.0);
        let area = rect(0, 0, 1280, 800);
        let sizes = [size(640, 400), size(640, 400), size(640, 400), size(640, 400), size(640, 400)];
        let a = arrange(area, &sizes, band).expect("room for the windows");
        for cell in &a.cells {
            assert!(inside_rect(area, cell.cell), "{cell:?}");
            assert!(cell.picture.loc.y >= cell.cell.loc.y + band.label, "the picture is under its title: {cell:?}");
        }
    }

}
