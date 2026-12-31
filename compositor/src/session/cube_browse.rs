//! The overview as a cube, when `[desktops] switch_style = "cube"`: every desktop is a side of a prism that stands back
//! from the screen, seen from a bit above. It is turned by dragging with the mouse or a finger, by the wheel or a
//! two-finger scroll, and by the arrow keys; dragging up and down tips it. A click or tap on the front side goes to that desktop, on another side turns to it, beside the prism
//! leaves. The geometry is in `cube.rs`, the drawing in `render/cube.rs`.

use std::time::{Duration, Instant};

use smithay::{
    reexports::calloop::timer::{TimeoutAction, Timer},
    utils::{Logical, Point, Rectangle},
};

use crate::{animation, cube, frame::OverviewKey, state::State};

/// A press that moved further than this turns the prism and clicks nothing.
const DRAG: f64 = 8.0;
/// A drag across this part of the screen turns one side on.
const ACROSS: f64 = 0.4;
/// Degrees the cube tips for a point dragged up or down.
const TIPPING: f64 = 0.15;
/// Scrolled this far (in the points of a two-finger scroll, or 15 a wheel notch) is one side on.
const SCROLL: f64 = 15.0;

#[derive(Debug, Clone, Copy)]
struct Press {
    at: Point<f64, Logical>,
    pos: f64,
    tip: f64,
    /// The width of the screen pressed on.
    width: f64,
    moved: bool,
    /// Where the hand was last: a finger lifts without saying where.
    last: Point<f64, Logical>,
}

#[derive(Debug, Clone)]
pub struct Browse {
    pub count: usize,
    /// The desktop whose windows are in the tray.
    pub tray: usize,
    glide_from: f64,
    glide_to: f64,
    glide_since: Instant,
    opened: Instant,
    /// Going to this desktop: the prism comes forward until the side fills the screen.
    leaving: Option<(Instant, usize)>,
    press: Option<Press>,
    scrolled: f64,
    /// Degrees tipped by hand, on top of `cube::TILT`.
    tip: f64,
}

fn ease(t: f64) -> f64 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

fn length() -> Duration {
    animation::duration() * cube::LONGER
}

impl Browse {
    pub fn new(desktop: usize, count: usize) -> Self {
        let now = Instant::now();
        let at = desktop as f64;
        Self { count, tray: desktop, glide_from: at, glide_to: at, glide_since: now, opened: now, leaving: None, press: None, scrolled: 0.0, tip: 0.0 }
    }

    fn part(since: Instant) -> f64 {
        let length = length();
        if length.is_zero() { 1.0 } else { since.elapsed().as_secs_f64() / length.as_secs_f64() }
    }

    /// Where the prism is turned to, in desktops.
    pub fn pos(&self) -> f64 {
        self.glide_from + (self.glide_to - self.glide_from) * ease(Self::part(self.glide_since))
    }

    /// How far away it stands now: 1 is a side filling the screen.
    pub fn zoom(&self) -> f64 {
        let out = match self.leaving {
            Some((since, _)) => 1.0 - ease(Self::part(since)),
            None => ease(Self::part(self.opened)),
        };
        1.0 + (cube::AWAY - 1.0) * out
    }

    /// Coming forward to a desktop.
    pub fn going(&self) -> bool {
        self.leaving.is_some()
    }

    /// Whether it must be drawn again and again.
    pub fn moving(&self) -> bool {
        self.leaving.is_some() || self.press.is_some() || Self::part(self.opened) < 1.0 || Self::part(self.glide_since) < 1.0
    }

    /// The desktop the prism is turned, or turning, to.
    pub fn front(&self) -> usize {
        cube::front(self.glide_to, self.count)
    }

    fn turn_to(&mut self, to: f64) {
        self.glide_from = self.pos();
        self.glide_to = to;
        self.glide_since = Instant::now();
    }

    fn step(&mut self, by: f64) {
        self.turn_to(self.glide_to.round() + by);
    }
}

impl State {
    fn browse(&mut self) -> Option<&mut Browse> {
        self.overview.as_mut().and_then(|o| o.cube.as_mut())
    }

    pub fn browsing_cube(&self) -> bool {
        self.overview.as_ref().is_some_and(|o| o.cube.is_some())
    }

    /// How the cube is looked at on the screen of `area`.
    pub fn cube_camera(&self, area: Rectangle<i32, Logical>) -> cube::Camera {
        let (zoom, tip) = self.overview.as_ref().and_then(|o| o.cube.as_ref()).map_or((1.0, 0.0), |b| (b.zoom(), b.tip));
        cube::camera(zoom, tip, self.cube_panel_share(area))
    }

    /// The screen under `at`: the point from -1 to 1 across and down it, and its area.
    fn on_screen(&self, at: Point<f64, Logical>) -> Option<((f64, f64), Rectangle<i32, Logical>)> {
        let whole = self.space.outputs().filter_map(|o| self.space.output_geometry(o)).find(|a| a.to_f64().contains(at))?;
        let area = whole.to_f64();
        let p = ((at.x - area.loc.x) / area.size.w * 2.0 - 1.0, (at.y - area.loc.y) / area.size.h * 2.0 - 1.0);
        Some((p, whole))
    }

    /// Goes to `desktop`: the prism turns it to the front and comes forward, and `cube_browse_round` ends it.
    fn cube_go(&mut self, desktop: usize) {
        let Some(browse) = self.browse().filter(|b| b.leaving.is_none()) else { return };
        let to = cube::nearest(browse.pos(), desktop, browse.count);
        browse.turn_to(to);
        browse.press = None;
        browse.leaving = Some((Instant::now(), desktop));
        eprintln!("overview: cube goes to desktop {desktop}");
        // a timer brings the round that ends it, should nothing else wake the session
        if let Err(e) = self.handle.insert_source(Timer::from_duration(length()), |_, _, _| TimeoutAction::Drop) {
            eprintln!("zohara-session: no timer to leave the cube: {e}");
        }
    }

    /// A desktop picked in the strip: the cube turns to it, and picked again it goes there.
    pub fn cube_tap(&mut self, desktop: usize) {
        let Some(browse) = self.browse().filter(|b| b.leaving.is_none()) else { return };
        if desktop == browse.front() {
            self.cube_go(desktop);
        } else {
            let pos = browse.pos();
            browse.turn_to(cube::nearest(pos, desktop, browse.count));
            eprintln!("overview: cube turned to desktop {desktop}");
        }
    }

    /// Leaves to the desktop that was shown when it was opened.
    pub fn cube_leave(&mut self) {
        let here = self.desktop;
        self.cube_go(here);
    }

    /// Every round: the cube that came forward is gone, and its desktop is shown as it stands (no second turn).
    pub fn cube_browse_round(&mut self) {
        let count = self.layout.count();
        if let Some(browse) = self.browse().filter(|b| b.count != count) {
            browse.count = count;
            let front = browse.glide_to.rem_euclid(count as f64).round();
            browse.glide_from = front;
            browse.glide_to = front;
        }
        let Some((since, desktop)) = self.browse().and_then(|b| b.leaving) else { return };
        if since.elapsed() < length() {
            return;
        }
        self.close_overview();
        if desktop != self.desktop {
            self.switch_desktop(desktop);
            self.cube = None;
            self.sliding.clear();
            self.leaving.retain(|l| l.sideways.is_none());
        }
    }

    pub fn cube_key(&mut self, key: OverviewKey) {
        let Some(browse) = self.browse().filter(|b| b.leaving.is_none()) else { return };
        match key {
            OverviewKey::Left | OverviewKey::Previous => browse.step(-1.0),
            OverviewKey::Right | OverviewKey::Next => browse.step(1.0),
            OverviewKey::Cancel => self.cube_leave(),
            OverviewKey::Choose => {
                let desktop = cube::front(browse.glide_to, browse.count);
                self.cube_go(desktop);
            }
            _ => return,
        }
        eprintln!("overview: cube key");
    }

    pub fn cube_press(&mut self, at: Point<f64, Logical>) {
        let Some((_, area)) = self.on_screen(at) else { return };
        let width = f64::from(area.size.w);
        let Some(browse) = self.browse().filter(|b| b.leaving.is_none()) else { return };
        let pos = browse.pos();
        browse.turn_to(pos);
        browse.press = Some(Press { at, pos, tip: browse.tip, width, moved: false, last: at });
    }

    pub fn cube_motion(&mut self, at: Point<f64, Logical>) {
        let Some(browse) = self.browse() else { return };
        let Some(press) = browse.press.as_mut() else { return };
        press.last = at;
        press.moved |= (at.x - press.at.x).hypot(at.y - press.at.y) > DRAG;
        if press.moved {
            // the prism follows the hand at once
            let to = press.pos - (at.x - press.at.x) / (press.width * ACROSS);
            browse.glide_from = to;
            browse.glide_to = to;
            browse.tip = (press.tip + (at.y - press.at.y) * TIPPING).clamp(cube::TIP.0, cube::TIP.1);
        }
    }

    /// A finger is lifted from the cube.
    pub fn cube_lift(&mut self) {
        let Some(at) = self.browse().and_then(|b| b.press).map(|p| p.last) else { return };
        self.cube_release(at);
    }

    pub fn cube_release(&mut self, at: Point<f64, Logical>) {
        let under = self.on_screen(at).map(|(p, area)| (p, self.cube_camera(area)));
        let Some(browse) = self.browse() else { return };
        let Some(press) = browse.press.take() else { return };
        if press.moved {
            let to = browse.glide_to.round();
            browse.turn_to(to);
            eprintln!("overview: cube turned to desktop {}", cube::front(to, browse.count));
            if browse.tip != press.tip {
                eprintln!("overview: cube tipped to {:.0} degrees", cube::TILT + browse.tip);
            }
            return;
        }
        let Some((p, camera)) = under else { return };
        let (pos, count) = (browse.pos(), browse.count);
        match cube::hit(p, pos, count, camera) {
            Some(desktop) if desktop == cube::front(pos, count) => self.cube_go(desktop),
            Some(desktop) => {
                browse.turn_to(cube::nearest(pos, desktop, count));
                eprintln!("overview: cube turned to desktop {desktop}");
            }
            None => self.cube_leave(),
        }
    }

    /// The wheel or two fingers: down and right bring the next desktop.
    pub fn cube_scroll(&mut self, amount: f64) {
        let Some(browse) = self.browse().filter(|b| b.leaving.is_none()) else { return };
        browse.scrolled += amount;
        while browse.scrolled.abs() >= SCROLL {
            let way = browse.scrolled.signum();
            browse.scrolled -= way * SCROLL;
            browse.step(way);
        }
    }
}
