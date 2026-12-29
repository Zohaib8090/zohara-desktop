//! Gestures in the compositor: who a touchpad swipe belongs to, the desktops and the overview following the fingers, and
//! the swipes in from the edges of a touchscreen. What a movement means is decided in `gestures`.
//!
//! A swipe is ours or the program's from its first event to its last. Pinches, holds and swipes of other than three or
//! four fingers are always the program's. A touch that starts at an outer edge is held back until it is clear what it is,
//! so the program sees either the whole touch or none of it.

use std::time::Duration;

use smithay::{
    backend::input::{InputTime, TouchSlot},
    desktop::Window,
    input::touch::MotionEvent,
    reexports::calloop::timer::{TimeoutAction, Timer},
    utils::{Logical, Point, Rectangle},
};

use crate::{
    animation,
    config::Action,
    gestures::{self, Bind, Direction, Edge, EdgeSays, Settle, Swipes, Track},
    state::State,
    windows,
};

/// The desktops held by the fingers.
#[derive(Debug, Clone, Copy)]
pub struct Drag {
    /// How far the desktop shown is off its place, in screen widths; positive to the right.
    pub share: f64,
    /// The desktop that comes in beside it; none past the first and the last.
    beside: Option<usize>,
}

/// Which two desktops the cube shows and how far it has turned.
#[derive(Debug, Clone, Copy)]
pub struct CubeView {
    pub from: usize,
    pub to: usize,
    pub right: bool,
    pub progress: f64,
}

/// What a swipe of ours is doing.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Doing {
    /// No direction yet.
    Deciding,
    /// The desktops follow the fingers, on a screen this wide.
    Sliding(f64),
    /// The overview follows the fingers, opening or closing.
    Overview { opening: bool },
    /// Something that happens when the fingers lift.
    Waiting,
    /// Ended early (a key, a click, a lock): the rest of it goes nowhere.
    Ended,
}

/// What the gesture started on. When it is no longer so, the gesture ends.
#[derive(Debug, Clone, PartialEq)]
struct World {
    desktop: usize,
    count: usize,
    screens: Vec<Rectangle<i32, Logical>>,
    locked: bool,
}

struct Swipe {
    /// The touchpad it is made on.
    device: String,
    bound: Swipes,
    track: Track,
    doing: Doing,
    world: World,
}

pub struct EdgeTouch {
    id: u64,
    slot: TouchSlot,
    /// The edges it may be a swipe from (two in a corner), each with what it does.
    edges: Vec<(Edge, Bind)>,
    start: Point<f64, Logical>,
    at: Point<f64, Logical>,
    time: InputTime,
    /// Decided to be ours: the rest of the finger goes nowhere.
    ours: bool,
}

impl EdgeTouch {
    fn sides(&self) -> Vec<Edge> {
        self.edges.iter().map(|(edge, _)| *edge).collect()
    }
}

#[derive(Default)]
pub struct Hands {
    swipe: Option<Swipe>,
    /// Other touchpads whose swipes go nowhere, to their end: no program gets a part of one.
    ignored: Vec<String>,
    pub edge: Option<EdgeTouch>,
    edges_seen: u64,
    pub drag: Option<Drag>,
    /// The share a slide that follows a swipe starts from (`switch_desktop_towards` takes it).
    pub slide_start: f64,
}

/// The desktop before or after `desktop`, not going round.
fn next_to(desktop: usize, previous: bool, count: usize) -> Option<usize> {
    if previous { desktop.checked_sub(1) } else { (desktop + 1 < count).then_some(desktop + 1) }
}

impl State {
    fn world(&self) -> World {
        let screens = self.space.outputs().filter_map(|o| self.space.output_geometry(o)).collect();
        World { desktop: self.desktop, count: self.layout.count(), screens, locked: self.lock.locked }
    }

    /// Whether a gesture may be ours now: not over the lock, a menu, a drag, a panel of ours or a program that asked for
    /// every shortcut.
    fn gestures_free(&self) -> bool {
        let grabbed = self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) || self.seat.get_touch().is_some_and(|t| t.is_grabbed());
        let panel = self.choosing() || self.close_pick || self.switcher.is_some() || self.displays.is_some() || self.layouts.is_some() || self.key_move.is_some();
        let menu = self.window_menu.is_some() || self.desktop_menu.open.is_some() || self.popup_grab.is_some();
        !(self.lock.locked || grabbed || panel || menu || self.buttons_down > 0 || self.shortcuts_inhibited())
    }

    /// The fingers came down. True when the swipe is ours and no program is to hear of it.
    pub fn swipe_begin(&mut self, device: String, fingers: u32) -> bool {
        self.gesture.ignored.retain(|d| *d != device);
        if let Some(other) = self.gesture.swipe.as_ref().filter(|s| s.device != device) {
            // a second touchpad while a swipe is in hand: all of its own goes nowhere
            if other.doing != Doing::Ended {
                self.gesture.ignored.push(device);
                return true;
            }
            self.gesture.ignored.push(other.device.clone());
        }
        // one that never ended (the console was switched away) is dropped first
        self.break_swipe();
        self.gesture.swipe = None;
        let Some(bound) = self.config.gestures.swipes(fingers).filter(|_| self.gestures_free()) else { return false };
        eprintln!("gesture: swipe of {fingers} fingers");
        self.gesture.swipe = Some(Swipe { device, bound, track: Track::default(), doing: Doing::Deciding, world: self.world() });
        true
    }

    /// The fingers moved. True when the swipe is ours.
    pub fn swipe_update(&mut self, device: &str, time: u32, dx: f64, dy: f64) -> bool {
        if self.gesture.ignored.iter().any(|d| d == device) {
            return true;
        }
        let Some(mut swipe) = self.gesture.swipe.take_if(|s| s.device == device) else { return false };
        if swipe.doing != Doing::Ended {
            swipe.track.add(time, dx, dy);
            if swipe.doing == Doing::Deciding {
                if let Some(way) = swipe.track.first {
                    // a menu or a drag may have begun since the fingers came down
                    swipe.doing = if self.gestures_free() { self.swipe_way(&swipe.bound, way) } else { Doing::Ended };
                    // sliding and holding changed what is on screen: that is the world from now on
                    swipe.world = self.world();
                }
            }
            self.swipe_follow(&swipe);
        }
        self.gesture.swipe = Some(swipe);
        true
    }

    /// What a swipe that goes `way` will do.
    fn swipe_way(&mut self, bound: &Swipes, way: Direction) -> Doing {
        let follow = self.animations_on() && !animation::duration().is_zero();
        let overview_up = bound.up == Bind::Run(Action::Overview);
        match way {
            Direction::Left | Direction::Right if bound.left_right == Bind::Desktops && follow && self.overview.is_none() => {
                let Some(width) = self.slide_width() else { return Doing::Waiting };
                // a slide under way ends where it was going
                self.sliding.clear();
                self.leaving.retain(|l| l.sideways.is_none());
                self.close_snap_assist();
                Doing::Sliding(width)
            }
            Direction::Up if overview_up && follow && self.overview.is_none() => {
                self.open_overview();
                if self.overview_hold(0.0) { Doing::Overview { opening: true } } else { Doing::Ended }
            }
            Direction::Down if overview_up && follow && self.overview.is_some() => {
                if self.overview_hold(1.0) { Doing::Overview { opening: false } } else { Doing::Ended }
            }
            _ => Doing::Waiting,
        }
    }

    /// The width of the screen under the pointer, else of the first one.
    fn slide_width(&self) -> Option<f64> {
        let screens = self.world().screens;
        let under = screens.iter().find(|s| s.to_f64().contains(self.pointer_location));
        under.or_else(|| screens.first()).map(|s| f64::from(s.size.w)).filter(|w| *w > 0.0)
    }

    /// The offset of the desktops for this much finger movement, and whether this is the first and the last desktop.
    fn slide_offset(&self, track: &Track) -> (f64, bool, bool) {
        let offset = gestures::slide_offset(track.dx, self.config.gestures.natural);
        (offset, self.desktop == 0, self.desktop + 1 >= self.layout.count())
    }

    fn swipe_follow(&mut self, swipe: &Swipe) {
        match swipe.doing {
            Doing::Sliding(width) => {
                let (offset, first, last) = self.slide_offset(&swipe.track);
                let share = (gestures::resist(offset, first, last) / width).clamp(-1.0, 1.0);
                let beside = next_to(self.desktop, share > 0.0, self.layout.count()).filter(|_| share != 0.0);
                self.gesture.drag = Some(Drag { share, beside });
            }
            Doing::Overview { opening } => {
                let gone = if opening { -swipe.track.dy } else { gestures::OVERVIEW_TRAVEL - swipe.track.dy };
                self.overview_hold(gone / gestures::OVERVIEW_TRAVEL);
            }
            _ => {}
        }
    }

    /// The fingers lifted. True when the swipe was ours.
    pub fn swipe_end(&mut self, device: &str, time: u32, cancelled: bool) -> bool {
        if let Some(i) = self.gesture.ignored.iter().position(|d| d == device) {
            self.gesture.ignored.remove(i);
            return true;
        }
        let Some(mut swipe) = self.gesture.swipe.take_if(|s| s.device == device) else { return false };
        let (speed_x, speed_y) = swipe.track.speed(time);
        match swipe.doing {
            Doing::Sliding(width) => {
                let (offset, first, last) = self.slide_offset(&swipe.track);
                let speed = gestures::slide_offset(speed_x, self.config.gestures.natural);
                let settle = if cancelled { Settle::Stay } else { gestures::settle(offset, speed, width, first, last) };
                self.slide_to(settle);
            }
            Doing::Overview { opening } => {
                let gone = if opening { -swipe.track.dy } else { gestures::OVERVIEW_TRAVEL - swipe.track.dy };
                let share = (gone / gestures::OVERVIEW_TRAVEL).clamp(0.0, 1.0);
                let flick_up = -speed_y > gestures::SLIDE_SPEED;
                let flick_down = speed_y > gestures::SLIDE_SPEED;
                let open = if cancelled { !opening } else { flick_up || (share > 0.5 && !flick_down) };
                eprintln!("gesture: overview {}", if open { "open" } else { "closed" });
                self.overview_let_go(open);
            }
            Doing::Waiting if !cancelled => self.swipe_act(&swipe, speed_x),
            _ => {}
        }
        true
    }

    /// The desktops go on to the next one from where the fingers left them, or back.
    fn slide_to(&mut self, settle: Settle) {
        let drag = self.gesture.drag.take();
        let to = match settle {
            Settle::Previous => next_to(self.desktop, true, self.layout.count()),
            Settle::Next => next_to(self.desktop, false, self.layout.count()),
            Settle::Stay => None,
        };
        match to {
            Some(to) => {
                eprintln!("gesture: desktop {to}");
                self.gesture.slide_start = drag.map_or(0.0, |d| d.share);
                self.switch_desktop_towards(to, Some(settle == Settle::Next));
                self.gesture.slide_start = 0.0;
            }
            None => {
                if let Some(drag) = drag {
                    self.spring_back(drag);
                }
            }
        }
    }

    /// Both desktops slide back to where they were.
    fn spring_back(&mut self, drag: Drag) {
        eprintln!("gesture: spring back");
        if !self.animations_on() || drag.share == 0.0 {
            return;
        }
        let since = std::time::Instant::now();
        if self.cubes() {
            // the face that was coming turns away again
            self.cube = Some(crate::cube::Turn { from: drag.beside.unwrap_or(usize::MAX), right: drag.share > 0.0, since, start: 1.0 - drag.share.abs().min(1.0) });
            return;
        }
        let points = |width: i32, share: f64| (f64::from(width) * share).round() as i32;
        for window in self.space.elements().filter(|w| !windows::is_sticky(w) && !windows::is_still(w)) {
            let Some(screen) = self.screen_of(window) else { continue };
            self.sliding.push((window.clone(), animation::Sideways { from: points(screen.size.w, drag.share), to: 0, screen, since }));
        }
        let side = drag.share.signum();
        for (window, at) in self.on_desktop(drag.beside) {
            let Some(screen) = self.screen_of(&window) else { continue };
            let (from, to) = (points(screen.size.w, drag.share - side), points(screen.size.w, -side));
            let sideways = Some(animation::Sideways { from, to, screen, since });
            self.leaving.push(animation::Leaving { window, at, since, sideways });
        }
    }

    /// The windows of a desktop that is not shown, the front one first, with their places.
    fn on_desktop(&self, desktop: Option<usize>) -> Vec<(Window, Point<i32, Logical>)> {
        let Some(desktop) = desktop else { return Vec::new() };
        let there = self.parked.iter().rev().filter(|w| windows::desktop_of(w) == desktop && !windows::is_still(w));
        there.map(|w| (w.clone(), self.place_of(w))).collect()
    }

    pub fn cubes(&self) -> bool {
        self.config.desktops.switch_style == crate::config::SwitchStyle::Cube && self.animations_on()
    }

    /// The cube to draw now: under the fingers of a swipe, or turning by itself.
    pub fn cube_view(&self) -> Option<CubeView> {
        if !self.cubes() || self.lock.locked {
            return None;
        }
        if let Some(drag) = self.gesture.drag.filter(|d| d.share != 0.0) {
            // the desktop pushed to the left lets the next one in from the right
            return Some(CubeView { from: self.desktop, to: drag.beside.unwrap_or(usize::MAX), right: drag.share < 0.0, progress: drag.share.abs().min(1.0) });
        }
        let turn = self.cube?;
        let progress = turn.progress(crate::animation::duration())?;
        Some(CubeView { from: turn.from, to: self.desktop, right: turn.right, progress })
    }

    /// The windows of a desktop on the screen `area`, shown or not, the front one first, with their places. A desktop past
    /// the last one has none.
    pub fn windows_on_face(&self, desktop: usize, area: Rectangle<i32, Logical>) -> Vec<(Window, Point<i32, Logical>)> {
        let mut there: Vec<(Window, Point<i32, Logical>)> = if desktop == self.desktop {
            self.space.elements().rev().filter_map(|w| self.space.element_location(w).map(|at| (w.clone(), at))).collect()
        } else {
            self.on_desktop(Some(desktop))
        };
        there.retain(|(w, _)| self.screen_of(w) == Some(area));
        there
    }

    /// For the drawing: the windows of the desktop beside that belong on the screen `area`, and how far to the side.
    pub fn dragged_in(&self, area: Rectangle<i32, Logical>) -> Vec<(Window, Point<i32, Logical>, i32)> {
        let Some(drag) = self.gesture.drag.filter(|_| !self.lock.locked && !self.cubes()) else { return Vec::new() };
        let across = (f64::from(area.size.w) * (drag.share - drag.share.signum())).round() as i32;
        let here = self.on_desktop(drag.beside).into_iter().filter(|(w, _)| self.screen_of(w) == Some(area));
        here.map(|(w, at)| (w, at, across)).collect()
    }

    /// A swipe that was not followed: its action happens now, if the fingers went far or fast enough.
    fn swipe_act(&mut self, swipe: &Swipe, speed: f64) {
        let Some(way) = swipe.track.first else { return };
        let (dx, dy) = (swipe.track.dx, swipe.track.dy);
        let bind = match way {
            Direction::Left | Direction::Right => swipe.bound.left_right,
            Direction::Up => swipe.bound.up,
            // down closes an open overview before it does anything else
            Direction::Down if self.overview.is_some() && swipe.bound.up == Bind::Run(Action::Overview) => {
                if dy >= gestures::ACT_MIN {
                    self.leave_overview();
                }
                return;
            }
            Direction::Down => swipe.bound.down,
        };
        let far = match way {
            Direction::Left => -dx,
            Direction::Right => dx,
            Direction::Up => -dy,
            Direction::Down => dy,
        };
        match bind {
            Bind::Desktops => {
                let (offset, first, last) = self.slide_offset(&swipe.track);
                let speed = gestures::slide_offset(speed, self.config.gestures.natural);
                // without a slide to follow, a shorter swipe is enough
                let settle = gestures::settle(offset, speed, 2.0 * gestures::ACT_MIN, first, last);
                if settle != Settle::Stay {
                    self.close_overview();
                    self.slide_to(settle);
                }
            }
            // up again over an open overview leaves it open
            Bind::Run(Action::Overview) if way == Direction::Up && self.overview.is_some() => {}
            Bind::Run(action) if far >= gestures::ACT_MIN => self.gesture_run(action),
            _ => {}
        }
    }

    /// Does what a shortcut for `action` would do.
    fn gesture_run(&mut self, action: Action) {
        if self.lock.locked {
            return;
        }
        if action != Action::Overview && action != Action::Screenshot && action.media().is_none() {
            self.close_overview();
        }
        self.end_key_move(true);
        self.close_window_menu();
        self.close_snap_assist();
        self.act(action);
    }

    /// Ends a swipe of ours early and puts things back: the desktops spring back and a half-opened overview closes. The
    /// rest of the swipe goes nowhere.
    pub fn break_swipe(&mut self) {
        let Some(swipe) = self.gesture.swipe.as_mut() else { return };
        let doing = std::mem::replace(&mut swipe.doing, Doing::Ended);
        match doing {
            Doing::Sliding(_) => {
                if let Some(drag) = self.gesture.drag.take() {
                    self.spring_back(drag);
                }
            }
            Doing::Overview { opening: true } => {
                self.close_overview();
            }
            Doing::Overview { opening: false } => self.overview_let_go(true),
            _ => {}
        }
    }

    /// An input device went: nothing more of its swipe will come.
    pub fn forget_gesture_device(&mut self, device: &str) {
        self.gesture.ignored.retain(|d| d != device);
        self.gesture.swipe.take_if(|s| s.device == device);
    }

    /// Whether the desktops are off their places under the fingers.
    pub fn desktops_held(&self) -> bool {
        self.gesture.drag.is_some_and(|d| d.share != 0.0)
    }

    /// Lock, console switch: everything of a gesture goes at once, without a movement.
    pub fn drop_gesture(&mut self) {
        self.gesture.drag = None;
        if let Some(swipe) = self.gesture.swipe.as_mut() {
            // an overview left half open would have no one to let it go
            if matches!(std::mem::replace(&mut swipe.doing, Doing::Ended), Doing::Overview { .. }) {
                self.close_overview();
            }
        }
        if let Some(edge) = self.gesture.edge.as_mut() {
            edge.ours = true;
        }
    }

    /// Called every round: a swipe ends when the lock, the desktop, their number or the screens changed under it, or a
    /// drag or a menu began.
    pub fn check_gesture(&mut self) {
        let Some(swipe) = self.gesture.swipe.as_ref().filter(|s| !matches!(s.doing, Doing::Ended | Doing::Deciding)) else { return };
        // something else closed the overview that the fingers held
        let lost = matches!(swipe.doing, Doing::Overview { .. }) && self.overview.is_none();
        if swipe.world != self.world() || lost {
            self.gesture.drag = None;
            self.break_swipe();
        } else if self.buttons_down > 0 || self.popup_grab.is_some() || self.window_menu.is_some() {
            self.break_swipe();
        }
    }

    /// A finger put down. True when it is held back: it started at an outer edge that does something.
    pub fn edge_touch_down(&mut self, slot: TouchSlot, at: Point<f64, Logical>, time: InputTime) -> bool {
        // the same finger down again: the last one was never lifted (its screen went)
        if self.gesture.edge.as_ref().is_some_and(|e| e.slot == slot) {
            self.gesture.edge = None;
        }
        // a second finger means this was no swipe: the first one goes to its program before the second
        if self.gesture.edge.as_ref().is_some_and(|e| !e.ours) {
            self.edge_release();
            return false;
        }
        if self.gesture.edge.is_some() || !self.fingers.is_empty() || !self.gestures_free() {
            return false;
        }
        let screens = self.world().screens;
        let Some(&screen) = screens.iter().find(|s| s.to_f64().contains(at)) else { return false };
        let full = self.space.outputs().any(|o| self.space.output_geometry(o) == Some(screen) && self.fullscreen_on(o).is_some());
        let edges: Vec<(Edge, Bind)> = gestures::edges_at(at, screen)
            .into_iter()
            .filter(|&edge| gestures::outer_edge(edge, at, screen, &screens))
            .map(|edge| (edge, self.config.gestures.edge(edge)))
            .filter(|(_, bind)| *bind != Bind::Nothing)
            .collect();
        if edges.is_empty() || full {
            return false;
        }
        self.gesture.edges_seen += 1;
        let id = self.gesture.edges_seen;
        let mut rested = false;
        let wait = Timer::from_duration(Duration::from_millis(gestures::EDGE_REST_MS));
        let timer = self.handle.insert_source(wait, move |_, _, state| {
            let Some(held) = state.gesture.edge.as_ref().filter(|e| e.id == id && !e.ours) else { return TimeoutAction::Drop };
            // a finger that has set off inwards is given longer to get there
            let by = held.at - held.start;
            if !rested && gestures::edge_under_way(&held.sides(), by.x, by.y) {
                rested = true;
                return TimeoutAction::ToDuration(Duration::from_millis(gestures::EDGE_WAIT_MS - gestures::EDGE_REST_MS));
            }
            state.edge_release();
            TimeoutAction::Drop
        });
        // without the timer a resting finger would never reach the program
        if timer.is_err() {
            return false;
        }
        self.gesture.edge = Some(EdgeTouch { id, slot, edges, start: at, at, time, ours: false });
        true
    }

    /// The finger held back turns out to be the program's: it gets it from where it started.
    fn edge_release(&mut self) {
        let Some(held) = self.gesture.edge.take() else { return };
        if self.lock.locked {
            return;
        }
        eprintln!("gesture: edge touch given to the program");
        self.touch_down(held.slot, held.start, held.time);
        if held.at != held.start {
            self.edge_moved(held.slot, held.at, held.time);
        }
    }

    /// The movement of a released finger, as `TouchMotion` sends it.
    fn edge_moved(&mut self, slot: TouchSlot, location: Point<f64, Logical>, time: InputTime) {
        let under = self.surface_under(location);
        let touch = self.seat.get_touch().unwrap();
        if let Some(finger) = self.fingers.iter_mut().find(|(s, _)| *s == slot) {
            finger.1 = location;
        }
        touch.motion(self, under, &MotionEvent { slot, location, time });
        touch.frame(self);
        self.frame_motion(Some(slot), location);
        self.window_menu_motion(location);
    }

    /// True when the movement is not for the usual path: the finger is held back or ours.
    pub fn edge_touch_motion(&mut self, slot: TouchSlot, at: Point<f64, Logical>, time: InputTime) -> bool {
        let Some(held) = self.gesture.edge.as_mut().filter(|e| e.slot == slot) else { return false };
        if held.ours {
            return true;
        }
        held.at = at;
        held.time = time;
        let by = at - held.start;
        match gestures::edge_says(&held.sides(), by.x, by.y) {
            EdgeSays::Wait => {}
            EdgeSays::Programs => self.edge_release(),
            EdgeSays::Ours(edge) => {
                held.ours = true;
                if let Some(&(_, Bind::Run(action))) = held.edges.iter().find(|(e, _)| *e == edge) {
                    eprintln!("gesture: edge {edge:?}");
                    self.gesture_run(action);
                }
            }
        }
        true
    }

    /// True when the lifted finger was ours. One still held back is a tap: the program gets it whole.
    pub fn edge_touch_up(&mut self, slot: TouchSlot) -> bool {
        let Some(held) = self.gesture.edge.as_ref().filter(|e| e.slot == slot) else { return false };
        if held.ours {
            self.gesture.edge = None;
            return true;
        }
        self.edge_release();
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktops_beside_do_not_go_round() {
        assert_eq!(next_to(0, true, 4), None);
        assert_eq!(next_to(3, false, 4), None);
        assert_eq!(next_to(1, true, 4), Some(0));
        assert_eq!(next_to(1, false, 4), Some(2));
        assert_eq!(next_to(0, false, 1), None);
    }
}
