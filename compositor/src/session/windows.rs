//! Where windows are and how big: maximised, full screen and minimised windows, the part of the screen windows may use
//! (what the bars leave free), what is under a point, and who has the keyboard.

use std::{
    cell::{RefCell, RefMut},
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

use crate::config::DragSnap;
use crate::frame::layouts;
use crate::frame::of_program;
use crate::window_memory;
use crate::window_rule;
use smithay::{
    backend::renderer::utils::with_renderer_surface_state,
    wayland::compositor::with_states,
    desktop::{LayerMap, LayerSurface, Window, WindowSurfaceType, layer_map_for_output, space::RenderZindex},
    output::Output,
    reexports::{wayland_protocols::xdg::shell::server::xdg_toplevel, wayland_server::{Resource, protocol::wl_surface::WlSurface}},
    utils::{IsAlive, Logical, Point, Rectangle, SERIAL_COUNTER, Size},
    wayland::shell::wlr_layer::{KeyboardInteractivity, Layer},
};

use crate::{
    animation::stretch,
    config::Start,
    frame::Part,
    state::State,
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Normal,
    Maximized,
    /// Half or a quarter of the screen, beside other windows.
    Snapped(Side),
    /// One or two of the three columns of a screen cut in thirds, full height (a snap layout).
    Columns(Columns),
    Fullscreen,
}

/// Columns of a third of the screen each, counted from 0: `first` to `last`, both included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Columns {
    pub first: u8,
    pub last: u8,
}

impl Columns {
    pub const fn new(first: u8, last: u8) -> Self {
        Self { first, last }
    }
}

/// Whether a window takes a zone of its screen (a half, a quarter or columns), not all of it.
pub fn is_zone(mode: Mode) -> bool {
    matches!(mode, Mode::Snapped(_) | Mode::Columns(_))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Side {
    fn on_the_left(self) -> bool {
        matches!(self, Side::Left | Side::TopLeft | Side::BottomLeft)
    }

    /// `true` the upper quarter, `false` the lower one, `None` the whole height.
    fn upper(self) -> Option<bool> {
        match self {
            Side::Left | Side::Right => None,
            Side::TopLeft | Side::TopRight => Some(true),
            Side::BottomLeft | Side::BottomRight => Some(false),
        }
    }

    fn of(left: bool, upper: Option<bool>) -> Self {
        match (left, upper) {
            (true, None) => Side::Left,
            (false, None) => Side::Right,
            (true, Some(true)) => Side::TopLeft,
            (false, Some(true)) => Side::TopRight,
            (true, Some(false)) => Side::BottomLeft,
            (false, Some(false)) => Side::BottomRight,
        }
    }

    /// The same height on the other side of the screen: a quarter stays a quarter.
    pub fn moved(self, left: bool) -> Self {
        Side::of(left, self.upper())
    }

    /// One step up: a half becomes the upper quarter, a lower quarter the half. `None`: the whole screen.
    pub fn up(self) -> Option<Self> {
        match self.upper() {
            None => Some(Side::of(self.on_the_left(), Some(true))),
            Some(false) => Some(Side::of(self.on_the_left(), None)),
            Some(true) => None,
        }
    }

    /// One step down: a half becomes the lower quarter, an upper quarter the half. `None`: not snapped any more.
    pub fn down(self) -> Option<Self> {
        match self.upper() {
            None => Some(Side::of(self.on_the_left(), Some(false))),
            Some(true) => Some(Side::of(self.on_the_left(), None)),
            Some(false) => None,
        }
    }
}

/// How close to the edge of a screen a window must be dropped: a finger cannot be as exact as a pointer.
pub(crate) const EDGE_POINTER: f64 = 2.0;
pub(crate) const EDGE_FINGER: f64 = 24.0;
/// Dropped at a side edge this close to the top or bottom, the window takes a quarter.
const CORNER: f64 = 80.0;
/// A window moved less than this was not meant to go anywhere.
const MEANT: f64 = 24.0;

#[derive(Clone, Copy)]
enum DropAt {
    Part(Side),
    /// A zone of a snap layout, with the layout it belongs to.
    Zone(Mode, &'static [Mode]),
    Whole,
}

/// The outline of where a dragged window would land.
pub struct SnapHint {
    pub rect: Option<Rectangle<i32, Logical>>,
    pub id: smithay::backend::renderer::element::Id,
    pub commit: smithay::backend::renderer::utils::CommitCounter,
}

impl Default for SnapHint {
    fn default() -> Self {
        Self { rect: None, id: smithay::backend::renderer::element::Id::new(), commit: Default::default() }
    }
}

impl SnapHint {
    pub fn set(&mut self, rect: Option<Rectangle<i32, Logical>>) {
        if self.rect != rect {
            self.rect = rect;
            self.commit.increment();
        }
    }
}

/// A normal window made as tall, or as wide, as its screen (Mode stays Normal; `restore` keeps the old size).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stretch {
    Vertical,
    Horizontal,
}

/// What the compositor remembers about one window.
#[derive(Default)]
struct Placement {
    mode: Mode,
    /// What a full-screen window goes back to.
    before_fullscreen: Mode,
    /// Where the window was, and how big, before it was maximised, stretched or made full screen.
    restore: Option<Rectangle<i32, Logical>>,
    /// The way a normal window is stretched; only ever set while `mode` is Normal.
    stretched: Option<Stretch>,
    /// Where a minimised window, or one on another desktop, was.
    hidden_at: Point<i32, Logical>,
    /// The virtual desktop it is on, counted from 0.
    desktop: usize,
    /// Drawn and clicked before the other windows.
    above: bool,
    /// Drawn and clicked behind the other windows.
    below: bool,
    /// On every virtual desktop.
    sticky: bool,
    /// Whether the window has been moved fully onto the screen once its size was known.
    placed: bool,
    /// Opened at its remembered place: not centred.
    remembered: bool,
    /// Maximised because it opened in tablet mode: it goes back when the mode ends.
    by_tablet: bool,
    /// The app id its size is kept under, noted while it is open: Smithay forgets a window's app id and parent as soon as
    /// the program takes its picture away, which many do just before they close.
    program: Option<String>,
    /// The size a window had when it was dragged out of being maximised, until it has drawn its new one; and whether
    /// it has accepted the new one.
    pulled_from: Option<Size<i32, Logical>>,
    pulled_accepted: bool,
    /// When it was last the window in use, as a count from the start; 0 when it never was.
    used: u64,
    /// When the last ping was sent that no pong has answered yet.
    pinged: Option<Instant>,
    /// The ping went unanswered for too long (see `unresponsive`).
    not_responding: bool,
    /// What a window rule asked of how it looks and behaves.
    look: RuleLook,
    /// Where a window rule puts it once its size is known.
    rule_at: Option<RuleAt>,
    /// Kept out of screenshots and recordings. Once set it stays for the window's life.
    hidden_from_capture: bool,
    /// Small in a corner (`pip`).
    pip: Option<crate::pip::Pip>,
    /// A rule asked for it to open small (`pip = true`).
    wants_pip: bool,
}

#[derive(Clone, Copy, Default)]
struct RuleLook {
    opacity: Option<f32>,
    still: bool,
    corner_radius: Option<u8>,
    /// Whether our frame throws a shadow; `None`: as the settings say.
    shadow: Option<bool>,
    awake_fullscreen: bool,
    /// Resized in its proportions, always (`keep_aspect`).
    keep_aspect: bool,
    /// No frame of ours (`no_border`).
    no_border: bool,
}

/// A rule's place for a window: its top left corner, from the usable area's, or `None` for the middle.
type RuleAt = Option<(i32, i32)>;

/// How solid the window is drawn: as a rule or the person wants it, 1 when neither says.
pub fn opacity_of(window: &Window) -> f32 {
    placement(window).look.opacity.unwrap_or(1.0)
}

/// The least a window can be seen.
pub const LEAST_OPACITY: f32 = 0.2;

pub fn set_opacity(window: &Window, opacity: f32) {
    placement(window).look.opacity = Some(opacity.clamp(LEAST_OPACITY, 1.0));
}

/// The opacity after the wheel turned `notches` (down is positive, and lets more through).
pub fn wheeled(opacity: f32, notches: f64) -> f32 {
    ((f64::from(opacity) - 0.1 * notches).clamp(f64::from(LEAST_OPACITY), 1.0)) as f32
}

pub fn pip_of(window: &Window) -> Option<crate::pip::Pip> {
    placement(window).pip.clone()
}

pub fn set_pip(window: &Window, pip: Option<crate::pip::Pip>) {
    placement(window).pip = pip;
}

pub fn is_pip(window: &Window) -> bool {
    placement(window).pip.is_some()
}

/// The place and size a maximised or full-screen window is to go back to.
pub fn keep_restore(window: &Window, rect: Rectangle<i32, Logical>) {
    let mut p = placement(window);
    if p.mode != Mode::Normal {
        p.restore = Some(rect);
    }
}

pub fn set_by_tablet(window: &Window, on: bool) {
    placement(window).by_tablet = on;
}

/// Whether tablet mode maximised this window; asked once, as the mode ends.
pub fn take_by_tablet(window: &Window) -> bool {
    std::mem::take(&mut placement(window).by_tablet)
}

/// Maximised, or full screen from maximised.
pub fn is_or_was_maximised(window: &Window) -> bool {
    let p = placement(window);
    p.mode == Mode::Maximized || (p.mode == Mode::Fullscreen && p.before_fullscreen == Mode::Maximized)
}

/// Whether a rule switched the window's animations off.
pub fn is_still(window: &Window) -> bool {
    placement(window).look.still
}

/// Whether a rule keeps the window in its proportions when it is resized.
pub fn keeps_aspect(window: &Window) -> bool {
    placement(window).look.keep_aspect
}

/// Whether a rule says the window has no frame from us.
pub fn no_border(window: &Window) -> bool {
    placement(window).look.no_border
}

pub fn corner_radius_of(window: &Window) -> Option<u8> {
    placement(window).look.corner_radius
}

/// What a rule says about the shadow of the window's frame.
pub fn shadow_of(window: &Window) -> Option<bool> {
    placement(window).look.shadow
}

pub fn keeps_awake_fullscreen(window: &Window) -> bool {
    placement(window).look.awake_fullscreen
}

pub fn hidden_from_capture(window: &Window) -> bool {
    placement(window).hidden_from_capture
}

/// How many dialogs deep a modal chain is followed.
pub const MOST_CHAIN: usize = 8;

/// Follows `next` from `start` for at most `most` steps, and returns the last one reached. The walk stops early where
/// there is no next one, or where the next one is the same; a loop is cut by the step count, so it always ends.
pub fn follow<W: PartialEq>(start: W, most: usize, next: impl Fn(&W) -> Option<W>) -> W {
    let mut at = start;
    for _ in 0..most {
        match next(&at) {
            Some(n) if n != at => at = n,
            _ => break,
        }
    }
    at
}

/// The windows above `start` (its parent, that one's parent and so on), nearest first. A loop ends the walk.
pub fn above_in_line<W: Clone + PartialEq>(start: &W, most: usize, parent: impl Fn(&W) -> Option<W>) -> Vec<W> {
    let mut line: Vec<W> = Vec::new();
    let mut at = start.clone();
    while line.len() < most {
        match parent(&at) {
            Some(p) if p != *start && !line.contains(&p) => {
                line.push(p.clone());
                at = p;
            }
            _ => break,
        }
    }
    line
}

/// The windows of `all` that hang under `root`, however deep, each once and parents before their children.
pub fn below<W: Clone + PartialEq>(root: &W, all: &[W], parent: impl Fn(&W) -> Option<W>) -> Vec<W> {
    let mut family = vec![root.clone()];
    let mut next = 0;
    while next < family.len() {
        let of = family[next].clone();
        for w in all {
            if !family.contains(w) && parent(w).as_ref() == Some(&of) {
                family.push(w.clone());
            }
        }
        next += 1;
    }
    family.remove(0);
    family
}

/// Whether a minimised window comes back with a minimised one above it (`line`, its parents) on the same desktop. One
/// that is shown, or waits on another desktop, does not.
pub fn comes_back_with<W: PartialEq>(window: &W, line: &[W], down: &[W], desktop: impl Fn(&W) -> usize) -> bool {
    down.contains(window) && line.iter().any(|p| down.contains(p) && desktop(p) == desktop(window))
}

/// Whether a dialog asked to be modal (xdg-dialog-v1). Kept on its surface, so that it is known before the window is
/// mapped.
#[derive(Default)]
struct Modal(std::cell::Cell<bool>);

pub fn set_modal(surface: &WlSurface, modal: bool) {
    with_states(surface, |s| {
        s.data_map.insert_if_missing(Modal::default);
        if let Some(m) = s.data_map.get::<Modal>() {
            m.0.set(modal);
        }
    });
}

pub fn is_modal(window: &Window) -> bool {
    window.toplevel().is_some_and(|t| with_states(t.wl_surface(), |s| s.data_map.get::<Modal>().is_some_and(|m| m.0.get())))
}

/// The last count handed out for `Placement::used`.
static USED: AtomicU64 = AtomicU64::new(0);

fn placement(window: &Window) -> RefMut<'_, Placement> {
    window.user_data().insert_if_missing(RefCell::<Placement>::default);
    window.user_data().get::<RefCell<Placement>>().unwrap().borrow_mut()
}

/// The window has just been given the keyboard: it is the most recent one in use.
pub(crate) fn mark_used(window: &Window) {
    let stamp = USED.fetch_add(1, Ordering::Relaxed) + 1;
    placement(window).used = stamp;
}

/// The positions of `stamps` from the largest (most recent) to the smallest; equal stamps keep their order.
pub fn most_recent_first(stamps: &[u64]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..stamps.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(stamps[i]));
    order
}

/// Changes where a window that is maximised, snapped or full screen goes back to.
pub fn move_restore(window: &Window, change: impl FnOnce(Rectangle<i32, Logical>) -> Rectangle<i32, Logical>) {
    let mut p = placement(window);
    p.restore = p.restore.map(change);
}

pub fn desktop_of(window: &Window) -> usize {
    placement(window).desktop
}

pub fn set_desktop(window: &Window, desktop: usize) {
    placement(window).desktop = desktop;
}

pub fn is_above(window: &Window) -> bool {
    placement(window).above
}

pub fn is_below(window: &Window) -> bool {
    placement(window).below
}

/// Where a window is among the layers of windows: the higher, the further in front. One kept below is no longer below
/// while it is full screen, or it could never cover its screen.
fn layer_of(above: bool, below: bool, mode: Mode) -> u8 {
    let shell = RenderZindex::Shell as u8;
    match (above, below) {
        (true, _) => shell + 5,
        (false, true) if mode != Mode::Fullscreen => shell - 5,
        _ => shell,
    }
}

/// Which window "next window" goes to: the backmost of the usual ones (`plain`, by when it was last in use), or the
/// longest unused of those kept below (`kept`, from the back) when that has been left alone for longer still. Those
/// are always at the back, so the backmost alone would be one of them for ever.
fn next_of(plain: Option<u64>, kept: &[u64]) -> Option<Next> {
    let oldest = (0..kept.len()).min_by_key(|&i| kept[i]);
    match (plain, oldest) {
        (Some(plain), Some(i)) if kept[i] < plain => Some(Next::Kept(i)),
        (Some(_), _) => Some(Next::Plain),
        (None, i) => i.map(Next::Kept),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    Plain,
    Kept(usize),
}

pub fn is_sticky(window: &Window) -> bool {
    placement(window).sticky
}

pub fn set_sticky(window: &Window, sticky: bool) {
    placement(window).sticky = sticky;
}

/// Where a maximised, snapped or full-screen window goes back to.
pub fn restore_of(window: &Window) -> Option<Rectangle<i32, Logical>> {
    placement(window).restore
}

/// The program accepted a size that is not the maximised one.
pub fn accepted_smaller(window: &Window) {
    let mut p = placement(window);
    p.pulled_accepted = p.pulled_from.is_some();
}

/// Where the window is to come back to after it is taken off the screen.
pub fn remember_place(window: &Window, at: Point<i32, Logical>) {
    placement(window).hidden_at = at;
}

pub fn mode(window: &Window) -> Mode {
    placement(window).mode
}

/// Asks the program of a window to answer. One ping waits at a time for a program: a second one is the same wait.
pub fn ping(window: &Window) {
    let Some(t) = window.toplevel() else { return };
    if placement(window).pinged.is_some() {
        return;
    }
    let _ = t.client().send_ping(SERIAL_COUNTER.next_serial());
    if t.client().alive() {
        placement(window).pinged.get_or_insert(Instant::now());
    }
}

/// The program answered: the window is responding again.
pub fn pong(window: &Window) {
    let mut p = placement(window);
    p.pinged = None;
    p.not_responding = false;
}

/// Marks a window not responding when its ping has waited too long at `now`; true when that changed.
pub fn check_ping(window: &Window, now: Instant) -> bool {
    let mut p = placement(window);
    match p.pinged {
        Some(sent) if !p.not_responding && crate::unresponsive::overdue(sent, now) => {
            p.not_responding = true;
            true
        }
        _ => false,
    }
}

pub fn is_not_responding(window: &Window) -> bool {
    placement(window).not_responding
}

/// Where a window of `size` goes to sit in the middle of `area`.
pub fn centred_in(area: Rectangle<i32, Logical>, size: Size<i32, Logical>) -> Point<i32, Logical> {
    (area.loc.x + (area.size.w - size.w) / 2, area.loc.y + (area.size.h - size.h) / 2).into()
}

/// What names a window's program: a non-empty `app_id`, else its client.
pub fn program_key(app_id: Option<String>, client: Option<String>) -> Option<String> {
    app_id.filter(|id| !id.is_empty()).or(client)
}

/// Asks the program of a window to close it, and pings it to see whether it still answers.
pub fn close(window: &Window) {
    if let Some(t) = window.toplevel() {
        ping(window);
        t.send_close();
    }
}

/// What is under a point.
pub enum Target {
    /// A bar, menu or wallpaper of the shell.
    Layer(LayerSurface),
    Window(Window),
    /// The title bar, a button or an edge of the frame drawn around a window.
    Frame(Window, Part),
}

pub struct Hit {
    pub target: Target,
    /// The exact surface under the point, and where it starts.
    pub surface: WlSurface,
    pub origin: Point<f64, Logical>,
}

/// `value` kept between `low` and `high`; `low` wins when there is no room for both.
fn keep_between(value: i32, low: i32, high: i32) -> i32 {
    value.min(high).max(low)
}

/// The part of `area` a zone takes: a half or a quarter, or columns of thirds. `gap` is the room around each part and
/// between neighbours. Any other mode takes all of `area`.
pub fn zone_rect(area: Rectangle<i32, Logical>, zone: Mode, gap: i32) -> Rectangle<i32, Logical> {
    match zone {
        Mode::Snapped(side) => part_of(area, side, gap),
        Mode::Columns(c) => columns_part(area, c, gap),
        _ => area,
    }
}

/// Columns of a screen cut in three: each has a third of the width less the gaps, with a gap round the outside too.
/// The rounding goes to the last column.
pub fn columns_part(area: Rectangle<i32, Logical>, c: Columns, gap: i32) -> Rectangle<i32, Logical> {
    const COLUMNS: i32 = 3;
    let inner = (area.size.w - (COLUMNS + 1) * gap).max(COLUMNS);
    let column = inner / COLUMNS;
    let rest = inner - column * COLUMNS;
    let spanned = i32::from(c.last.saturating_sub(c.first)) + 1;
    let mut w = spanned * column + (spanned - 1) * gap;
    if i32::from(c.last) == COLUMNS - 1 {
        w += rest;
    }
    let x = area.loc.x + gap + i32::from(c.first) * (column + gap);
    Rectangle::new((x, area.loc.y + gap).into(), (w.max(1), (area.size.h - 2 * gap).max(1)).into())
}

/// Whether a zone of `area` is free, given the modes of the other windows on that screen: no window maximised or full
/// screen over it, and none in a part of it. A normal window leaves it free.
pub fn zone_free(area: Rectangle<i32, Logical>, gap: i32, zone: Mode, others: impl Iterator<Item = Mode>) -> bool {
    let mine = zone_rect(area, zone, gap);
    others.into_iter().all(|m| match m {
        Mode::Normal => true,
        Mode::Maximized | Mode::Fullscreen => false,
        part => !zone_rect(area, part, gap).overlaps(mine),
    })
}

/// The half or quarter of `area` a snapped window takes, with `gap` around it and between neighbours.
pub fn part_of(area: Rectangle<i32, Logical>, side: Side, gap: i32) -> Rectangle<i32, Logical> {
    let width = (area.size.w - 3 * gap).max(2);
    let left = width / 2;
    let (x, w) = if side.on_the_left() { (area.loc.x + gap, left) } else { (area.loc.x + 2 * gap + left, width - left) };
    let (y, h) = match side.upper() {
        None => (area.loc.y + gap, (area.size.h - 2 * gap).max(1)),
        Some(upper) => {
            let height = (area.size.h - 3 * gap).max(2);
            let top = height / 2;
            if upper { (area.loc.y + gap, top) } else { (area.loc.y + 2 * gap + top, height - top) }
        }
    };
    Rectangle::new((x, y).into(), (w, h).into())
}

/// Tells the program the size and state its window now has.
fn configure(window: &Window, mode: Mode, size: Option<Size<i32, Logical>>) {
    let Some(toplevel) = window.toplevel() else { return };
    toplevel.with_pending_state(|s| {
        s.size = size;
        let mut set = |flag, on: bool| {
            if on {
                s.states.set(flag);
            } else {
                s.states.unset(flag);
            }
        };
        set(xdg_toplevel::State::Maximized, mode == Mode::Maximized);
        set(xdg_toplevel::State::Fullscreen, mode == Mode::Fullscreen);
        // told that its edges touch something, a program draws square corners and no shadow there
        let snapped = is_zone(mode);
        set(xdg_toplevel::State::TiledLeft, snapped);
        set(xdg_toplevel::State::TiledRight, snapped);
        set(xdg_toplevel::State::TiledTop, snapped);
        set(xdg_toplevel::State::TiledBottom, snapped);
    });
    // before the first configure, the state goes out with that one
    if toplevel.is_initial_configure_sent() {
        toplevel.send_configure();
    }
}

/// The way a normal window is stretched, if it is.
pub fn stretch_of(window: &Window) -> Option<Stretch> {
    placement(window).stretched
}

/// The window's screen moved by `by`: the place it goes back to (and the side a stretch keeps) moves with it.
#[cfg_attr(not(feature = "drm"), allow(dead_code))]
pub fn carry_restore(window: &Window, by: Point<i32, Logical>) {
    if let Some(restore) = placement(window).restore.as_mut() {
        restore.loc += by;
    }
}

/// A stretch ends when the person moves or resizes the window by hand: it keeps the size it has.
pub fn forget_stretch(window: &Window) {
    placement(window).stretched = None;
}

/// A stretched window's place and size inside `inner` (the part of its screen its content may use): it keeps its width
/// (or height), no bigger than the screen, kept on the screen across, and takes the whole length of `inner`.
pub fn stretch_area(inner: Rectangle<i32, Logical>, now: Rectangle<i32, Logical>, axis: Stretch) -> Rectangle<i32, Logical> {
    match axis {
        Stretch::Vertical => {
            let w = now.size.w.min(inner.size.w).max(1);
            let x = keep_between(now.loc.x, inner.loc.x, inner.loc.x + inner.size.w - w);
            Rectangle::new((x, inner.loc.y).into(), (w, inner.size.h).into())
        }
        Stretch::Horizontal => {
            let h = now.size.h.min(inner.size.h).max(1);
            let y = keep_between(now.loc.y, inner.loc.y, inner.loc.y + inner.size.h - h);
            Rectangle::new((inner.loc.x, y).into(), (inner.size.w, h).into())
        }
    }
}

/// The program's app id, as its toplevel gave it (not checked).
pub(crate) fn app_id_of(surface: &WlSurface) -> Option<String> {
    smithay::wayland::compositor::with_states(surface, |s| {
        s.data_map.get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>().and_then(|d| d.lock().ok()?.app_id.clone())
    })
}

/// The window's title, as its toplevel gave it (not checked); empty when it has none.
fn title_of(surface: &WlSurface) -> String {
    smithay::wayland::compositor::with_states(surface, |s| {
        s.data_map.get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>().and_then(|d| d.lock().ok()?.title.clone()).unwrap_or_default()
    })
}

/// Notes the app id a window's size is kept under: none for a dialog, or one the file may not hold.
pub fn note_program(window: &Window) {
    let id = remembered_id(window);
    placement(window).program = id;
}

/// A window's app id when it is one the file may remember.
fn remembered_id(window: &Window) -> Option<String> {
    let toplevel = window.toplevel()?;
    if toplevel.parent().is_some() {
        return None;
    }
    app_id_of(toplevel.wl_surface()).filter(|id| window_memory::id_ok(id))
}

pub fn has_picture(surface: &WlSurface) -> bool {
    with_renderer_surface_state(surface, |s| s.buffer().is_some()).unwrap_or(false)
}

impl State {
    pub fn window_of(&self, surface: &WlSurface) -> Option<Window> {
        self.space.elements().chain(self.minimized.iter()).chain(self.parked.iter()).find(|w| w.toplevel().is_some_and(|t| t.wl_surface() == surface)).cloned()
    }

    fn shown(&self, window: &Window) -> bool {
        self.space.element_location(window).is_some()
    }

    /// The window that has the keyboard, itself or through one of its menus.
    pub fn focused_window(&self) -> Option<Window> {
        let focus = match &self.popup_grab {
            Some((root, _)) => root.clone(),
            None => self.seat.get_keyboard()?.current_focus()?,
        };
        self.space.elements().find(|w| w.toplevel().is_some_and(|t| t.wl_surface() == &focus)).cloned()
    }

    /// Every window: on the screens, minimised, and on other desktops.
    pub fn all_windows(&self) -> impl Iterator<Item = &Window> {
        self.space.elements().chain(self.minimized.iter()).chain(self.parked.iter())
    }

    /// Where a window is, or, minimised or on another desktop, where it will come back to.
    pub fn place_of(&self, window: &Window) -> Point<i32, Logical> {
        self.space.element_location(window).unwrap_or_else(|| placement(window).hidden_at)
    }

    /// Moves a window, or the place it will come back to.
    pub fn set_place(&mut self, window: &Window, at: Point<i32, Logical>) {
        if self.shown(window) {
            self.space.relocate_element(window, at);
        } else {
            placement(window).hidden_at = at;
        }
    }

    /// A screen went: a minimised window, or one on another desktop, whose place is on no screen any more is given one
    /// on the first, so that it stays on that screen when the other comes back.
    pub fn gather_hidden(&mut self) {
        let screens: Vec<_> = self.space.outputs().filter_map(|o| self.space.output_geometry(o)).collect();
        let hidden: Vec<Window> = self.minimized.iter().chain(self.parked.iter()).cloned().collect();
        let Some(first) = self.space.outputs().next().cloned() else { return };
        for window in hidden {
            let at = self.place_of(&window);
            let size = window.geometry().size;
            if screens.iter().any(|g| g.overlaps(Rectangle::new(at, size))) {
                continue;
            }
            let area = self.insets(&window, Mode::Normal).inside(self.usable(&first));
            let x = keep_between(at.x, area.loc.x, area.loc.x + area.size.w - size.w);
            let y = keep_between(at.y, area.loc.y, area.loc.y + area.size.h - size.h);
            self.set_place(&window, (x, y).into());
        }
    }

    /// The screen a window is mostly on (for a minimised one, or one on another desktop, the one it will come back to).
    /// A window with no size yet counts where it stands; one on no screen belongs to the first.
    pub fn output_for(&self, window: &Window) -> Option<Output> {
        let at = self.place_of(window);
        let area = Some(Rectangle::new(at, window.geometry().size));
        let most = area.and_then(|area| {
            self.space
                .outputs()
                .filter_map(|o| {
                    let part = self.space.output_geometry(o)?.intersection(area)?;
                    Some((i64::from(part.size.w) * i64::from(part.size.h), o))
                })
                .filter(|(size, _)| *size > 0)
                .max_by_key(|(size, _)| *size)
                .map(|(_, o)| o.clone())
        });
        most.or_else(|| self.output_at(at.to_f64()))
            .or_else(|| self.space.outputs().next().cloned())
    }

    /// The screen of the window in use, else the one under the pointer.
    pub fn screen_in_use(&self) -> Option<Output> {
        let window = self.focused_window();
        window.and_then(|w| self.output_for(&w)).or_else(|| self.output_at(self.pointer_location))
    }

    pub(crate) fn output_at(&self, pos: Point<f64, Logical>) -> Option<Output> {
        self.space.outputs().find(|o| self.space.output_geometry(o).is_some_and(|g| g.to_f64().contains(pos))).cloned()
    }

    /// The part of a screen that bars leave free, in desktop coordinates.
    pub fn usable(&self, output: &Output) -> Rectangle<i32, Logical> {
        let Some(geo) = self.space.output_geometry(output) else { return Rectangle::default() };
        let mut zone = layer_map_for_output(output).non_exclusive_zone();
        if zone.size.w <= 0 || zone.size.h <= 0 {
            return geo;
        }
        zone.loc += geo.loc;
        zone
    }

    /// The full-screen window that covers a screen: it is the topmost window there.
    pub fn fullscreen_on(&self, output: &Output) -> Option<Window> {
        let geo = self.space.output_geometry(output)?;
        // a window kept above others gives way to a full-screen one until it is the one in use
        let focused = self.focused_window();
        let top = self.space.elements().rev().find(|w| {
            // a small window over a full-screen one leaves it full screen, also while it is used
            !is_pip(w) && self.space.element_geometry(w).is_some_and(|g| g.overlaps(geo)) && (!is_above(w) || mode(w) == Mode::Fullscreen || focused.as_ref() == Some(*w))
        })?;
        (mode(top) == Mode::Fullscreen && self.output_for(top).as_ref() == Some(output)).then(|| top.clone())
    }

    /// What is under a point: bars and menus, then windows, then the wallpaper. A full-screen window covers all but the
    /// overlay layer.
    pub fn hit(&self, pos: Point<f64, Logical>) -> Option<Hit> {
        let output = self.output_at(pos);
        let full = output.as_ref().and_then(|o| self.fullscreen_on(o));
        // before the map of layers is taken below: it is locked, and taking it twice would freeze the session
        let dialog = self.guarded_dialog();
        let layer_hit = |layers: &[Layer]| -> Option<Hit> {
            let output = output.as_ref()?;
            let geo = self.space.output_geometry(output)?;
            let map = layer_map_for_output(output);
            let rel = pos - geo.loc.to_f64();
            for &layer in layers {
                // topmost first; a surface whose input region does not take the point lets it through to the next one
                for l in self.front_to_back(&map, layer).iter().filter(|l| !self.barred_by_dialog(dialog.as_ref(), l)) {
                    let lgeo = map.layer_geometry(l).unwrap_or_default();
                    if let Some((surface, p)) = l.surface_under(rel - lgeo.loc.to_f64(), WindowSurfaceType::ALL) {
                        let origin = (p + lgeo.loc + geo.loc).to_f64();
                        return Some(Hit { target: Target::Layer(l.clone()), surface, origin });
                    }
                }
            }
            None
        };
        let above: &[Layer] = if full.is_some() { &[Layer::Overlay] } else { &[Layer::Overlay, Layer::Top] };
        if let Some(hit) = layer_hit(above) {
            return Some(hit);
        }
        // from the front: a window's own surfaces (its menus reach over its frame), then its frame
        let candidates: Vec<&Window> = match &full {
            // the small windows stay over a full-screen one
            Some(w) => self.space.elements().rev().filter(|p| is_pip(p)).chain([w]).collect(),
            None => self.space.elements().rev().collect(),
        };
        for window in candidates {
            let Some(location) = self.space.element_location(window).map(|loc| loc - window.geometry().loc) else { continue };
            if let Some((surface, p)) = window.surface_under(pos - location.to_f64(), WindowSurfaceType::ALL) {
                return Some(Hit { target: Target::Window(window.clone()), surface, origin: (p + location).to_f64() });
            }
            if let Some(part) = self.frame_of(window).and_then(|f| f.part_at(pos)) {
                let surface = window.toplevel()?.wl_surface().clone();
                return Some(Hit { target: Target::Frame(window.clone(), part), surface, origin: location.to_f64() });
            }
        }
        if full.is_some() {
            return None;
        }
        layer_hit(&[Layer::Bottom, Layer::Background])
    }

    /// An open menu holds the keyboard and ignores every other change, so it is closed before focus goes elsewhere.
    fn close_menu_unless(&mut self, target: Option<&WlSurface>) {
        let Some((root, _)) = &self.popup_grab else { return };
        // the password dialog's own list of users is not closed by a window that comes forward behind it
        if Some(root) != target && self.admin_dialog().as_ref() != Some(root) {
            self.dismiss_popups();
        }
    }

    /// Puts a window that was taken off the screen back where it was.
    pub fn map_back(&mut self, window: &Window) {
        self.leaving.retain(|l| l.window != *window);
        // a picture still shrinking to the taskbar would show beside the window that comes back
        self.closed.retain(|c| c.to.as_ref().is_none_or(|s| &s.window != window));
        self.arrive_now(window);
        let at = placement(window).hidden_at;
        self.space.map_element(window.clone(), at, false);
        // a window stretched while it was away takes its stretch now
        if mode(window) == Mode::Normal && stretch_of(window).is_none() {
            self.keep_reachable(window);
        } else {
            self.fit_to_screen(window);
        }
    }

    /// Gives the keyboard to this window and raises it. A minimised window comes back, and the desktop changes to the
    /// window's own. A modal dialog of the window takes the keyboard for it instead: it comes forward and its title bar
    /// flashes.
    pub fn focus_window(&mut self, window: &Window) {
        if desktop_of(window) != self.desktop {
            self.switch_desktop(desktop_of(window));
            if desktop_of(window) != self.desktop {
                return;
            }
        }
        // a minimised window comes back: from the highest minimised one of its line, with all the dialogs under that
        let mut line = self.line_above(window);
        line.insert(0, window.clone());
        if let Some(top) = line.iter().rev().find(|w| self.minimized.contains(w)).cloned() {
            self.restore_family(&top);
        }
        // only now is a modal dialog that was down with its parent there to be found
        let front = self.modal_front_of(window);
        if &front != window {
            self.flash_title(&front);
            // a dialog with its own title bar cannot show the flash: it gets a ring round it
            if !crate::frame::framed(&front) {
                self.pulse_dialog(&front);
            }
        }
        let window = &front;
        self.close_menu_unless(window.toplevel().map(|t| t.wl_surface()));
        // the window has the person's attention now
        self.protocols.attention.retain(|w| w != window && w.alive());
        mark_used(window);
        ping(window);
        // what a dialog belongs to comes forward under it
        for above in self.line_above(window).iter().rev() {
            self.space.raise_element(above, false);
            self.raise_dialogs_of(above);
        }
        self.space.raise_element(window, true);
        self.raise_dialogs_of(window);
        // while locked a window may come forward behind the lock, but the keyboard stays where it is
        if let Some(t) = window.toplevel().filter(|_| !self.lock.locked) {
            self.give_keyboard(Some(t.wl_surface().clone()));
        }
        self.send_window_states();
    }

    /// The program a window belongs to: its `app_id`, or, without one, the client that made it. (Every X11 program
    /// comes through one client, and two processes of a terminal are one program.)
    pub fn program_of(&self, window: &Window) -> Option<String> {
        let surface = window.toplevel()?.wl_surface();
        let id = smithay::wayland::compositor::with_states(surface, |s| s.data_map.get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>().and_then(|d| d.lock().ok()?.app_id.clone()));
        let client = self.display_handle.get_client(surface.id()).ok().map(|c| format!("client {:?}", c.id()));
        program_key(id, client)
    }

    /// A dragged title bar was shaken: the other windows of the desktop go down. Shaken again, they come back.
    pub fn shake_window(&mut self, window: &Window) {
        if !self.config.windows.shake() {
            return;
        }
        self.shaken.retain(|w| w.alive() && self.minimized.contains(w));
        let back = of_program(&self.shaken.iter().map(|w| (w.clone(), desktop_of(w))).collect::<Vec<_>>(), &self.desktop);
        if back.is_empty() {
            // the dialogs of the window in hand, and what it is a dialog of, stay with it
            let root = |w: &Window| self.line_above(w).pop().unwrap_or_else(|| w.clone());
            let own = root(window);
            let others: Vec<Window> = self
                .windows_of_desktop()
                .into_iter()
                .filter(|w| w != window && self.space.element_location(w).is_some())
                .filter(|w| root(w) != own)
                .collect();
            for other in &others {
                self.minimize(other);
            }
            eprintln!("shake: {} windows down", others.len());
            self.shaken.extend(others);
        } else {
            // the longest unused first, so that they stack as they were
            for w in back.iter().rev() {
                self.minimized.retain(|m| m != w);
                self.map_back(w);
                self.fly_from_button(w);
            }
            self.shaken.retain(|w| !back.contains(w));
            // the window in hand stays on top
            self.space.raise_element(window, true);
            eprintln!("shake: {} windows back", back.len());
            self.send_window_states();
        }
    }

    /// The modal dialog that a window's keyboard goes to, followed down a chain of them. The chain is cut after a few
    /// steps, so that two dialogs that name each other cannot loop.
    pub fn modal_front_of(&self, window: &Window) -> Window {
        follow(window.clone(), MOST_CHAIN, |w| self.modal_child_of(w))
    }

    /// A modal dialog open over this window, if there is one.
    pub fn modal_child_of(&self, window: &Window) -> Option<Window> {
        self.space.elements().find(|w| is_modal(w) && self.parent_window(w).as_ref() == Some(window)).cloned()
    }

    /// Whether a window is dimmed, its body, title bar and border: behind a modal dialog open over it (`dim_parent`), or
    /// as one not in use (`dim_inactive`). A small window in a corner is not dimmed for being unused.
    pub fn dims(&self, window: &Window) -> bool {
        let look = &self.config.appearance;
        look.dim_parent && self.modal_child_of(window).is_some()
            || look.dim_inactive && !is_pip(window) && self.window_in_use().is_some_and(|used| used != *window)
    }

    /// The window in use: the one with the keyboard, or, while a panel has it, the one that had it last.
    fn window_in_use(&self) -> Option<Window> {
        self.focused_window().or_else(|| self.space.elements().max_by_key(|w| placement(w).used).cloned())
    }

    /// Whether a window is down with a minimised window it is a dialog of (however deep): it comes back with that one,
    /// so it is no card of its own in the taskbar, the overview or the switcher.
    pub fn under_minimised(&self, window: &Window) -> bool {
        comes_back_with(window, &self.line_above(window), &self.minimized, desktop_of)
    }

    /// The windows a dialog belongs to, its parent first.
    pub fn line_above(&self, window: &Window) -> Vec<Window> {
        above_in_line(window, MOST_CHAIN, |w| self.parent_window(w))
    }

    /// Brings a minimised window back, and the minimised dialogs under it.
    fn restore_family(&mut self, top: &Window) {
        let down: Vec<Window> = self.minimized.iter().filter(|w| desktop_of(w) == desktop_of(top)).cloned().collect();
        let mut family = below(top, &down, |w| self.parent_window(w));
        family.insert(0, top.clone());
        for window in family {
            self.minimized.retain(|m| *m != window);
            self.map_back(&window);
            self.fly_from_button(&window);
        }
    }

    /// The dialogs of a window stay above it when it is raised, and theirs above them.
    pub fn raise_dialogs_of(&mut self, window: &Window) {
        let shown: Vec<Window> = self.space.elements().cloned().collect();
        let dialogs = below(window, &shown, |w| self.parent_window(w));
        for dialog in dialogs {
            self.space.raise_element(&dialog, false);
        }
    }

    /// The window a dialog is a child of, if that window is ours.
    pub fn parent_window(&self, window: &Window) -> Option<Window> {
        window.toplevel()?.parent().and_then(|s| self.window_of(&s))
    }

    /// Whether an overlay surface (start menu, launcher, quick settings) or one that wants the keyboard alone has it.
    pub fn shell_menu_has_keyboard(&self) -> bool {
        let Some(focus) = self.seat.get_keyboard().and_then(|k| k.current_focus()) else { return false };
        self.space.outputs().any(|o| {
            layer_map_for_output(o)
                .layer_for_surface(&focus, WindowSurfaceType::TOPLEVEL)
                .is_some_and(|l| l.layer() == Layer::Overlay || l.cached_state().keyboard_interactivity == KeyboardInteractivity::Exclusive)
        })
    }

    /// The windows of this desktop, shown or minimised, the most recently used first.
    pub fn windows_of_desktop(&self) -> Vec<Window> {
        let mut list: Vec<Window> = self.space.elements().filter(|w| w.alive()).cloned().collect();
        list.extend(self.minimized.iter().filter(|w| w.alive() && desktop_of(w) == self.desktop && !self.under_minimised(w)).cloned());
        let stamps: Vec<u64> = list.iter().map(|w| placement(w).used).collect();
        most_recent_first(&stamps).into_iter().map(|i| list[i].clone()).collect()
    }

    pub fn send_window_states(&self) {
        self.space.elements().chain(self.minimized.iter()).chain(self.parked.iter()).for_each(|w| {
            if let Some(t) = w.toplevel() {
                if t.is_initial_configure_sent() {
                    t.send_pending_configure();
                }
            }
        });
    }

    /// Gives the keyboard to the topmost window, or to nobody.
    pub fn focus_top(&mut self) {
        let top = self.space.elements().rev().find(|w| w.alive()).cloned();
        match top {
            Some(top) => self.focus_window(&top),
            None => {
                if self.lock.locked {
                    return;
                }
                self.close_menu_unless(None);
                self.give_keyboard(None);
            }
        }
    }

    /// Gives the keyboard to a surface or to nobody. While the password dialog is up only the dialog gets it: a window
    /// that had it for a moment would be told which keys are held, and so read parts of the password.
    pub(crate) fn give_keyboard(&mut self, to: Option<WlSurface>) {
        if !focus_allowed(self.admin_dialog().as_ref(), to.as_ref()) {
            return;
        }
        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard.set_focus(self, to, SERIAL_COUNTER.next_serial());
    }

    /// A click or a touch on empty ground: no window is active. When every window is minimised, the last one comes
    /// back, so none can be lost while there is no list of windows on a bar.
    pub fn focus_ground(&mut self) {
        self.close_menu_unless(None);
        if self.space.elements().next().is_none() {
            if let Some(last) = self.minimized.iter().rev().find(|w| desktop_of(w) == self.desktop).cloned() {
                self.focus_window(&last);
                return;
            }
        }
        self.space.elements().for_each(|w| {
            w.set_activated(false);
        });
        self.send_window_states();
        self.give_keyboard(None);
    }

    /// Shows the next window: minimised ones first, then the one longest left alone.
    pub fn next_window(&mut self) {
        let minimised = self.minimized.iter().find(|w| desktop_of(w) == self.desktop).cloned();
        let next = minimised.or_else(|| {
            let (kept, plain): (Vec<&Window>, Vec<&Window>) = self.space.elements().partition(|w| is_below(w));
            let used = |w: &Window| placement(w).used;
            let stamps: Vec<u64> = kept.iter().map(|w| used(w)).collect();
            match next_of(plain.first().map(|w| used(w)), &stamps)? {
                Next::Plain => plain.first().map(|w| (*w).clone()),
                Next::Kept(i) => kept.get(i).map(|w| (*w).clone()),
            }
        });
        if let Some(next) = next {
            self.focus_window(&next);
        }
    }

    /// Keeps a window before the others, or stops doing so.
    pub fn set_above(&mut self, window: &Window, above: bool) {
        {
            let mut p = placement(window);
            p.above = above;
            p.below &= !above;
        }
        self.restack(window);
    }

    /// Keeps a window behind the others, or stops doing so. Its dialogs stay before it, where they can be answered.
    pub fn set_below(&mut self, window: &Window, below: bool) {
        {
            let mut p = placement(window);
            p.below = below;
            p.above &= !below;
        }
        self.restack(window);
    }

    /// Puts a window in front in the layer it belongs to now.
    fn restack(&mut self, window: &Window) {
        let layer = {
            let p = placement(window);
            layer_of(p.above, p.below, p.mode)
        };
        window.override_z_index(layer);
        if self.space.element_location(window).is_some() {
            self.space.raise_element(window, false);
        }
    }

    /// Minimises a window and the dialogs under it. A modal dialog goes down with its parent, or the parent would take
    /// the keyboard with the dialog out of sight.
    pub fn minimize(&mut self, window: &Window) {
        let window = follow(window.clone(), MOST_CHAIN, |w| {
            self.parent_window(w).filter(|p| is_modal(w) && self.shown(p))
        });
        if !self.shown(&window) {
            return;
        }
        self.dismiss_popups();
        let shown: Vec<Window> = self.space.elements().cloned().collect();
        let mut family = below(&window, &shown, |w| self.parent_window(w));
        family.insert(0, window);
        // all are taken off before the keyboard looks for a window, so that none of them is picked and brings the rest back
        for window in &family {
            self.take_down(window);
        }
        self.focus_top();
        self.send_window_states();
    }

    fn take_down(&mut self, window: &Window) {
        let Some(at) = self.space.element_location(window) else { return };
        placement(window).hidden_at = at;
        window.set_activated(false);
        // towards its button on the taskbar, when the taskbar has said where that is; otherwise it fades where it is
        let to_button = self.flies_to_button() && self.button_of(window).is_some_and(|button| self.morph_away(window, Rectangle::new(at, window.geometry().size), button));
        self.flights.retain(|f| &f.window != window);
        self.space.unmap_elem(window);
        self.minimized.push(window.clone());
        if !to_button {
            self.leave(window, at);
        }
    }

    /// The window's place and size now, to come back to.
    fn current_rect(&self, window: &Window) -> Rectangle<i32, Logical> {
        // a minimised window's place is the one it will come back to
        let at = self.space.element_location(window).unwrap_or_else(|| placement(window).hidden_at);
        Rectangle::new(at, window.geometry().size)
    }

    /// Moves and sizes a maximised or full-screen window to fit its screen as it is now.
    /// Says where the window now is meant to be.
    pub fn fit_to_screen(&mut self, window: &Window) -> Option<Rectangle<i32, Logical>> {
        let output = self.output_for(window)?;
        let mode = mode(window);
        if mode == Mode::Normal {
            let axis = stretch_of(window)?;
            if !self.shown(window) {
                return None;
            }
            let inner = self.insets(window, mode).inside(self.usable(&output));
            // the side that is not stretched is the one from before, also when the other was stretched till now
            let old = restore_of(window).filter(|r| r.size.w > 0 && r.size.h > 0).unwrap_or_else(|| self.current_rect(window));
            let area = stretch_area(inner, old, axis);
            self.space.relocate_element(window, area.loc);
            configure(window, mode, Some(area.size));
            return Some(area);
        }
        let area = match mode {
            Mode::Normal => return None,
            Mode::Maximized => self.usable(&output),
            Mode::Snapped(_) | Mode::Columns(_) => zone_rect(self.usable(&output), mode, self.frames.metrics.gap),
            Mode::Fullscreen => self.space.output_geometry(&output).unwrap_or_default(),
        };
        if !self.shown(window) {
            return None;
        }
        let area = self.insets(window, mode).inside(area);
        self.space.relocate_element(window, area.loc);
        configure(window, mode, Some(area.size));
        Some(area)
    }

    pub fn maximize(&mut self, window: &Window) {
        let now = self.current_rect(window);
        // maximised again by the person or the program: tablet mode's end leaves it so
        placement(window).by_tablet = false;
        let changes = matches!(mode(window), Mode::Normal) || is_zone(mode(window));
        {
            let mut p = placement(window);
            match p.mode {
                // it will be maximised when it leaves full screen
                Mode::Fullscreen => p.before_fullscreen = Mode::Maximized,
                Mode::Normal => {
                    // a stretched window keeps the size it had before the stretch
                    if p.stretched.take().is_none() {
                        p.restore = Some(now);
                    }
                    p.mode = Mode::Maximized;
                }
                // the size from before it was snapped stays the one to go back to
                Mode::Snapped(_) | Mode::Columns(_) => p.mode = Mode::Maximized,
                Mode::Maximized => {}
            }
        }
        if !self.shown(window) {
            // a minimised window: remembered, and fitted when it comes back
            return;
        }
        let area = self.fit_to_screen(window);
        if let Some(area) = area.filter(|_| changes) {
            self.morph_away(window, now, area);
        }
    }

    /// Stretches a normal window to the height (or the width) of its screen, keeping its old size to go back to. Asked
    /// for the same stretch again, it goes back. A window that is maximised, snapped or full screen is left as it is.
    pub fn stretch_window(&mut self, window: &Window, axis: Stretch) {
        if mode(window) != Mode::Normal {
            return;
        }
        if stretch_of(window) == Some(axis) {
            self.unstretch(window);
            return;
        }
        let now = self.current_rect(window);
        {
            let mut p = placement(window);
            if p.stretched.is_none() {
                p.restore = Some(now);
            }
            p.stretched = Some(axis);
        }
        if !self.shown(window) {
            return;
        }
        if let Some(area) = self.fit_to_screen(window) {
            eprintln!("stretch: {axis:?} {}x{}", area.size.w, area.size.h);
            if area != now {
                self.morph_away(window, now, area);
            }
        }
    }

    /// A stretched window gets its old size and place again.
    fn unstretch(&mut self, window: &Window) {
        let now = self.current_rect(window);
        let restore = {
            let mut p = placement(window);
            p.stretched = None;
            p.restore.take()
        };
        self.go_back(window, restore);
        if let Some(to) = restore {
            eprintln!("stretch: back to {}x{}", to.size.w, to.size.h);
        }
        if let Some(to) = restore.filter(|r| r.size.w > 0 && r.size.h > 0 && self.shown(window)) {
            let at = self.space.element_location(window).unwrap_or(to.loc);
            self.morph_away(window, now, Rectangle::new(at, to.size));
        }
    }

    pub fn unmaximize(&mut self, window: &Window) {
        // the person's own choice from here on
        placement(window).by_tablet = false;
        let now = self.current_rect(window);
        let restore = {
            let mut p = placement(window);
            match p.mode {
                Mode::Fullscreen => {
                    p.before_fullscreen = Mode::Normal;
                    None
                }
                Mode::Maximized => {
                    p.mode = Mode::Normal;
                    Some(p.restore.take())
                }
                Mode::Normal | Mode::Snapped(_) | Mode::Columns(_) => None,
            }
        };
        match restore {
            Some(restore) => {
                self.go_back(window, restore);
                if let Some(to) = restore.filter(|r| r.size.w > 0 && r.size.h > 0 && self.shown(window)) {
                    // where it really went: it is kept within reach
                    let at = self.space.element_location(window).unwrap_or(to.loc);
                    self.morph_away(window, now, Rectangle::new(at, to.size));
                }
            }
            // the program asked, so it gets an answer even when nothing changes
            None => {
                self.answer_later(window);
            }
        }
    }

    /// Answers a request that changes nothing, after everything else the program sent with it has been handled.
    /// GTK asks to leave full screen before every drag: answered at once, it would hear "still maximised" and then,
    /// for the drag, "no longer maximised", and it sometimes keeps the first of the two sizes.
    fn answer_later(&self, window: &Window) {
        let Some(toplevel) = window.toplevel().cloned() else { return };
        if toplevel.is_initial_configure_sent() {
            self.handle.insert_idle(move |_| {
                toplevel.send_configure();
            });
        }
    }

    /// GTK can accept the size for a window dragged out of being maximised and then draw at the old one all the same,
    /// when the message lands while it is in the middle of a frame. Told once more, it takes it.
    pub fn repeat_ignored_size(&mut self, window: &Window) {
        let old = {
            let mut p = placement(window);
            if !std::mem::take(&mut p.pulled_accepted) {
                return;
            }
            p.pulled_from.take()
        };
        if old == Some(window.geometry().size) {
            if let Some(toplevel) = window.toplevel() {
                toplevel.send_configure();
            }
        }
    }

    /// Puts a window on one half or quarter of its screen, then offers the free parts to the other windows (snap assist).
    pub fn snap(&mut self, window: &Window, side: Side) {
        self.snap_zone(window, Mode::Snapped(side), layouts::side_layout(side));
    }

    /// Puts a window in a zone of a snap layout, then offers the free zones of that layout to the other windows.
    pub fn snap_zone(&mut self, window: &Window, zone: Mode, layout: &'static [Mode]) {
        self.place_zone(window, zone);
        // offered later: a window let go after a drag comes here from inside the pointer's own grab, where moving the
        // pointer (as the panel does when it opens) waits for itself for ever
        let window = window.clone();
        self.handle.insert_idle(move |state| state.offer_snap_assist(&window, zone, layout));
    }

    /// Puts a window on one half or quarter of its screen.
    pub fn place_snap(&mut self, window: &Window, side: Side) {
        self.place_zone(window, Mode::Snapped(side));
    }

    /// Puts a window in a zone: a half, a quarter or columns of thirds.
    pub fn place_zone(&mut self, window: &Window, zone: Mode) {
        let now = self.current_rect(window);
        let full_screen = mode(window) == Mode::Fullscreen;
        {
            let mut p = placement(window);
            match p.mode {
                Mode::Fullscreen => p.before_fullscreen = zone,
                Mode::Normal => {
                    if p.stretched.take().is_none() {
                        p.restore = Some(now);
                    }
                    p.mode = zone;
                }
                Mode::Maximized | Mode::Snapped(_) | Mode::Columns(_) => p.mode = zone,
            }
        }
        let area = self.fit_to_screen(window);
        if let Some((from, to)) = area.and_then(|area| stretch(now, area, full_screen)) {
            self.morph_away(window, from, to);
        }
    }

    /// A snapped window gets its old place and size again.
    pub fn unsnap(&mut self, window: &Window) {
        let now = self.current_rect(window);
        let restore = {
            let mut p = placement(window);
            if !is_zone(p.mode) {
                return;
            }
            p.mode = Mode::Normal;
            p.restore.take()
        };
        self.go_back(window, restore);
        if let Some(to) = restore.filter(|r| r.size.w > 0 && r.size.h > 0 && self.shown(window)) {
            let at = self.space.element_location(window).unwrap_or(to.loc);
            if let Some((from, to)) = stretch(now, Rectangle::new(at, to.size), false) {
                self.morph_away(window, from, to);
            }
        }
    }

    /// Whether a drag from `from` to `at` is one that may drop a window somewhere (see `drop_target`).
    pub fn drop_begins(&self, window: &Window, from: Point<f64, Logical>, at: Point<f64, Logical>) -> bool {
        let moved = (at.x - from.x).abs().max((at.y - from.y).abs());
        moved >= MEANT && self.shown(window) && mode(window) == Mode::Normal
    }

    /// Where a window being dragged `from` to `at` would go if let go now: at a side edge to that half of the screen,
    /// at the top to all of it, or on a zone of the layout bar at the top. `None`: it stays where it is.
    fn drop_target(&self, window: &Window, from: Point<f64, Logical>, at: Point<f64, Logical>, finger: bool) -> Option<(DropAt, Output)> {
        if !self.drop_begins(window, from, at) {
            return None;
        }
        let output = self.output_at(at)?;
        if let Some((zone, layout)) = self.bar_zone(window, &output, at) {
            return Some((DropAt::Zone(zone, layout), output));
        }
        let snaps = self.config.windows.drag_snap;
        if snaps == DragSnap::Off {
            return None;
        }
        let screen = self.space.output_geometry(&output)?.to_f64();
        let edge = if finger { EDGE_FINGER } else { EDGE_POINTER };
        // an edge shared with a neighbouring screen is a way through, not a place to snap to
        let open = |x: f64| self.output_at((x, at.y).into()).is_none();
        let corner = if finger { CORNER * 1.5 } else { CORNER };
        let upper = if at.y <= screen.loc.y + corner {
            Some(true)
        } else if at.y >= screen.loc.y + screen.size.h - 1.0 - corner {
            Some(false)
        } else {
            None
        };
        let target = if at.x <= screen.loc.x + edge && open(screen.loc.x - 1.0) {
            DropAt::Part(Side::of(true, upper))
        } else if at.x >= screen.loc.x + screen.size.w - 1.0 - edge && open(screen.loc.x + screen.size.w) {
            DropAt::Part(Side::of(false, upper))
        } else if at.y <= screen.loc.y + edge && snaps == DragSnap::All {
            DropAt::Whole
        } else {
            return None;
        };
        Some((target, output))
    }

    /// Shows, or takes away, the outline of where the dragged window would land.
    pub fn show_drop(&mut self, window: &Window, from: Point<f64, Logical>, at: Point<f64, Logical>, finger: bool) {
        // a small window snaps nowhere: it goes to a corner when let go
        if is_pip(window) {
            self.pip_dragged(at);
            return;
        }
        // the layouts bar at the top, while the window is dragged there
        self.layout_bar = match self.drop_begins(window, from, at) {
            true => self.output_at(at).and_then(|output| self.bar_strip(window, &output, at)),
            false => None,
        };
        let gap = self.frames.metrics.gap;
        let rect = self.drop_target(window, from, at, finger).map(|(target, output)| {
            let area = self.usable(&output);
            match target {
                DropAt::Part(side) => zone_rect(area, Mode::Snapped(side), gap),
                DropAt::Zone(zone, _) => zone_rect(area, zone, gap),
                DropAt::Whole => area,
            }
        });
        self.snap_hint.set(rect);
    }

    /// A window was let go after being dragged.
    pub fn dropped_window(&mut self, window: &Window, from: Point<f64, Logical>, at: Point<f64, Logical>, finger: bool) {
        self.snap_hint.set(None);
        self.layout_bar = None;
        if is_pip(window) {
            return self.pip_dropped(window, at);
        }
        match self.drop_target(window, from, at, finger) {
            Some((DropAt::Part(side), _)) => self.snap(window, side),
            Some((DropAt::Zone(zone, layout), _)) => {
                eprintln!("layouts: dropped on {zone:?}");
                self.snap_zone(window, zone, layout);
            }
            Some((DropAt::Whole, _)) => self.maximize(window),
            None => {}
        }
    }

    /// An ordinary window of this size, out of any maximised, snapped, stretched or full-screen state.
    pub(crate) fn put_normal(&mut self, window: &Window, size: Size<i32, Logical>) {
        {
            let mut p = placement(window);
            p.mode = Mode::Normal;
            p.restore = None;
            p.stretched = None;
            p.by_tablet = false;
        }
        configure(window, Mode::Normal, Some(size));
    }

    /// Puts a window back as it was before it was maximised or made full screen.
    fn go_back(&mut self, window: &Window, restore: Option<Rectangle<i32, Logical>>) {
        let size = restore.map(|r| r.size).filter(|s| s.w > 0 && s.h > 0);
        // a window that never had a size of its own picks one now, and is placed once it has
        placement(window).placed = size.is_some();
        configure(window, Mode::Normal, size);
        if let Some(restore) = restore {
            if self.shown(window) {
                self.space.relocate_element(window, restore.loc);
                self.keep_reachable(window);
            } else {
                placement(window).hidden_at = restore.loc;
            }
        }
    }

    pub fn fullscreen(&mut self, window: &Window, wanted: Option<Output>) {
        let now = self.current_rect(window);
        {
            let mut p = placement(window);
            if p.mode != Mode::Fullscreen {
                p.before_fullscreen = p.mode;
                if p.mode == Mode::Normal && p.stretched.take().is_none() {
                    p.restore = Some(now);
                }
                p.mode = Mode::Fullscreen;
            }
        }
        // one kept below comes before the others for as long as it is full screen
        if is_below(window) {
            self.restack(window);
        }
        if !self.shown(window) {
            return;
        }
        if let Some(geo) = wanted.and_then(|o| self.space.output_geometry(&o)) {
            self.space.relocate_element(window, geo.loc);
        }
        let area = self.fit_to_screen(window);
        if let Some(area) = area {
            self.morph_away(window, now, area);
        }
        self.focus_window(window);
    }

    pub fn unfullscreen(&mut self, window: &Window) {
        let now = self.current_rect(window);
        let (was, restore) = {
            let mut p = placement(window);
            if p.mode != Mode::Fullscreen {
                (None, None)
            } else {
                p.mode = p.before_fullscreen;
                let restore = if p.mode == Mode::Normal { p.restore.take() } else { p.restore };
                (Some(p.mode), restore)
            }
        };
        if was.is_some() && is_below(window) {
            self.restack(window);
        }
        match was {
            Some(Mode::Normal) => {
                self.go_back(window, restore);
                if let Some(to) = restore.filter(|r| r.size.w > 0 && r.size.h > 0 && self.shown(window)) {
                    let at = self.space.element_location(window).unwrap_or(to.loc);
                    self.morph_away(window, now, Rectangle::new(at, to.size));
                }
            }
            Some(_) => {
                if let Some(area) = self.fit_to_screen(window) {
                    self.morph_away(window, now, area);
                }
            }
            None => {
                self.answer_later(window);
            }
        }
    }

    /// A maximised window being dragged by its title bar becomes its old size again, still under the pointer or finger.
    /// Returns where it is now.
    pub fn pull_out_of_maximized(&mut self, window: &Window, at: Point<f64, Logical>) -> Option<Point<i32, Logical>> {
        let now = self.current_rect(window);
        match mode(window) {
            Mode::Fullscreen => return None,
            Mode::Normal if stretch_of(window).is_none() => return Some(now.loc),
            Mode::Normal | Mode::Maximized | Mode::Snapped(_) | Mode::Columns(_) => {}
        }
        // a picture still stretching from the old place would show beside the window that follows the pointer
        self.closed.retain(|c| c.to.is_none());
        let restore = {
            let mut p = placement(window);
            p.mode = Mode::Normal;
            p.stretched = None;
            p.restore.take()
        };
        let size = restore.map(|r| r.size).filter(|s| s.w > 0 && s.h > 0).unwrap_or_else(|| (now.size.w / 2, now.size.h / 2).into());
        let along = if now.size.w > 0 { ((at.x - f64::from(now.loc.x)) / f64::from(now.size.w)).clamp(0.0, 1.0) } else { 0.5 };
        let location: Point<i32, Logical> = ((at.x - along * f64::from(size.w)).round() as i32, now.loc.y).into();
        {
            let mut p = placement(window);
            p.pulled_from = Some(now.size);
            p.pulled_accepted = false;
        }
        configure(window, Mode::Normal, Some(size));
        self.space.relocate_element(window, location);
        Some(location)
    }

    /// Keeps enough of a window's top edge on the screen, and below the bars, to take hold of it again.
    pub fn keep_reachable(&mut self, window: &Window) {
        if mode(window) != Mode::Normal {
            return;
        }
        let Some(location) = self.space.element_location(window) else { return };
        let Some(output) = self.output_for(window) else { return };
        // the title bar above the window is what must stay reachable
        let area = self.insets(window, Mode::Normal).inside(self.usable(&output));
        let width = window.geometry().size.w.max(1);
        // of a frame of ours, part of the title bar that has no button must stay on the screen at whichever side the
        // window hangs out
        let (left, right) = self.frame_of(window).map_or((0, 0), |f| f.taken);
        let off_left = (80.max(right + 48)).min(width);
        let off_right = (80.max(left + 48)).min(width);
        let x = keep_between(location.x, area.loc.x - width + off_left, area.loc.x + area.size.w - off_right);
        let y = keep_between(location.y, area.loc.y, area.loc.y + area.size.h - 40);
        if (x, y) != (location.x, location.y) {
            self.space.relocate_element(window, (x, y));
        }
    }

    /// Where a new window goes: on the screen the pointer is on, each a little lower and further right than the last.
    pub fn place_new(&mut self, window: Window) {
        let output = self.output_at(self.pointer_location).or_else(|| self.space.outputs().next().cloned());
        let area = output.map(|o| self.usable(&o)).unwrap_or_default();
        let n = (self.space.elements().count() % 8) as i32;
        if let Some(t) = window.toplevel() {
            // a hint for how big the window may usefully be
            if area.size.w > 0 && area.size.h > 0 {
                t.with_pending_state(|s| s.bounds = Some(area.size));
            }
        }
        set_desktop(&window, self.desktop);
        self.await_arrival(&window);
        self.space.map_element(window.clone(), (area.loc.x + 80 + 32 * n, area.loc.y + 60 + 32 * n), true);
        self.focus_window(&window);
    }

    /// Marks the windows that a rule keeps out of captures, and their dialogs. Called when a window's title, app id or
    /// parent is set, and when the settings change. A window once marked stays marked: a later title does not show it.
    pub fn mark_hidden_from_capture(&mut self) {
        let windows: Vec<Window> = self.space.elements().chain(self.minimized.iter()).chain(self.parked.iter()).cloned().collect();
        for window in &windows {
            self.mark_if_hidden(window);
        }
        // a dialog goes with its parent, however deep
        for _ in 0..8 {
            for window in &windows {
                let parent = window.toplevel().and_then(|t| t.parent()).and_then(|s| self.window_of(&s));
                if parent.is_some_and(|p| hidden_from_capture(&p)) {
                    placement(window).hidden_from_capture = true;
                }
            }
        }
    }

    /// Any rule that matches and says so hides the window, not only the first: a mistake here must not show a secret.
    fn mark_if_hidden(&self, window: &Window) {
        let Some(toplevel) = window.toplevel() else { return };
        let id = app_id_of(toplevel.wl_surface()).unwrap_or_default();
        let title = title_of(toplevel.wl_surface());
        if self.config.window_rules.iter().any(|r| r.hide_from_capture && r.matches(&id, &title)) {
            placement(window).hidden_from_capture = true;
        }
    }

    /// Whether the program that made this surface has a window kept out of captures.
    pub fn of_hidden_program(&self, surface: &WlSurface) -> bool {
        self.space.elements().chain(self.minimized.iter()).chain(self.parked.iter()).filter(|w| hidden_from_capture(w)).any(|w| w.toplevel().is_some_and(|t| t.wl_surface().id().same_client_as(&surface.id())))
    }

    /// The settings' first rule for this program's new windows, by its `app_id` and title. Called before the first
    /// configure; a dialog is left alone. Returns whether the rule gave the window its size.
    pub fn apply_window_rule(&mut self, window: &Window) -> bool {
        let Some(toplevel) = window.toplevel() else { return false };
        if self.config.window_rules.is_empty() || toplevel.parent().is_some() || mode(window) != Mode::Normal {
            return false;
        }
        let id = app_id_of(toplevel.wl_surface()).unwrap_or_default();
        let title = title_of(toplevel.wl_surface());
        let Some(rule) = self.config.window_rules.iter().find(|r| r.matches(&id, &title)).cloned() else { return false };
        placement(window).look = RuleLook {
            opacity: rule.opacity,
            still: rule.animation == Some(false),
            corner_radius: rule.corner_radius,
            shadow: rule.shadow,
            awake_fullscreen: rule.awake_fullscreen,
            keep_aspect: rule.keep_aspect,
            no_border: rule.no_border,
        };
        placement(window).wants_pip = rule.pip;
        // no frame of ours: the program draws its own, from the first configure on
        if rule.no_border {
            self.let_program_frame(&toplevel);
        }
        if rule.animation == Some(false) {
            crate::animation::settle(window);
        }
        // its screen first, so that what follows is worked out there
        let screen = rule.screen.as_deref().and_then(|name| self.screen_named(name));
        let moved = screen.is_some();
        if let Some(screen) = screen {
            let area = self.usable(&screen);
            self.space.relocate_element(window, (area.loc.x + 80, area.loc.y + 60));
        }
        let mut sized = false;
        if let Some(start) = rule.start {
            match start {
                Start::Maximised => self.maximize(window),
                Start::Left => self.place_snap(window, Side::Left),
                Start::Right => self.place_snap(window, Side::Right),
            }
            sized = true;
        } else if let Some(output) = self.output_for(window) {
            let area = self.insets(window, Mode::Normal).inside(self.usable(&output));
            let area_size = (area.size.w, area.size.h);
            let size = rule.size.map(|want| window_rule::fit_size(want, area_size));
            if let Some(size) = size {
                if let Some(toplevel) = window.toplevel() {
                    toplevel.with_pending_state(|s| s.size = Some(size.into()));
                }
                sized = true;
            }
            // a place, or the middle of the screen (also when only a size is given)
            if size.is_some() || rule.position.is_some() || rule.center {
                let at = if rule.center { None } else { rule.position };
                let now = window_rule::place(at.unwrap_or((0, 0)), size.unwrap_or((0, 0)), area_size, at.is_none());
                self.space.relocate_element(window, (area.loc.x + now.0, area.loc.y + now.1));
                // and again once its real size is known (`settle`)
                let mut p = placement(window);
                p.rule_at = Some(at);
                p.remembered = true;
            }
        }
        // a screen wins over a remembered place, which may be on another one
        if moved && !sized {
            self.ask_new_size(window);
            placement(window).remembered = true;
            sized = true;
        }
        if rule.above {
            self.set_above(window, true);
        }
        if rule.below {
            self.set_below(window, true);
        }
        if rule.on_all_desktops {
            set_sticky(window, true);
        } else if let Some(desktop) = rule.desktop {
            self.park_new(window, desktop);
        }
        sized
    }

    /// The screen a rule names: by its connector, or by its make, model and serial.
    fn screen_named(&self, name: &str) -> Option<Output> {
        let found = self.space.outputs().find(|o| o.name() == name);
        // only a real screen has a make, model and serial
        #[cfg(feature = "drm")]
        let found = found.or_else(|| self.space.outputs().find(|o| self.screen_identity(o).as_deref() == Some(name)));
        found.cloned()
    }

    /// A new window that a rule sends to another desktop. Nothing of the desktop shown is disturbed.
    fn park_new(&mut self, window: &Window, to: usize) {
        // a desktop the rule names that is not there is the last one
        let to = to.min(self.layout.count().saturating_sub(1));
        if to == self.desktop {
            return;
        }
        let Some(at) = self.space.element_location(window) else { return };
        let had_keyboard = self.focused_window().as_ref() == Some(window);
        remember_place(window, at);
        set_desktop(window, to);
        window.set_activated(false);
        self.space.unmap_elem(window);
        self.parked.push(window.clone());
        if had_keyboard {
            self.focus_top();
        }
        self.send_window_states();
        // dynamic desktops: the one it went to may now be the last, and need an empty one after it
        self.settle_desktops();
    }

    /// `[windows] remember`: a new window of a program that was closed before opens at its last size and place, on the
    /// screen it is on now, and is not put exactly over another window of the same program. Called before the first
    /// configure, after the window rules; a dialog or a window of no app id is left alone. Returns whether it applied.
    pub fn apply_remembered(&mut self, window: &Window) -> bool {
        if !self.config.windows.remember || mode(window) != Mode::Normal {
            return false;
        }
        let (Some(id), Some(path)) = (remembered_id(window), window_memory::path()) else { return false };
        let Some(saved) = window_memory::remembered(&id, &path) else { return false };
        // the screen it closed on, when that one is here; else the one it is on now
        let r = saved.rect();
        let middle: Point<f64, Logical> = (f64::from(r.loc.x) + f64::from(r.size.w) / 2.0, f64::from(r.loc.y) + f64::from(r.size.h) / 2.0).into();
        let Some(output) = self.output_at(middle).or_else(|| self.output_for(window)) else { return false };
        let area = self.insets(window, Mode::Normal).inside(self.usable(&output));
        let size = window_memory::fit_size(area, saved.rect().size);
        // also the minimised ones and those of other desktops, which come back to their place
        let taken: Vec<Point<i32, Logical>> = self
            .all_windows()
            .filter(|w| *w != window && placement(w).program.as_deref() == Some(id.as_str()))
            .map(|w| self.place_of(w))
            .collect();
        let at = window_memory::spread(area, saved.rect().loc, size, &taken, 32);
        if let Some(toplevel) = window.toplevel() {
            toplevel.with_pending_state(|s| s.size = Some(size));
        }
        // a rule may have put it on another desktop, where it has a place but is not shown
        self.set_place(window, at);
        eprintln!("remembered: placed at {},{} {}x{}", at.x, at.y, size.w, size.h);
        // settle still keeps it on the screen by the size the program really takes, but does not centre it
        placement(window).remembered = true;
        true
    }

    /// Writes the place and size a program's window closes at, when `[windows] remember` is on. A window that is
    /// maximised, snapped or full screen is remembered at the size it had before. Dialogs and windows of no app id are not.
    pub fn remember_window(&self, window: &Window) {
        if !self.config.windows.remember {
            return;
        }
        let Some(id) = placement(window).program.clone() else { return };
        let now = self.current_rect(window);
        if now.size.w <= 0 || now.size.h <= 0 {
            // its picture was taken away before: it was remembered then
            return;
        }
        // one that only ever was maximised by tablet mode has no size of its own to keep
        if placement(window).by_tablet && restore_of(window).is_none_or(|r| r.size.w <= 0 || r.size.h <= 0) {
            return;
        }
        let rect = match mode(window) {
            // a small window's own size is the one it had before
            Mode::Normal if is_pip(window) => pip_of(window).map_or(now, |p| p.before),
            Mode::Normal => now,
            _ => restore_of(window).filter(|r| r.size.w > 0 && r.size.h > 0).unwrap_or(now),
        };
        let Some(path) = window_memory::path() else { return };
        if let Err(e) = window_memory::remember(&path, &id, rect, window_memory::now()) {
            eprintln!("zohara-session: the window's size is not remembered: {e}");
        }
    }

    /// Asks a new window to be the size the preset sets, within its screen. Called before its first configure; a dialog
    /// keeps its own size.
    pub fn ask_new_size(&mut self, window: &Window) {
        let (width, height) = self.frames.metrics.new_size;
        let Some(toplevel) = window.toplevel() else { return };
        if (width, height) == (0, 0) || mode(window) != Mode::Normal || toplevel.parent().is_some() {
            return;
        }
        let Some(output) = self.output_for(window) else { return };
        let area = self.insets(window, Mode::Normal).inside(self.usable(&output));
        toplevel.with_pending_state(|s| s.size = Some((width.min(area.size.w), height.min(area.size.h)).into()));
    }

    /// Once a new window has a size: a dialog is centred over its parent, and every window is moved onto the screen.
    pub fn settle(&mut self, window: &Window) {
        let size = window.geometry().size;
        if !self.shown(window) || size.w <= 0 || size.h <= 0 {
            return;
        }
        let rule_at = {
            let mut p = placement(window);
            if p.placed || p.mode != Mode::Normal {
                return;
            }
            p.placed = true;
            p.rule_at.take()
        };
        // once its size is known, a window that is to be small goes to its corner: a rule's, or a program's own
        // picture-in-picture by its title. Never a dialog: it is placed over its parent as ever
        let dialog = window.toplevel().is_some_and(|t| t.parent().is_some());
        if let Some(output) = self.output_for(window).filter(|_| !dialog) {
            let room = self.usable(&output).size;
            let asked = window.toplevel().is_some_and(|t| crate::pip::asks(&title_of(t.wl_surface()), size, room));
            if asked || std::mem::take(&mut placement(window).wants_pip) {
                return self.enter_pip(window);
            }
        }
        if let Some(at) = rule_at {
            if let Some(output) = self.output_for(window) {
                let area = self.insets(window, Mode::Normal).inside(self.usable(&output));
                let now = window_rule::place(at.unwrap_or((0, 0)), (size.w, size.h), (area.size.w, area.size.h), at.is_none());
                self.space.relocate_element(window, (area.loc.x + now.0, area.loc.y + now.1));
            }
            return;
        }
        let parent = window.toplevel().and_then(|t| t.parent()).and_then(|s| self.window_of(&s));
        if let Some(parent) = parent.and_then(|p| self.space.element_geometry(&p)) {
            let centred = (parent.loc.x + (parent.size.w - size.w) / 2, parent.loc.y + (parent.size.h - size.h) / 2);
            self.space.relocate_element(window, centred);
        }
        let Some(output) = self.output_for(window) else { return };
        let area = self.insets(window, Mode::Normal).inside(self.usable(&output));
        // `place = "center"`: a window of its own, not a dialog, goes to the middle of its screen
        if self.config.windows.place == crate::config::Place::Center && !dialog && !placement(window).remembered {
            self.space.relocate_element(window, centred_in(area, size));
        }
        let Some(location) = self.space.element_location(window) else { return };
        let x = keep_between(location.x, area.loc.x, area.loc.x + area.size.w - size.w);
        let y = keep_between(location.y, area.loc.y, area.loc.y + area.size.h - size.h);
        self.space.relocate_element(window, (x, y));
    }

    /// The screens and the parts of them left free by bars.
    pub fn layout(&self) -> Vec<(Rectangle<i32, Logical>, Rectangle<i32, Logical>)> {
        self.space.outputs().map(|o| (self.space.output_geometry(o).unwrap_or_default(), self.usable(o))).collect()
    }

    /// Screens or bars changed: maximised and full-screen windows follow, and no window is left outside.
    pub fn refit(&mut self) {
        let windows: Vec<Window> = self.space.elements().cloned().collect();
        for window in windows {
            if mode(&window) == Mode::Normal && stretch_of(&window).is_none() {
                self.keep_reachable(&window);
            } else {
                self.fit_to_screen(&window);
            }
        }
    }

    /// A shell surface drew or dropped its picture. A menu or launcher (on the overlay layer, able to take the keyboard)
    /// gets the keyboard as it appears, so it can be typed into at once. Bars are on the top layer and wait for a click.
    pub fn layer_committed(&mut self, surface: &WlSurface) {
        // a launcher appearing behind the lock gets nothing
        if self.lock.locked {
            return;
        }
        let found = self.space.outputs().find_map(|o| {
            layer_map_for_output(o).layer_for_surface(surface, WindowSurfaceType::TOPLEVEL).cloned()
        });
        let Some(layer) = found else { return };
        if !has_picture(surface) {
            self.shown_layers.remove(surface);
            return;
        }
        let appeared = self.shown_layers.insert(surface.clone());
        if appeared {
            layer.user_data().insert_if_missing(crate::animation::Mark::default);
            if let Some(mark) = layer.user_data().get::<crate::animation::Mark>() {
                mark.set(crate::animation::Arrival::Since(std::time::Instant::now()));
            }
        }
        let overlay = layer.layer() == Layer::Overlay;
        let dialog = self.admin_dialog();
        // an open program menu holds the keyboard itself: the password must not be typed into it
        if appeared && dialog.as_ref() == Some(surface) {
            self.dismiss_popups();
        }
        if appeared
            && keyboard_may_go_to(dialog.as_ref(), surface)
            && takes_keyboard_on_sight(overlay, layer.can_receive_keyboard_focus(), layer.namespace(), self.of_our_shell(&layer))
        {
            self.close_menu_unless(Some(surface));
            self.give_keyboard(Some(surface.clone()));
        }
    }

    /// Whether a surface is one of the shell we started. Any program can give its surface any name.
    pub(crate) fn of_our_shell(&self, layer: &smithay::desktop::LayerSurface) -> bool {
        let client = layer.wl_surface().client().and_then(|c| c.get_credentials(&self.display_handle).ok());
        client.and_then(|c| u32::try_from(c.pid).ok()).is_some_and(|pid| self.shell.pid() == Some(pid))
    }

    /// Our shell's administrator password dialog, while it is on a screen.
    pub(crate) fn admin_dialog(&self) -> Option<WlSurface> {
        self.space.outputs().find_map(|output| {
            let map = layer_map_for_output(output);
            let found = map
                .layers_on(Layer::Overlay)
                .find(|l| l.namespace() == crate::shots::ADMIN && has_picture(l.wl_surface()) && self.of_our_shell(l));
            found.map(|l| l.wl_surface().clone())
        })
    }

    /// The surfaces of a layer from the front. Our shell's sign of a share or a recording comes before every other of
    /// the overlay layer, so that no program's surface is put over it.
    pub(crate) fn front_to_back(&self, map: &LayerMap, layer: Layer) -> Vec<smithay::desktop::LayerSurface> {
        let mut all: Vec<_> = map.layers_on(layer).rev().cloned().collect();
        if layer == Layer::Overlay {
            all.sort_by_key(|l| !(l.namespace() == crate::shots::SHARING && self.of_our_shell(l)));
        }
        all
    }

    /// Whether another program has a surface over one of our shell's bars: a sign on it may not be seen then.
    pub(crate) fn bars_covered(&self) -> bool {
        self.space.outputs().any(|output| {
            let map = layer_map_for_output(output);
            let bars: Vec<_> = map.layers_on(Layer::Top).filter(|l| self.of_our_shell(l)).filter_map(|l| map.layer_geometry(l)).collect();
            !bars.is_empty()
                && [Layer::Top, Layer::Overlay].into_iter().any(|layer| {
                    map.layers_on(layer).any(|l| {
                        !self.of_our_shell(l)
                            && has_picture(l.wl_surface())
                            && map.layer_geometry(l).is_some_and(|at| bars.iter().any(|bar| bar.overlaps(at)))
                    })
                })
        })
    }

    /// What no other program's overlay surface may lie over: the password dialog, else the picker of a screen share,
    /// which must not be made to read as something else than it asks.
    pub(crate) fn guarded_dialog(&self) -> Option<WlSurface> {
        self.admin_dialog().or_else(|| {
            if !self.share.picking() {
                return None;
            }
            self.space.outputs().find_map(|output| {
                let map = layer_map_for_output(output);
                let found = map
                    .layers_on(Layer::Overlay)
                    .find(|l| l.namespace() == crate::shots::SHARE && has_picture(l.wl_surface()) && self.of_our_shell(l));
                found.map(|l| l.wl_surface().clone())
            })
        })
    }

    /// While the password dialog is up, another program's surface of the overlay layer is neither drawn nor touched: put
    /// over the dialog it could say something else than what is really asked. Our shell's own (its keyboard) stay.
    pub(crate) fn barred_by_dialog(&self, dialog: Option<&WlSurface>, layer: &smithay::desktop::LayerSurface) -> bool {
        barred(dialog.is_some(), layer.layer() == Layer::Overlay, || self.of_our_shell(layer))
    }

    /// A shell surface that asks for the whole keyboard (a launcher, a menu), topmost first. The password dialog goes
    /// before every other, so that nothing that comes up later is typed the password into.
    fn exclusive_layer(&self) -> Option<WlSurface> {
        if let Some(dialog) = self.guarded_dialog() {
            return Some(dialog);
        }
        for layer in [Layer::Overlay, Layer::Top] {
            for output in self.space.outputs() {
                // a full-screen window hides the top layer, so it cannot hold the keyboard there
                if layer == Layer::Top && self.fullscreen_on(output).is_some() {
                    continue;
                }
                let map = layer_map_for_output(output);
                let found = map
                    .layers_on(layer)
                    .rev()
                    .find(|l| l.cached_state().keyboard_interactivity == KeyboardInteractivity::Exclusive && has_picture(l.wl_surface()));
                if let Some(l) = found {
                    return Some(l.wl_surface().clone());
                }
            }
        }
        None
    }

    /// Keeps the keyboard where it belongs as shell surfaces and windows come and go.
    pub fn sync_keyboard(&mut self) {
        let keyboard = self.seat.get_keyboard().unwrap();
        // an open program menu holds the keyboard itself
        if keyboard.is_grabbed() {
            return;
        }
        let focus = keyboard.current_focus();
        if let Some(wanted) = self.exclusive_layer() {
            if focus.as_ref() != Some(&wanted) {
                keyboard.set_focus(self, Some(wanted), SERIAL_COUNTER.next_serial());
            }
            return;
        }
        // nobody has it: the person clicked empty ground
        let Some(focus) = focus else { return };
        let still_good = focus.is_alive()
            && (self.space.elements().any(|w| w.toplevel().is_some_and(|t| t.wl_surface() == &focus))
                || self.space.outputs().any(|o| {
                    layer_map_for_output(o)
                        .layer_for_surface(&focus, WindowSurfaceType::TOPLEVEL)
                        .is_some_and(|l| l.can_receive_keyboard_focus() && has_picture(l.wl_surface()))
                }));
        if !still_good {
            self.focus_top();
        }
    }
}

/// While the password dialog is up, the keyboard goes to it and to its own menus (the choice of user) alone.
pub(crate) fn keyboard_may_go_to<T: PartialEq>(dialog: Option<&T>, to: &T) -> bool {
    dialog.is_none_or(|dialog| dialog == to)
}

/// Whether the keyboard may be given to a surface, or to nobody (None), as things are.
fn focus_allowed<T: PartialEq>(dialog: Option<&T>, to: Option<&T>) -> bool {
    dialog.is_none() || dialog == to
}

fn barred(dialog_up: bool, overlay: bool, ours: impl FnOnce() -> bool) -> bool {
    dialog_up && overlay && !ours()
}

/// A menu or launcher gets the keyboard as it appears. Our shell's notification pop-ups do not, though they can have
/// it: their reply box takes it only when the person clicks. Another program's surface of that name is like any other.
fn takes_keyboard_on_sight(overlay: bool, can_take: bool, namespace: &str, ours: bool) -> bool {
    overlay && can_take && !(ours && namespace == "zohara-notifications")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_notification_does_not_take_the_keyboard_by_appearing() {
        assert!(super::takes_keyboard_on_sight(true, true, "zohara-menu", true));
        assert!(!super::takes_keyboard_on_sight(true, true, "zohara-notifications", true));
        assert!(super::takes_keyboard_on_sight(true, true, "zohara-notifications", false), "the name alone is nothing");
        assert!(!super::takes_keyboard_on_sight(false, true, "zohara-menu", true));
        assert!(!super::takes_keyboard_on_sight(true, false, "zohara-menu", false));
        assert!(super::keyboard_may_go_to(None, &1));
        assert!(super::keyboard_may_go_to(Some(&1), &1), "the password dialog and its own menus");
        assert!(!super::keyboard_may_go_to(Some(&1), &2), "no other program's menu while it is up");
    }

    #[test]
    fn nothing_takes_the_keyboard_from_the_password_dialog_or_covers_it() {
        assert!(super::focus_allowed(None, Some(&1)) && super::focus_allowed::<i32>(None, None));
        assert!(super::focus_allowed(Some(&1), Some(&1)));
        assert!(!super::focus_allowed(Some(&1), Some(&2)), "a window that asks to be active");
        assert!(!super::focus_allowed(Some(&1), None), "a click on empty ground");
        assert!(super::barred(true, true, || false), "another program's overlay");
        assert!(!super::barred(true, true, || true), "our own on-screen keyboard");
        assert!(!super::barred(false, true, || false) && !super::barred(true, false, || false));
    }

    #[test]
    fn a_stretch_keeps_its_width_and_takes_the_height_of_the_screen() {
        let inner: Rectangle<i32, Logical> = Rectangle::new((0, 32).into(), (1280, 768).into());
        let now: Rectangle<i32, Logical> = Rectangle::new((100, 200).into(), (640, 400).into());
        assert_eq!(stretch_area(inner, now, Stretch::Vertical), Rectangle::new((100, 32).into(), (640, 768).into()));
        assert_eq!(stretch_area(inner, now, Stretch::Horizontal), Rectangle::new((0, 200).into(), (1280, 400).into()));
        // wider than its screen: as wide as the screen, and still on it
        let wide: Rectangle<i32, Logical> = Rectangle::new((1000, 100).into(), (2000, 300).into());
        assert_eq!(stretch_area(inner, wide, Stretch::Vertical), Rectangle::new((0, 32).into(), (1280, 768).into()));
    }

    use super::*;

    #[test]
    fn a_new_window_is_centred_in_the_free_part() {
        let area: Rectangle<i32, Logical> = Rectangle::new((10, 20).into(), (1000, 700).into());
        assert_eq!(centred_in(area, (400, 300).into()), Point::from((310, 220)));
    }

    #[test]
    fn a_program_is_named_by_its_app_id_and_else_by_its_client() {
        let s = |t: &str| Some(t.to_string());
        assert_eq!(program_key(s("foot"), s("client 1")), s("foot"));
        assert_eq!(program_key(s(""), s("client 1")), s("client 1"));
        assert_eq!(program_key(None, None), None);
    }

    #[test]
    fn the_other_half_is_free_unless_a_window_is_in_it_or_covers_the_screen() {
        let area: Rectangle<i32, Logical> = Rectangle::new((0, 0).into(), (1000, 700).into());
        let free = Mode::Snapped(Side::Right);
        assert!(zone_free(area, 8, free, [].into_iter()));
        assert!(zone_free(area, 8, free, [Mode::Snapped(Side::Left), Mode::Normal].into_iter()), "the snapped side is not the free one");
        assert!(zone_free(area, 8, free, [Mode::Snapped(Side::TopLeft), Mode::Snapped(Side::BottomLeft)].into_iter()));
        assert!(!zone_free(area, 8, free, [Mode::Snapped(Side::Right)].into_iter()));
        assert!(!zone_free(area, 8, free, [Mode::Snapped(Side::BottomRight)].into_iter()), "a lower quarter is in it too");
        assert!(!zone_free(area, 8, free, [Mode::Maximized].into_iter()));
        assert!(!zone_free(area, 8, Mode::Snapped(Side::Left), [Mode::Fullscreen].into_iter()));
    }

    #[test]
    fn a_column_is_free_unless_a_window_has_part_of_it() {
        let area: Rectangle<i32, Logical> = Rectangle::new((0, 0).into(), (1920, 1000).into());
        let middle = Mode::Columns(Columns::new(1, 1));
        assert!(zone_free(area, 8, middle, [Mode::Columns(Columns::new(0, 0)), Mode::Columns(Columns::new(2, 2))].into_iter()));
        assert!(!zone_free(area, 8, middle, [Mode::Snapped(Side::Left)].into_iter()), "a half reaches over the middle third");
        assert!(!zone_free(area, 8, middle, [Mode::Columns(Columns::new(0, 1))].into_iter()), "two thirds reach into the middle");
        assert!(!zone_free(area, 8, middle, [Mode::Snapped(Side::Right)].into_iter()), "the right half reaches into the middle");
    }

    #[test]
    fn columns_share_the_screen_with_the_gap_round_and_between() {
        let area: Rectangle<i32, Logical> = Rectangle::new((0, 0).into(), (1920, 1000).into());
        let c = |first, last| columns_part(area, Columns::new(first, last), 8);
        assert_eq!((c(0, 0).loc.x, c(0, 0).size.w), (8, 629));
        assert_eq!((c(1, 1).loc.x, c(1, 1).size.w), (645, 629));
        assert_eq!((c(2, 2).loc.x, c(2, 2).size.w), (1282, 630), "the rounding goes to the last");
        assert_eq!((c(0, 1).loc.x, c(0, 1).size.w), (8, 1266));
        assert_eq!((c(1, 2).loc.x, c(1, 2).size.w), (645, 1267));
        assert_eq!((c(0, 0).size.h, c(0, 0).loc.y), (984, 8));
        assert_eq!(zone_rect(area, Mode::Columns(Columns::new(0, 0)), 8), c(0, 0));
    }

    #[test]
    fn halves_share_the_screen_with_the_gap_around_and_between() {
        let area: Rectangle<i32, Logical> = Rectangle::new((10, 0).into(), (1001, 700).into());
        let (l, r) = (part_of(area, Side::Left, 0), part_of(area, Side::Right, 0));
        assert_eq!((l.loc.x, l.size.w, r.loc.x, r.size.w, r.size.h), (10, 500, 510, 501, 700));
        let (l, r) = (part_of(area, Side::Left, 12), part_of(area, Side::Right, 12));
        assert_eq!((l.loc.x, l.loc.y, l.size.w, l.size.h), (22, 12, 482, 676));
        assert_eq!(r.loc.x - (l.loc.x + l.size.w), 12);
        assert_eq!(area.loc.x + area.size.w - (r.loc.x + r.size.w), 12);
    }

    #[test]
    fn quarters_fill_the_halves_with_the_gap_between_them() {
        let area: Rectangle<i32, Logical> = Rectangle::new((0, 0).into(), (1000, 701).into());
        let half = part_of(area, Side::Left, 10);
        let (top, bottom) = (part_of(area, Side::TopLeft, 10), part_of(area, Side::BottomLeft, 10));
        assert_eq!((top.loc.x, top.size.w, bottom.loc.x, bottom.size.w), (half.loc.x, half.size.w, half.loc.x, half.size.w));
        assert_eq!((top.loc.y, bottom.loc.y - (top.loc.y + top.size.h)), (half.loc.y, 10));
        assert_eq!(bottom.loc.y + bottom.size.h, half.loc.y + half.size.h);
        assert_eq!(part_of(area, Side::TopRight, 10).loc.x, part_of(area, Side::Right, 10).loc.x);
    }

    #[test]
    fn the_most_recently_used_come_first_and_ties_keep_their_order() {
        assert_eq!(most_recent_first(&[0, 5, 0, 9, 5]), vec![3, 1, 4, 0, 2]);
        assert_eq!(most_recent_first(&[]), Vec::<usize>::new());
    }

    #[test]
    fn a_window_kept_below_is_behind_until_it_is_full_screen() {
        let usual = layer_of(false, false, Mode::Normal);
        assert!(layer_of(false, true, Mode::Normal) < usual && usual < layer_of(true, false, Mode::Normal));
        assert!(layer_of(false, true, Mode::Maximized) < usual, "a maximised one stays behind");
        assert_eq!(layer_of(false, true, Mode::Fullscreen), usual);
        assert!(layer_of(true, false, Mode::Fullscreen) > usual);
        // and still in front of the desktop's own surfaces
        assert!(layer_of(false, true, Mode::Normal) > RenderZindex::Bottom as u8);
    }

    #[test]
    fn the_next_window_is_not_always_the_one_kept_below() {
        assert_eq!(next_of(Some(3), &[]), Some(Next::Plain));
        assert_eq!(next_of(Some(3), &[7, 5]), Some(Next::Plain), "those kept below were used later");
        assert_eq!(next_of(Some(6), &[7, 5]), Some(Next::Kept(1)), "the longest unused of them");
        assert_eq!(next_of(None, &[7, 5]), Some(Next::Kept(1)));
        assert_eq!(next_of(None, &[]), None);
        // three windows, one of them kept below: all come round
        let (mut used, mut back, mut seen) = ([1, 2, 3], vec![0, 1], Vec::new());
        for now in 4..10 {
            let chosen = match next_of(back.first().map(|&w| used[w]), &[used[2]]) {
                Some(Next::Plain) => back.remove(0),
                _ => 2,
            };
            if chosen != 2 {
                back.push(chosen);
            }
            used[chosen] = now;
            seen.push(chosen);
        }
        assert_eq!(seen, vec![0, 1, 2, 0, 1, 2]);
    }

    #[test]
    fn steps_up_and_down_go_through_the_half() {
        assert_eq!(Side::Left.up(), Some(Side::TopLeft));
        assert_eq!(Side::TopLeft.up(), None);
        assert_eq!(Side::BottomRight.up(), Some(Side::Right));
        assert_eq!(Side::TopRight.down(), Some(Side::Right));
        assert_eq!(Side::Right.down(), Some(Side::BottomRight));
        assert_eq!(Side::BottomRight.down(), None);
        assert_eq!(Side::BottomLeft.moved(false), Side::BottomRight);
    }
}

#[cfg(test)]
mod chain_tests {
    use super::{above_in_line, below, comes_back_with, follow};

    #[test]
    fn the_wheel_steps_a_tenth_and_stops_at_a_fifth_and_at_solid() {
        use super::wheeled;
        assert!((wheeled(1.0, 1.0) - 0.9).abs() < 1e-6);
        assert!((wheeled(0.5, -1.0) - 0.6).abs() < 1e-6);
        assert_eq!(wheeled(0.25, 3.0), 0.2);
        assert_eq!(wheeled(0.95, -2.0), 1.0);
    }

    #[test]
    fn only_a_window_down_with_its_parent_has_no_card_of_its_own() {
        // 1 is the parent, 2 its dialog; the number's desktop is 0, except 3's
        let desktop = |w: &i32| usize::from(*w == 3);
        assert!(comes_back_with(&2, &[1], &[1, 2], desktop));
        assert!(!comes_back_with(&2, &[1], &[1], desktop), "shown, or on another desktop: it keeps its entry");
        assert!(!comes_back_with(&2, &[1], &[2], desktop), "its parent is not down");
        assert!(!comes_back_with(&3, &[1], &[1, 3], desktop), "down on another desktop than the parent");
    }

    #[test]
    fn a_family_is_walked_both_ways_and_a_loop_ends() {
        // 1 is the program's window, 2 its dialog, 3 a dialog of 2, 4 another program's
        let parent = |w: &i32| match w {
            2 => Some(1),
            3 => Some(2),
            _ => None,
        };
        assert_eq!(above_in_line(&3, 8, parent), vec![2, 1]);
        assert!(above_in_line(&1, 8, parent).is_empty());
        assert_eq!(below(&1, &[3, 4, 2, 1], parent), vec![2, 3], "parents before children");
        assert!(below(&4, &[1, 2, 3], parent).is_empty());
        let round = |w: &i32| Some(if *w == 1 { 2 } else { 1 });
        assert_eq!(above_in_line(&1, 8, round), vec![2]);
        assert_eq!(below(&1, &[1, 2], round), vec![2]);
    }

    #[test]
    fn a_chain_is_followed_and_a_loop_is_cut() {
        let next = |w: &i32| match w {
            1 => Some(2),
            2 => Some(3),
            3 => None,
            _ => None,
        };
        assert_eq!(follow(1, 8, next), 3);
        assert_eq!(follow(1, 1, next), 2, "no more steps than allowed");
        // two that name each other: the walk is cut by the step count (eight steps is back where it began)
        let loop_of_two = |w: &i32| Some(if *w == 1 { 2 } else { 1 });
        assert_eq!(follow(1, 8, loop_of_two), 1);
        assert_eq!(follow(1, 3, loop_of_two), 2);
        assert_eq!(follow(5, 8, |_| None), 5);
    }
}
