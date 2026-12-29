//! Choosing what to picture (Super+Shift+S): a toolbar at the top of the screen picks the source (an area, a window or a
//! screen), the delay and the pointer. An area is drawn by dragging, then moved and changed with its handles or the arrow keys.
//! Escape goes back a step, Enter or a double click takes it. Nothing is chosen while the screen is locked.
//!
//! The same chooser draws the part of the screen to share (`share.rs`, `Pick::share`): an area alone, with "Share this
//! area" and "Cancel".
//!
//! And it is where a recording is chosen (`record.rs`): a second row switches between Picture and Video. In video the
//! sounds, the pointer, the click rings and the frame rate stand in place of the delay, and Record begins (with the count
//! of `[recording] countdown`). Super+Shift+R opens it in video.

use std::{cell::RefCell, time::{Duration, Instant}};

use smithay::{
    backend::{input::TouchSlot, renderer::{element::{Id, memory::MemoryRenderBuffer}, utils::CommitCounter}},
    desktop::Window,
    input::{keyboard::Keysym, pointer::{CursorIcon, CursorImageStatus}},
    reexports::calloop::{RegistrationToken, timer::{TimeoutAction, Timer}},
    utils::{Logical, Point, Rectangle, Size},
};

use crate::{
    record::Choices,
    shots::Shot,
    state::State,
    protocols,
    windows::Target,
};

/// Smaller than this was a click, not a choice.
const LEAST: i32 = 4;

/// Ids for the drawing: four shade parts, four outline sides, eight handles, then one per toolbar button.
const IDS: usize = 8 + 8 + MOST_BUTTONS;
/// The most buttons a toolbar has, both rows.
const MOST_BUTTONS: usize = 12;
const _: () = assert!(SHARE_BUTTONS.len() <= MOST_BUTTONS && BUTTONS.len() + 2 <= MOST_BUTTONS && VIDEO_BUTTONS.len() + 3 <= MOST_BUTTONS);
/// The count goes down once a second.
const SECOND: Duration = Duration::from_secs(1);
/// Two presses this soon, and this near, are a double click.
const DOUBLE: Duration = Duration::from_millis(400);
const DOUBLE_REACH: f64 = 6.0;

/// Pictures of words kept between frames: the eight buttons in both colours, the count and a few area sizes.
const MOST_PICTURES: usize = 32;

/// A kept picture of some words: the words, the box's colour, the picture and its size in points.
type Words = (String, [u8; 3], MemoryRenderBuffer, Size<i32, Logical>);

/// What a press or touch is doing, from its start until it comes up.
#[derive(Clone, Copy)]
enum Drag {
    /// A new area, from where it began.
    Draw(Point<f64, Logical>),
    /// One handle of the area as it was when the press came.
    Edit { handle: Handle, at: Point<f64, Logical>, origin: Rectangle<i32, Logical> },
    /// A window or a screen: chosen when the button comes up.
    Click,
}

/// The chooser of Super+Shift+S. While it chooses, nothing reaches a program. While a delay counts, the programs have the
/// keys and the pointer again (that is what a delay is for: a menu can be opened), and only the count is drawn.
pub struct Pick {
    pub source: Source,
    pub delay: Delay,
    /// Whether the pointer is in the picture.
    pub pointer: bool,
    /// The area is for screen sharing, not for a picture.
    pub share: bool,
    /// A recording is chosen, not a picture, and what goes into it.
    pub video: bool,
    pub choices: Choices,
    /// The drawn area (area source), in points.
    pub area: Option<Rectangle<i32, Logical>>,
    /// The window or screen under the pointer (the other two sources), in points.
    pub hover: Option<Rectangle<i32, Logical>>,
    /// The window under the pointer or finger (window source). The one pictured, also after a delay.
    over: Option<Window>,
    pictures: RefCell<Vec<Words>>,
    /// Seconds still to wait, once a delay runs.
    pub left: Option<u32>,
    timer: Option<RegistrationToken>,
    drag: Option<(Drag, Option<TouchSlot>)>,
    last: Option<(Instant, Point<f64, Logical>)>,
    /// The ids of the drawing (see `IDS`).
    pub ids: Vec<Id>,
    pub commit: CommitCounter,
}

impl Pick {
    fn new(pointer: bool) -> Self {
        Self {
            source: Source::Area,
            delay: Delay::Now,
            pointer,
            share: false,
            video: false,
            choices: Choices { sound: true, mic: false, pointer: true, clicks: false, fps: 30 },
            area: None,
            hover: None,
            over: None,
            pictures: RefCell::default(),
            left: None,
            timer: None,
            drag: None,
            last: None,
            ids: (0..IDS).map(|_| Id::new()).collect(),
            commit: Default::default(),
        }
    }

    /// Which toolbar it has.
    pub fn tools(&self) -> Tools {
        match (self.share, self.video) {
            (true, _) => Tools::Share,
            (false, true) => Tools::Video,
            (false, false) => Tools::Picture,
        }
    }

    /// Whether a button is lit: chosen now, or, for Share and Record, there is something to take.
    pub fn lit(&self, button: Button) -> bool {
        match button {
            Button::Share => self.area.is_some(),
            Button::Record => match self.source {
                Source::Area => self.area.is_some(),
                Source::Screen => true,
                Source::Window => false,
            },
            _ => chosen(button, self),
        }
    }

    /// The words on a button.
    pub fn label(&self, button: Button) -> &'static str {
        label(button, if self.video { self.choices.pointer } else { self.pointer }, self.choices)
    }

    /// What the chooser says under its buttons, when there is something to say.
    pub fn hint(&self) -> Option<&'static str> {
        match (self.tools(), self.source) {
            (Tools::Share, _) if self.area.is_none() => Some("Drag over the part of the screen to share. Esc cancels."),
            (Tools::Video, Source::Area) if self.area.is_none() => Some("Drag over the part to record. Esc cancels."),
            (Tools::Video, Source::Window) => Some("Click the window to record. Esc cancels."),
            (Tools::Video, Source::Screen) => Some("Click a screen, or press Record. Esc cancels."),
            _ => None,
        }
    }

    /// Whether a delay is counting: the input is the programs' again.
    pub fn counting(&self) -> bool {
        self.left.is_some()
    }

    /// The picture of `words` on a box of `colour`, made once and kept: a new one every frame would be drawn every frame.
    pub fn words(&self, words: &str, colour: [u8; 3], make: impl FnOnce() -> (MemoryRenderBuffer, Size<i32, Logical>)) -> (MemoryRenderBuffer, Size<i32, Logical>) {
        let mut kept = self.pictures.borrow_mut();
        if let Some((_, _, picture, size)) = kept.iter().find(|(w, c, ..)| w == words && *c == colour) {
            return (picture.clone(), *size);
        }
        let (picture, size) = make();
        if kept.len() >= MOST_PICTURES {
            kept.clear();
        }
        kept.push((words.to_owned(), colour, picture.clone(), size));
        (picture, size)
    }

    /// The rectangle to show as chosen: the area, or the window or screen under the pointer.
    pub fn chosen(&self) -> Option<Rectangle<i32, Logical>> {
        match self.source {
            Source::Area => self.area,
            _ => self.hover,
        }
    }
}

/// The rectangle with these two corners, in whole points.
fn between(a: Point<f64, Logical>, b: Point<f64, Logical>) -> Rectangle<i32, Logical> {
    // to the nearest point: a place reported a hair past a point must not take in the next one
    let (left, top) = (a.x.min(b.x).round() as i32, a.y.min(b.y).round() as i32);
    let (right, bottom) = (a.x.max(b.x).round() as i32, a.y.max(b.y).round() as i32);
    Rectangle::new((left, top).into(), (right - left, bottom - top).into())
}

/// What of `area` lies around `hole`: above, below, left and right of it. Without a hole the first is all of it.
pub fn around(area: Rectangle<i32, Logical>, hole: Option<Rectangle<i32, Logical>>) -> [Rectangle<i32, Logical>; 4] {
    let part = |x0: i32, y0: i32, x1: i32, y1: i32| Rectangle::new((x0, y0).into(), ((x1 - x0).max(0), (y1 - y0).max(0)).into());
    let (x0, y0, x1, y1) = (area.loc.x, area.loc.y, area.loc.x + area.size.w, area.loc.y + area.size.h);
    let Some(hole) = hole.and_then(|h| h.intersection(area)) else {
        return [area, part(x0, y0, x0, y0), part(x0, y0, x0, y0), part(x0, y0, x0, y0)];
    };
    let (left, top, right, bottom) = (hole.loc.x, hole.loc.y, hole.loc.x + hole.size.w, hole.loc.y + hole.size.h);
    [part(x0, y0, x1, top), part(x0, bottom, x1, y1), part(x0, top, left, bottom), part(right, top, x1, bottom)]
}

/// A handle of a drawn area: its eight points (corners and sides), or the whole area (`Move`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
    NW,
    Move,
}

/// The eight points, in the order they are drawn.
pub const HANDLES: [Handle; 8] = [Handle::N, Handle::NE, Handle::E, Handle::SE, Handle::S, Handle::SW, Handle::W, Handle::NW];

/// Side of a handle's square, in points: a press this near a point takes the handle.
pub const HANDLE: i32 = 14;

impl Handle {
    fn left(self) -> bool {
        matches!(self, Handle::W | Handle::NW | Handle::SW)
    }

    fn right(self) -> bool {
        matches!(self, Handle::E | Handle::NE | Handle::SE)
    }

    fn top(self) -> bool {
        matches!(self, Handle::N | Handle::NE | Handle::NW)
    }

    fn bottom(self) -> bool {
        matches!(self, Handle::S | Handle::SE | Handle::SW)
    }

    /// Where the handle sits on `r`: its corner, or the middle of its side.
    pub fn spot(self, r: Rectangle<i32, Logical>) -> Point<f64, Logical> {
        let x = if self.left() { r.loc.x } else if self.right() { r.loc.x + r.size.w } else { r.loc.x + r.size.w / 2 };
        let y = if self.top() { r.loc.y } else if self.bottom() { r.loc.y + r.size.h } else { r.loc.y + r.size.h / 2 };
        Point::from((f64::from(x), f64::from(y)))
    }
}

/// Whether `at` is inside `r` (its right and bottom edges are not).
fn inside(r: Rectangle<i32, Logical>, at: Point<f64, Logical>) -> bool {
    at.x >= f64::from(r.loc.x) && at.x < f64::from(r.loc.x + r.size.w) && at.y >= f64::from(r.loc.y) && at.y < f64::from(r.loc.y + r.size.h)
}

/// What a press at `at` takes of the area `r`: a handle near it, else the area itself when `at` is in it.
pub fn grab_at(r: Rectangle<i32, Logical>, at: Point<f64, Logical>) -> Option<Handle> {
    let half = f64::from(HANDLE) / 2.0;
    HANDLES
        .into_iter()
        .find(|h| {
            let s = h.spot(r);
            (at.x - s.x).abs() <= half && (at.y - s.y).abs() <= half
        })
        .or_else(|| inside(r, at).then_some(Handle::Move))
}

/// The area `origin` after `handle` is dragged by (`dx`, `dy`) points. It stays in `bounds` and is at least `LEAST` wide and
/// high; `Move` keeps its size and only moves it.
pub fn reshape(origin: Rectangle<i32, Logical>, handle: Handle, dx: i32, dy: i32, bounds: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
    let (mut x0, mut y0) = (origin.loc.x, origin.loc.y);
    let (mut x1, mut y1) = (x0 + origin.size.w, y0 + origin.size.h);
    let (bx1, by1) = (bounds.loc.x + bounds.size.w, bounds.loc.y + bounds.size.h);
    if handle == Handle::Move {
        let w = origin.size.w.min(bounds.size.w);
        let h = origin.size.h.min(bounds.size.h);
        let x = (x0 + dx).min(bx1 - w).max(bounds.loc.x);
        let y = (y0 + dy).min(by1 - h).max(bounds.loc.y);
        return Rectangle::new((x, y).into(), (w, h).into());
    }
    if handle.left() {
        x0 = (x0 + dx).min(x1 - LEAST).max(bounds.loc.x);
    }
    if handle.right() {
        x1 = (x1 + dx).max(x0 + LEAST).min(bx1);
    }
    if handle.top() {
        y0 = (y0 + dy).min(y1 - LEAST).max(bounds.loc.y);
    }
    if handle.bottom() {
        y1 = (y1 + dy).max(y0 + LEAST).min(by1);
    }
    Rectangle::new((x0, y0).into(), ((x1 - x0).max(0), (y1 - y0).max(0)).into())
}

/// An arrow key. Plain arrows move the area by ten points, Ctrl by one; Shift moves the edge the arrow points at instead,
/// so the area grows or shrinks on that side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrow {
    Left,
    Right,
    Up,
    Down,
}

/// The area after an arrow key (see `Arrow`).
pub fn arrow(r: Rectangle<i32, Logical>, key: Arrow, shift: bool, ctrl: bool, bounds: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
    let step = if ctrl { 1 } else { STEP };
    let (dx, dy, edge) = match key {
        Arrow::Left => (-step, 0, Handle::W),
        Arrow::Right => (step, 0, Handle::E),
        Arrow::Up => (0, -step, Handle::N),
        Arrow::Down => (0, step, Handle::S),
    };
    reshape(r, if shift { edge } else { Handle::Move }, dx, dy, bounds)
}

/// Points moved by an arrow key.
pub const STEP: i32 = 10;

/// What the toolbar at the top of a screen offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Area,
    Window,
    Screen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delay {
    Now,
    Three,
    Ten,
}

impl Delay {
    pub fn secs(self) -> u32 {
        match self {
            Delay::Now => 0,
            Delay::Three => 3,
            Delay::Ten => 10,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Source(Source),
    Delay(Delay),
    Pointer,
    Cancel,
    /// Screen sharing's own: take the area.
    Share,
    /// Picture, or video.
    Mode(bool),
    /// A recording's own: the computer's sound, the microphone, click rings, the frame rate, and begin.
    Sound,
    Mic,
    Clicks,
    Fps,
    Record,
}

/// Which toolbar the chooser has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tools {
    Picture,
    Video,
    Share,
}

/// The buttons, left to right.
pub const BUTTONS: [Button; 8] = [
    Button::Source(Source::Area),
    Button::Source(Source::Window),
    Button::Source(Source::Screen),
    Button::Delay(Delay::Now),
    Button::Delay(Delay::Three),
    Button::Delay(Delay::Ten),
    Button::Pointer,
    Button::Cancel,
];

/// A recording's first row.
pub const VIDEO_BUTTONS: [Button; 9] = [
    Button::Source(Source::Area),
    Button::Source(Source::Window),
    Button::Source(Source::Screen),
    Button::Sound,
    Button::Mic,
    Button::Pointer,
    Button::Clicks,
    Button::Fps,
    Button::Cancel,
];

const BUTTON_W: i32 = 96;
const BUTTON_H: i32 = 30;
const GAP: i32 = 6;
const TOP: i32 = 12;
const MARGIN: i32 = 12;

/// The words on a button; the pointer's button says whether it is in the picture.
pub fn label(button: Button, pointer: bool, choices: Choices) -> &'static str {
    match button {
        Button::Mode(false) => "Picture",
        Button::Mode(true) => "Video",
        Button::Sound if choices.sound => "Sound on",
        Button::Sound => "Sound off",
        Button::Mic if choices.mic => "Mic on",
        Button::Mic => "Mic off",
        Button::Clicks if choices.clicks => "Clicks on",
        Button::Clicks => "Clicks off",
        Button::Fps if choices.fps >= 60 => "60 fps",
        Button::Fps => "30 fps",
        Button::Record => "Record",
        Button::Source(Source::Area) => "Area",
        Button::Source(Source::Window) => "Window",
        Button::Source(Source::Screen) => "Screen",
        Button::Delay(Delay::Now) => "Now",
        Button::Delay(Delay::Three) => "3 s",
        Button::Delay(Delay::Ten) => "10 s",
        Button::Pointer if pointer => "Pointer on",
        Button::Pointer => "Pointer off",
        Button::Cancel => "Cancel",
        Button::Share => "Share this area",
    }
}

/// The buttons while a part of the screen to share is drawn.
pub const SHARE_BUTTONS: [Button; 2] = [Button::Share, Button::Cancel];
/// Its buttons are wider: "Share this area" must fit.
const SHARE_BUTTON_W: i32 = 150;

/// The toolbar at the top of `screen`: one box per button, centred, narrower on a small screen. A picture's and a
/// recording's have a second row with the switch between the two, at the same place in both (a second click must not
/// land on another button), and for a recording Record stands beside it.
pub fn toolbar(screen: Rectangle<i32, Logical>, tools: Tools) -> Vec<(Button, Rectangle<i32, Logical>)> {
    let (first, widest): (&[Button], i32) = match tools {
        Tools::Share => (&SHARE_BUTTONS, SHARE_BUTTON_W),
        Tools::Picture => (&BUTTONS, BUTTON_W),
        Tools::Video => (&VIDEO_BUTTONS, BUTTON_W),
    };
    let row = |buttons: &[Button], y: i32| {
        let n = buttons.len() as i32;
        let room = (screen.size.w - 2 * MARGIN - (n - 1) * GAP).max(n);
        let w = (room / n.max(1)).min(widest);
        let x0 = screen.loc.x + (screen.size.w - (n * w + (n - 1) * GAP)) / 2;
        let place = move |(i, b): (usize, &Button)| (*b, Rectangle::new((x0 + i as i32 * (w + GAP), y).into(), (w, BUTTON_H).into()));
        buttons.iter().enumerate().map(place).collect::<Vec<_>>()
    };
    let mut boxes = row(first, screen.loc.y + TOP);
    if tools != Tools::Share {
        let switch = row(&[Button::Mode(false), Button::Mode(true)], screen.loc.y + TOP + BUTTON_H + GAP);
        if let (Tools::Video, Some((_, video))) = (tools, switch.last()) {
            let beside = Rectangle::new((video.loc.x + video.size.w + 3 * GAP, video.loc.y).into(), video.size);
            boxes.extend(switch.iter().copied());
            boxes.push((Button::Record, beside));
        } else {
            boxes.extend(switch);
        }
    }
    boxes
}

/// The button under `at` on the toolbar of `screen`.
pub fn button_at(screen: Rectangle<i32, Logical>, at: Point<f64, Logical>, tools: Tools) -> Option<Button> {
    toolbar(screen, tools).into_iter().find(|(_, r)| inside(*r, at)).map(|(b, _)| b)
}

/// Whether a button is the one chosen now (the source, the delay, what is switched on, or picture or video).
pub fn chosen(button: Button, pick: &Pick) -> bool {
    match button {
        Button::Source(s) => s == pick.source,
        Button::Delay(d) => d == pick.delay,
        Button::Pointer if pick.video => pick.choices.pointer,
        Button::Pointer => pick.pointer,
        Button::Mode(video) => video == pick.video,
        Button::Sound => pick.choices.sound,
        Button::Mic => pick.choices.mic,
        Button::Clicks => pick.choices.clicks,
        Button::Cancel | Button::Share | Button::Fps | Button::Record => false,
    }
}

impl State {
    /// Whether the chooser or the colour picker has the keys, the pointer and the fingers now.
    pub fn choosing(&self) -> bool {
        self.pick.as_ref().is_some_and(|p| !p.counting()) || self.colour_picker.is_some()
    }

    pub fn start_pick(&mut self) {
        self.open_pick(Tools::Picture);
    }

    /// The chooser for the part of the screen to share. False when it cannot be shown now.
    pub fn start_share_pick(&mut self) -> bool {
        self.open_pick(Tools::Share)
    }

    /// The chooser for a recording (Super+Shift+R, quick settings).
    pub fn start_record_pick(&mut self) {
        self.open_pick(Tools::Video);
    }

    /// What goes into the next recording: what was last chosen, else the settings.
    fn record_choices(&self) -> Choices {
        self.record.chosen.unwrap_or_else(|| Choices::of(&self.config.recording))
    }

    fn open_pick(&mut self, tools: Tools) -> bool {
        if self.lock.locked || self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) {
            return false;
        }
        self.end_pick();
        let choices = self.record_choices();
        self.pick = Some(Pick { share: tools == Tools::Share, video: tools == Tools::Video, choices, ..Pick::new(false) });
        self.pick_hover(self.pointer_location);
        // the program under the pointer loses it
        self.pointer_to(self.pointer_location, smithay::backend::input::InputTime::now());
        self.pick_cursor();
        true
    }

    /// Takes the chooser away, with its countdown, and the colour picker; nothing is taken.
    pub fn end_pick(&mut self) {
        self.end_colour_pick();
        if let Some(mut pick) = self.pick.take() {
            if let Some(token) = pick.timer.take() {
                self.handle.remove(token);
            }
            self.cursor_status = CursorImageStatus::default_named();
            self.pointer_back_later();
            // closed without an area: the program that asked to share is told no
            if pick.share {
                self.share_area(None);
            }
        }
    }

    /// The program under the pointer gets it again, after the keys and events in hand are done: this can be reached from
    /// inside the keyboard's own handling (Escape, Enter), where nothing that may ask about the keyboard must run.
    pub(crate) fn pointer_back_later(&mut self) {
        self.handle.insert_idle(|state| {
            if !state.lock.locked {
                state.pointer_to(state.pointer_location, smithay::backend::input::InputTime::now());
            }
        });
    }

    pub(crate) fn pick_cursor(&mut self) {
        let area = self.pick.as_ref().is_some_and(|p| p.source == Source::Area && !p.counting());
        self.cursor_status = if area { CursorImageStatus::Named(CursorIcon::Crosshair) } else { CursorImageStatus::default_named() };
    }

    /// All the screens together, in points.
    fn pick_bounds(&self) -> Rectangle<i32, Logical> {
        let mut rects = self.space.outputs().filter_map(|o| self.space.output_geometry(o));
        let Some(first) = rects.next() else { return Rectangle::new((0, 0).into(), (1, 1).into()) };
        rects.fold(first, |a, r| {
            let (x0, y0) = (a.loc.x.min(r.loc.x), a.loc.y.min(r.loc.y));
            let x1 = (a.loc.x + a.size.w).max(r.loc.x + r.size.w);
            let y1 = (a.loc.y + a.size.h).max(r.loc.y + r.size.h);
            Rectangle::new((x0, y0).into(), (x1 - x0, y1 - y0).into())
        })
    }

    /// The screen under `at`, whose toolbar is at its top (the whole of the screens when none is).
    pub fn pick_screen(&self, at: Point<f64, Logical>) -> Rectangle<i32, Logical> {
        self.space.output_under(at).next().and_then(|o| self.space.output_geometry(o)).unwrap_or_else(|| self.pick_bounds())
    }

    /// The window or screen under `at` (the pointer or a finger), for the window and screen sources.
    fn pick_hover(&mut self, at: Point<f64, Logical>) {
        let Some(source) = self.pick.as_ref().map(|p| p.source) else { return };
        let over = (source == Source::Window).then(|| self.window_seen_at(at)).flatten();
        let hover = match source {
            Source::Area => None,
            Source::Window => over.as_ref().and_then(|w| self.space.element_geometry(w)),
            Source::Screen => self.space.output_under(at).next().and_then(|o| self.space.output_geometry(o)),
        };
        if let Some(pick) = self.pick.as_mut() {
            if pick.hover != hover || pick.over != over {
                pick.hover = hover;
                pick.over = over;
                pick.commit.increment();
            }
        }
    }

    /// The window seen at `at`. A program's resize margin reaches past its window and is not drawn: it takes the pointer
    /// in use, but a window lit for a picture must be the one that is seen there.
    fn window_seen_at(&self, at: Point<f64, Logical>) -> Option<Window> {
        // nothing over a panel or a bar
        let hit = self.hit(at)?;
        let window = self.window_of(&protocols::root_of(&hit.surface))?;
        // a tooltip or menu is drawn past its window: it is a surface of its own, the margin is not
        if matches!(hit.target, Target::Window(_)) && window.toplevel().is_some_and(|t| *t.wl_surface() != hit.surface) {
            return Some(window);
        }
        let seen = |w: &Window| match self.frame_of(w) {
            Some(frame) => frame.outer().to_f64().contains(at),
            None => self.space.element_geometry(w).is_some_and(|g| g.to_f64().contains(at)),
        };
        if seen(&window) {
            return Some(window);
        }
        self.space.elements().rev().find(|w| seen(w)).cloned()
    }

    /// A button of the toolbar was pressed.
    fn pick_button(&mut self, button: Button) {
        match button {
            Button::Cancel => return self.end_pick(),
            Button::Share => return self.choose_pick(),
            // a window is chosen by a click on it: what lies under this button was not chosen
            Button::Record if self.pick.as_ref().is_some_and(|p| p.source == Source::Window) => {}
            Button::Record => return self.choose_pick(),
            Button::Mode(video) => {
                if let Some(pick) = self.pick.as_mut() {
                    pick.video = video;
                }
            }
            Button::Sound | Button::Mic | Button::Clicks | Button::Fps => {
                if let Some(pick) = self.pick.as_mut() {
                    let c = &mut pick.choices;
                    match button {
                        Button::Sound => c.sound = !c.sound,
                        Button::Mic => c.mic = !c.mic,
                        Button::Clicks => c.clicks = !c.clicks,
                        _ => c.fps = if c.fps >= 60 { 30 } else { 60 },
                    }
                    self.record.chosen = Some(pick.choices);
                }
            }
            Button::Source(source) => {
                if let Some(pick) = self.pick.as_mut() {
                    if pick.source != source {
                        pick.source = source;
                        pick.area = None;
                        pick.hover = None;
                        pick.over = None;
                    }
                }
                self.pick_cursor();
            }
            Button::Delay(delay) => {
                if let Some(pick) = self.pick.as_mut() {
                    pick.delay = delay;
                }
            }
            Button::Pointer => {
                if let Some(pick) = self.pick.as_mut() {
                    if pick.video {
                        pick.choices.pointer = !pick.choices.pointer;
                        self.record.chosen = Some(pick.choices);
                    } else {
                        pick.pointer = !pick.pointer;
                    }
                }
            }
        }
        if let Some(pick) = self.pick.as_mut() {
            pick.commit.increment();
        }
        self.pick_hover(self.pointer_location);
    }

    pub fn pick_begin(&mut self, at: Point<f64, Logical>, finger: Option<TouchSlot>) {
        let screen = self.pick_screen(at);
        let Some(pick) = self.pick.as_ref() else { return };
        if pick.drag.is_some() || pick.left.is_some() {
            return;
        }
        if let Some(button) = button_at(screen, at, pick.tools()) {
            return self.pick_button(button);
        }
        // what a finger touches is chosen, not what the mouse pointer happens to be over
        self.pick_hover(at);
        let within = self.config.double_click().unwrap_or(DOUBLE);
        let Some(pick) = self.pick.as_mut() else { return };
        let double = pick.last.is_some_and(|(t, p)| t.elapsed() < within && (p.x - at.x).abs() <= DOUBLE_REACH && (p.y - at.y).abs() <= DOUBLE_REACH);
        pick.last = Some((Instant::now(), at));
        let on_area = pick.source == Source::Area && pick.area.is_some_and(|a| grab_at(a, at).is_some());
        if double && (on_area || pick.source != Source::Area) {
            return self.choose_pick();
        }
        let Some(pick) = self.pick.as_mut() else { return };
        let drag = match (pick.source, pick.area) {
            (Source::Area, Some(area)) => match grab_at(area, at) {
                Some(handle) => Drag::Edit { handle, at, origin: area },
                None => Drag::Draw(at),
            },
            (Source::Area, None) => Drag::Draw(at),
            _ => Drag::Click,
        };
        if matches!(drag, Drag::Draw(_)) {
            pick.area = None;
        }
        pick.drag = Some((drag, finger));
        pick.commit.increment();
    }

    pub fn pick_move(&mut self, at: Point<f64, Logical>, finger: Option<TouchSlot>) {
        if !self.choosing() {
            return;
        }
        let drag = self.pick.as_ref().and_then(|p| p.drag).filter(|(_, by)| *by == finger);
        if drag.is_none() || matches!(drag, Some((Drag::Click, _))) {
            if finger.is_none() || drag.is_some() {
                self.pick_hover(at);
            }
            return;
        }
        let bounds = self.pick_bounds();
        let at = Point::from((at.x.clamp(f64::from(bounds.loc.x), f64::from(bounds.loc.x + bounds.size.w)), at.y.clamp(f64::from(bounds.loc.y), f64::from(bounds.loc.y + bounds.size.h))));
        let Some(pick) = self.pick.as_mut() else { return };
        let Some((drag, _)) = pick.drag else { return };
        // a press that was dragged is not the first of a double click
        if pick.last.is_some_and(|(_, p)| (p.x - at.x).abs() > DOUBLE_REACH || (p.y - at.y).abs() > DOUBLE_REACH) {
            pick.last = None;
        }
        match drag {
            Drag::Draw(start) => pick.area = Some(between(start, at)),
            Drag::Edit { handle, at: start, origin } => {
                let (dx, dy) = ((at.x - start.x).round() as i32, (at.y - start.y).round() as i32);
                pick.area = Some(reshape(origin, handle, dx, dy, bounds));
            }
            Drag::Click => {}
        }
        pick.commit.increment();
    }

    /// The system took the fingers away: a drag by one is over, and nothing is taken.
    pub fn pick_cancel_touch(&mut self) {
        if let Some(pick) = self.pick.as_mut() {
            if pick.drag.is_some_and(|(_, by)| by.is_some()) {
                pick.drag = None;
                pick.commit.increment();
            }
        }
    }

    /// The pointer button or the finger came up: a drawn area stays to be changed, a window or screen is taken.
    pub fn pick_done(&mut self, finger: Option<TouchSlot>) {
        let Some(pick) = self.pick.as_mut() else { return };
        let Some((drag, by)) = pick.drag else { return };
        if by != finger {
            return;
        }
        pick.drag = None;
        pick.commit.increment();
        match drag {
            Drag::Draw(_) => {
                if pick.area.is_some_and(|a| a.size.w < LEAST || a.size.h < LEAST) {
                    pick.area = None;
                }
            }
            Drag::Edit { .. } => {}
            Drag::Click => self.choose_pick(),
        }
    }

    /// A key while the chooser is open: Escape goes back a step, Enter takes the choice, the arrows move or change the area.
    pub fn pick_key(&mut self, sym: Keysym, shift: bool, ctrl: bool) {
        let Some(pick) = self.pick.as_ref() else { return };
        let counting = pick.left.is_some();
        match sym {
            Keysym::Escape if counting => self.stop_count(),
            Keysym::Escape => {
                let Some(pick) = self.pick.as_mut() else { return };
                if pick.source == Source::Area && pick.area.is_some() {
                    pick.area = None;
                    pick.drag = None;
                    pick.commit.increment();
                } else {
                    self.end_pick();
                }
            }
            Keysym::Return | Keysym::KP_Enter => self.choose_pick(),
            Keysym::Left | Keysym::Right | Keysym::Up | Keysym::Down if !counting && pick.source == Source::Area => {
                let Some(area) = pick.area else { return };
                let key = match sym {
                    Keysym::Left => Arrow::Left,
                    Keysym::Right => Arrow::Right,
                    Keysym::Up => Arrow::Up,
                    _ => Arrow::Down,
                };
                let bounds = self.pick_bounds();
                if let Some(pick) = self.pick.as_mut() {
                    pick.area = Some(arrow(area, key, shift, ctrl, bounds));
                    pick.commit.increment();
                }
            }
            _ => {}
        }
    }

    /// Escape during the count: nothing is taken, the chooser is shown again.
    fn stop_count(&mut self) {
        let Some(pick) = self.pick.as_mut() else { return };
        let token = pick.timer.take();
        pick.left = None;
        pick.drag = None;
        pick.commit.increment();
        if let Some(token) = token {
            self.handle.remove(token);
        }
        self.pick_cursor();
        self.pointer_back_later();
    }

    /// The choice is made: the picture now, or after the delay, whose count is drawn on the screen first.
    pub fn choose_pick(&mut self) {
        let Some(pick) = self.pick.as_ref() else { return };
        if pick.left.is_some() || pick.chosen().is_none_or(|r| r.size.w < LEAST || r.size.h < LEAST) {
            return;
        }
        // a recording counts by its own setting (`record.rs`)
        if pick.delay == Delay::Now || pick.video {
            return self.take_chosen();
        }
        let secs = pick.delay.secs();
        if let Some(pick) = self.pick.as_mut() {
            pick.left = Some(secs);
            pick.drag = None;
            pick.commit.increment();
        }
        let added = self.handle.insert_source(Timer::from_duration(SECOND), |_, _, state| count_down(state));
        match added {
            Ok(token) => {
                if let Some(pick) = self.pick.as_mut() {
                    pick.timer = Some(token);
                }
                self.pick_cursor();
                self.pointer_back_later();
            }
            Err(e) => {
                eprintln!("zohara-session: the countdown will not run: {e}");
                self.end_pick();
            }
        }
    }

    /// Ends the chooser, then takes the picture of what it chose (with the pointer if asked).
    fn take_chosen(&mut self) {
        let Some(pick) = self.pick.as_mut() else { return };
        if std::mem::take(&mut pick.share) {
            let area = pick.area;
            self.end_pick();
            return self.share_area(area);
        }
        let (source, pointer, chosen, over) = (pick.source, pick.pointer, pick.chosen(), pick.over.clone());
        if pick.video {
            let choices = pick.choices;
            self.end_pick();
            self.record.chosen = Some(choices);
            let target = match source {
                Source::Area | Source::Screen => chosen.and_then(|r| self.record_area(r)),
                Source::Window => over.and_then(|w| self.record_window(&w)),
            };
            if let Some(target) = target {
                self.record_start(target, choices);
            }
            return;
        }
        let shot = match source {
            Source::Area | Source::Screen => chosen.map(Shot::Part),
            Source::Window => over.and_then(|w| self.window_shot(&w)),
        };
        self.end_pick();
        if let Some(shot) = shot {
            self.take_screenshot_with(&shot, pointer);
        }
    }

    /// A window as a picture of its own content; nothing when it is kept out of captures.
    fn window_shot(&mut self, window: &Window) -> Option<Shot> {
        if crate::windows::hidden_from_capture(window) {
            self.say_no_screenshot("This window is kept out of screenshots.");
            return None;
        }
        let toplevel = window.toplevel()?;
        match self.foreign.identifier_of(toplevel.wl_surface()) {
            Some(ident) => Some(Shot::Window(ident)),
            None => {
                self.say_no_screenshot("This window cannot be pictured yet.");
                None
            }
        }
    }
}

/// An area's size in the screen's own pixels, as the label beside it says it.
pub fn in_pixels(size: Size<i32, Logical>, scale: f64) -> Size<i32, Logical> {
    Size::from(((f64::from(size.w) * scale).round() as i32, (f64::from(size.h) * scale).round() as i32))
}

/// The count after a second, or `None` when it is over: 3, 2, 1, then the picture.
pub fn after_second(left: u32) -> Option<u32> {
    (left > 1).then(|| left - 1)
}

/// One second of the count. The last one takes the picture: the chooser goes first, so it is not in it.
fn count_down(state: &mut State) -> TimeoutAction {
    let Some(pick) = state.pick.as_mut() else { return TimeoutAction::Drop };
    let Some(left) = pick.left else { return TimeoutAction::Drop };
    if let Some(next) = after_second(left) {
        pick.left = Some(next);
        pick.commit.increment();
        return TimeoutAction::ToDuration(SECOND);
    }
    // the timer is spent: the chooser must not try to remove it
    pick.timer = None;
    state.take_chosen();
    TimeoutAction::Drop
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn a_drag_in_any_direction_gives_the_same_rectangle() {
        let (a, b) = (Point::from((10.0, 20.0)), Point::from((110.0, 70.0)));
        assert_eq!(between(a, b), rect(10, 20, 100, 50));
        assert_eq!(between(b, a), rect(10, 20, 100, 50));
        assert_eq!(between(Point::from((9.9999, 20.0001)), Point::from((110.0001, 69.9999))), rect(10, 20, 100, 50));
    }

    #[test]
    fn a_press_takes_a_handle_near_it_or_the_area() {
        let r = rect(100, 100, 200, 100);
        let p = |x: f64, y: f64| Point::<f64, Logical>::from((x, y));
        assert_eq!(grab_at(r, p(100.0, 100.0)), Some(Handle::NW));
        assert_eq!(grab_at(r, p(300.0, 200.0)), Some(Handle::SE));
        assert_eq!(grab_at(r, p(200.0, 100.0)), Some(Handle::N));
        assert_eq!(grab_at(r, p(300.0, 150.0)), Some(Handle::E));
        assert_eq!(grab_at(r, p(200.0, 150.0)), Some(Handle::Move));
        assert_eq!(grab_at(r, p(90.0, 150.0)), None);
        assert_eq!(grab_at(r, p(99.0, 150.0)), Some(Handle::W), "a handle reaches a little outside");
        assert_eq!(grab_at(r, p(300.0, 101.0)), Some(Handle::NE), "the corner wins over the inside");
    }

    #[test]
    fn a_handle_resizes_and_never_goes_below_the_least_size_or_out_of_bounds() {
        let r = rect(100, 100, 200, 100);
        let screen = rect(0, 0, 1000, 800);
        assert_eq!(reshape(r, Handle::E, 50, 0, screen), rect(100, 100, 250, 100));
        assert_eq!(reshape(r, Handle::NW, -20, -10, screen), rect(80, 90, 220, 110));
        // dragged past the other side: stops LEAST short of it
        assert_eq!(reshape(r, Handle::W, 1000, 0, screen), rect(300 - LEAST, 100, LEAST, 100));
        assert_eq!(reshape(r, Handle::SE, -1000, -1000, screen), rect(100, 100, LEAST, LEAST));
        // the screen's edge stops it
        assert_eq!(reshape(r, Handle::E, 5000, 0, screen), rect(100, 100, 900, 100));
        assert_eq!(reshape(r, Handle::N, 0, -5000, screen), rect(100, 0, 200, 200));
    }

    #[test]
    fn a_move_keeps_the_size_and_stays_on_the_screen() {
        let r = rect(100, 100, 200, 100);
        let screen = rect(0, 0, 1000, 800);
        assert_eq!(reshape(r, Handle::Move, 30, -40, screen), rect(130, 60, 200, 100));
        assert_eq!(reshape(r, Handle::Move, -500, 900, screen), rect(0, 700, 200, 100));
        // bigger than the screen: it becomes the screen
        assert_eq!(reshape(rect(0, 0, 2000, 100), Handle::Move, 5, 0, screen), rect(0, 0, 1000, 100));
    }

    #[test]
    fn arrows_move_by_ten_or_one_and_shift_grows_the_side_they_point_at() {
        let r = rect(100, 100, 200, 100);
        let screen = rect(0, 0, 1000, 800);
        assert_eq!(arrow(r, Arrow::Right, false, false, screen), rect(110, 100, 200, 100));
        assert_eq!(arrow(r, Arrow::Up, false, true, screen), rect(100, 99, 200, 100));
        assert_eq!(arrow(r, Arrow::Left, true, false, screen), rect(90, 100, 210, 100));
        assert_eq!(arrow(r, Arrow::Down, true, true, screen), rect(100, 100, 200, 101));
    }

    #[test]
    fn the_toolbar_is_one_row_of_eight_boxes_at_the_top_centre() {
        let screen = rect(0, 0, 1280, 800);
        let all = toolbar(screen, Tools::Picture);
        let boxes = &all[..BUTTONS.len()];
        assert_eq!(all.iter().skip(BUTTONS.len()).map(|b| b.0).collect::<Vec<_>>(), [Button::Mode(false), Button::Mode(true)], "the switch is below");
        assert!(boxes.iter().all(|(_, r)| r.loc.y == TOP && r.size.h == BUTTON_H && inside(screen, Point::from((f64::from(r.loc.x), f64::from(r.loc.y))))));
        for pair in boxes.windows(2) {
            assert!(pair[0].1.loc.x + pair[0].1.size.w < pair[1].1.loc.x, "boxes must not touch");
        }
        let (first, last) = (boxes[0].1, boxes[boxes.len() - 1].1);
        assert_eq!(first.loc.x - screen.loc.x, screen.size.w - (last.loc.x + last.size.w - screen.loc.x), "centred");
        // a small screen still fits every box inside it
        let small = toolbar(rect(0, 0, 500, 300), Tools::Picture);
        assert!(small.iter().all(|(_, r)| r.loc.x >= 0 && r.loc.x + r.size.w <= 500));
    }

    #[test]
    fn sharing_has_two_buttons_of_its_own_and_none_of_the_pictures() {
        let screen = rect(0, 0, 1280, 800);
        let boxes = toolbar(screen, Tools::Share);
        assert_eq!(boxes.iter().map(|b| b.0).collect::<Vec<_>>(), [Button::Share, Button::Cancel]);
        let (first, last) = (boxes[0].1, boxes[1].1);
        assert_eq!(first.loc.x, screen.size.w - (last.loc.x + last.size.w), "centred");
        assert!(boxes.iter().all(|(b, r)| button_at(screen, Point::from((f64::from(r.loc.x + 1), f64::from(r.loc.y + 1))), Tools::Share) == Some(*b)));
        assert!(!BUTTONS.contains(&Button::Share));
    }

    #[test]
    fn the_size_is_said_in_pixels() {
        assert_eq!(in_pixels((400, 300).into(), 1.0), (400, 300).into());
        assert_eq!(in_pixels((400, 301).into(), 1.25), (500, 376).into());
    }

    #[test]
    fn the_count_goes_down_to_the_picture() {
        assert_eq!(after_second(10), Some(9));
        assert_eq!(after_second(2), Some(1));
        assert_eq!(after_second(1), None);
        assert_eq!(after_second(0), None);
    }

    #[test]
    fn a_click_on_a_button_finds_it_and_the_chosen_one_is_marked() {
        let screen = rect(0, 0, 1280, 800);
        let (b, r) = toolbar(screen, Tools::Picture)[7];
        assert_eq!(b, Button::Cancel);
        assert_eq!(button_at(screen, Point::from((f64::from(r.loc.x + 1), f64::from(r.loc.y + 1))), Tools::Picture), Some(Button::Cancel));
        assert_eq!(button_at(screen, Point::from((640.0, 400.0)), Tools::Picture), None);
        let mut pick = Pick::new(false);
        pick.delay = Delay::Three;
        assert!(chosen(Button::Delay(Delay::Three), &pick));
        assert!(!chosen(Button::Pointer, &pick));
        assert!(chosen(Button::Mode(false), &pick) && !chosen(Button::Mode(true), &pick));
        assert_eq!(Delay::Ten.secs(), 10);
    }

    #[test]
    fn a_recordings_toolbar_has_its_switches_and_record_in_the_second_row() {
        let screen = rect(0, 0, 1280, 800);
        let boxes = toolbar(screen, Tools::Video);
        assert_eq!(boxes.len(), VIDEO_BUTTONS.len() + 3);
        assert!(boxes.len() <= MOST_BUTTONS);
        assert_eq!(boxes.last().unwrap().0, Button::Record);
        // the switch does not move when it is used
        let switch = |tools| toolbar(screen, tools).into_iter().filter(|b| matches!(b.0, Button::Mode(_))).collect::<Vec<_>>();
        assert_eq!(switch(Tools::Picture), switch(Tools::Video));
        for (b, r) in &boxes {
            assert_eq!(button_at(screen, Point::from((f64::from(r.loc.x + 2), f64::from(r.loc.y + 2))), Tools::Video), Some(*b), "{b:?} is not under another");
            assert!(r.loc.x >= 0 && r.loc.x + r.size.w <= screen.size.w);
        }
        // a narrow screen still holds them
        assert!(toolbar(rect(0, 0, 800, 600), Tools::Video).iter().all(|(_, r)| r.loc.x >= 0 && r.loc.x + r.size.w <= 800 && r.size.w >= 70));
        let mut pick = Pick::new(false);
        pick.video = true;
        assert_eq!(pick.tools(), Tools::Video);
        assert!(pick.lit(Button::Sound) && !pick.lit(Button::Mic) && pick.lit(Button::Pointer) && !pick.lit(Button::Record));
        assert_eq!((pick.label(Button::Mic), pick.label(Button::Fps), pick.label(Button::Pointer)), ("Mic off", "30 fps", "Pointer on"));
        pick.area = Some(rect(0, 0, 100, 100));
        assert!(pick.lit(Button::Record));
        pick.source = Source::Window;
        assert!(!pick.lit(Button::Record), "a window is clicked, not recorded with the button");
    }

    #[test]
    fn the_shade_covers_everything_but_the_hole() {
        let area = rect(0, 0, 100, 80);
        let parts = around(area, Some(rect(10, 20, 30, 40)));
        let covered: i32 = parts.iter().map(|p| p.size.w * p.size.h).sum();
        assert_eq!(covered, 100 * 80 - 30 * 40);
        assert!(parts.iter().all(|p| p.intersection(rect(10, 20, 30, 40)).is_none_or(|i| i.size.w == 0 || i.size.h == 0)));
        assert_eq!(around(area, None)[0], area);
        // a choice on another screen leaves this one shaded all over
        assert_eq!(around(area, Some(rect(500, 0, 10, 10)))[0], area);
    }
}
