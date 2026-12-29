//! Short movements that show where something came from or went: a new window or menu fades in and rises into place,
//! a minimised window fades out towards the bar. Only the drawing moves: programs and clicks see the final place at once.

use std::{
    cell::Cell,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use crate::windows;
use smithay::{
    backend::renderer::{element::Id, gles::GlesTexture, utils::with_renderer_surface_state},
    desktop::Window,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Buffer as BufferCoords, Logical, Point, Rectangle, Transform},
};

use crate::state::State;

/// How long one takes, unless `ZOHARA_ANIMATION_MS` says otherwise (used by tests to catch one in the middle).
const USUAL_MS: u64 = 150;
/// How far a window travels while it appears or leaves, in points.
const RISE: f64 = 14.0;
const SINK: f64 = 40.0;

/// The way a window comes or goes: `[appearance]` `open_animation`, `close_animation` and `minimise_animation`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Way {
    /// From below, and down again.
    #[default]
    Rise,
    /// From above, and up again.
    Drop,
    FromLeft,
    FromRight,
    /// Where it is.
    Fade,
    /// At once.
    None,
    /// To its button on the taskbar and back from there; minimising only, and the usual for it.
    ToButton,
}

impl Way {
    /// Where a window `far` points off its place stands: across and down.
    fn off(self, far: f64) -> (i32, i32) {
        let far = far.round() as i32;
        match self {
            Way::Rise => (0, far),
            Way::Drop => (0, -far),
            // sideways the same distance is seen less than up and down
            Way::FromLeft => (-far * SIDE, 0),
            Way::FromRight => (far * SIDE, 0),
            Way::Fade | Way::None => (0, 0),
            // the taskbar has not said where the button is
            Way::ToButton => (0, far),
        }
    }
}

const SIDE: i32 = 3;

/// The ways of opening, closing and minimising.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ways {
    pub open: Way,
    pub close: Way,
    pub minimise: Way,
}

static WAYS: Mutex<Ways> = Mutex::new(Ways { open: Way::Rise, close: Way::Rise, minimise: Way::ToButton });

pub fn set_ways(ways: Ways) {
    *WAYS.lock().unwrap_or_else(|e| e.into_inner()) = ways;
}

fn ways() -> Ways {
    *WAYS.lock().unwrap_or_else(|e| e.into_inner())
}

/// `[appearance] animation_speed`, as the bits of the number.
static SPEED: AtomicU64 = AtomicU64::new(1.0_f64.to_bits());

/// How many times faster than usual things move from now on; None is 1.
pub fn set_speed(speed: Option<f64>) {
    SPEED.store(speed.unwrap_or(1.0).to_bits(), Ordering::Relaxed);
}

pub fn duration() -> Duration {
    let set = std::env::var("ZOHARA_ANIMATION_MS").ok().and_then(|v| v.parse().ok());
    duration_of(set.unwrap_or(USUAL_MS), f64::from_bits(SPEED.load(Ordering::Relaxed)))
}

/// `base` milliseconds at `speed`, at most ten seconds. A speed that is no number above nothing counts as 1.
fn duration_of(base: u64, speed: f64) -> Duration {
    let speed = if speed.is_finite() && speed > 0.0 { speed } else { 1.0 };
    Duration::from_millis((base as f64 / speed).round().min(10_000.0) as u64)
}

/// Fast at first and settling at the end. `t` is the part of the time gone, 0 to 1.
pub fn ease(t: f64) -> f64 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// How something looks at one moment: how solid, and how far below its place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub alpha: f32,
    pub down: i32,
    /// Sideways, in points, for a window sliding in or out with the desktop.
    pub across: i32,
}

impl Look {
    pub const RESTING: Look = Look { alpha: 1.0, down: 0, across: 0 };

    fn arriving(t: f64, way: Way) -> Look {
        let p = ease(t);
        let (across, down) = way.off((1.0 - p) * RISE);
        Look { alpha: p as f32, down, across }
    }

    /// A closed window settles a little, as far as a new one rises.
    fn closing(t: f64, way: Way) -> Look {
        let p = ease(t);
        let (across, down) = way.off(p * RISE);
        Look { alpha: (1.0 - p) as f32, down, across }
    }

    fn leaving(t: f64, way: Way) -> Look {
        let p = ease(t);
        let (across, down) = way.off(p * SINK);
        Look { alpha: (1.0 - p) as f32, down, across }
    }
}

/// How far a window is sideways from its place, `t` of the way from `from` to `to`.
fn across(from: i32, to: i32, t: f64) -> i32 {
    (f64::from(from) + f64::from(to - from) * ease(t)).round() as i32
}

/// Where the windows of the desktop shown go (first) and where the windows of the one coming come from (second), for a
/// screen `width` points wide: out to the left and in from the right when `right`.
pub fn slide_span(width: i32, right: bool) -> (i32, i32) {
    if right { (-width, width) } else { (width, -width) }
}

/// A window moving sideways across its screen while the desktop changes: `from` and `to` points off its place. Only
/// drawn on `screen`.
#[derive(Debug, Clone, Copy)]
pub struct Sideways {
    pub from: i32,
    pub to: i32,
    pub screen: Rectangle<i32, Logical>,
    pub since: Instant,
}

impl Sideways {
    /// How far off its place it is now; `None` once it is over.
    pub fn now(&self, length: Duration) -> Option<i32> {
        let elapsed = self.since.elapsed();
        (elapsed < length).then(|| across(self.from, self.to, elapsed.as_secs_f64() / length.as_secs_f64()))
    }
}

/// Kept with a window or a panel.
#[derive(Debug, Clone, Copy, Default)]
pub enum Arrival {
    #[default]
    Never,
    /// Placed, but with no picture yet: the clock starts at the first one.
    Awaited,
    Since(Instant),
}

pub type Mark = Cell<Arrival>;

impl Arrival {
    pub fn look(self, length: Duration) -> Look {
        match self {
            Arrival::Since(start) if !length.is_zero() && start.elapsed() < length && ways().open != Way::None => {
                Look::arriving(start.elapsed().as_secs_f64() / length.as_secs_f64(), ways().open)
            }
            // not to be seen before it has something to show
            _ => Look::RESTING,
        }
    }
}

/// A window on its way off the screen, and where it was.
pub struct Leaving {
    pub window: Window,
    pub at: Point<i32, Logical>,
    pub since: Instant,
    /// Set for a window that slides off the screen with its desktop, instead of fading.
    pub sideways: Option<Sideways>,
}

impl Leaving {
    /// `None` once it is over.
    pub fn look(&self, length: Duration) -> Option<Look> {
        if let Some(side) = &self.sideways {
            return side.now(length).map(|across| Look { across, ..Look::RESTING });
        }
        let way = ways().minimise;
        (self.since.elapsed() < length && way != Way::None).then(|| Look::leaving(self.since.elapsed().as_secs_f64() / length.as_secs_f64(), way))
    }
}

/// The last picture of a closed window.
pub struct Closed {
    pub id: Id,
    pub texture: GlesTexture,
    pub src: Rectangle<f64, BufferCoords>,
    pub transform: Transform,
    /// Where it was shown, among all the screens.
    pub place: Rectangle<i32, Logical>,
    /// The title bar above it, if the compositor framed it, and its colour.
    pub bar: Option<(Id, Rectangle<i32, Logical>, [u8; 3])>,
    pub since: Instant,
    /// Set for a window that is not closing but changing size.
    pub to: Option<Stretch>,
    /// The picture of a window kept out of captures.
    pub hidden: bool,
}

/// A window changing its place and size: where it was and where it goes.
pub struct Stretch {
    pub window: Window,
    pub from: Rectangle<i32, Logical>,
    pub to: Rectangle<i32, Logical>,
}

/// A window coming back from its button on the taskbar: it grows from the button to its place and grows solid.
pub struct Flight {
    pub window: Window,
    pub from: Rectangle<i32, Logical>,
    pub to: Rectangle<i32, Logical>,
    pub since: Instant,
}

impl Flight {
    /// Where the window is seen now and how solid; `None` once it is over.
    pub fn now(&self, length: Duration) -> Option<(Rectangle<i32, Logical>, f32)> {
        flight_at(self.from, self.to, self.since.elapsed(), length)
    }
}

/// A flight `elapsed` into its `length`: where the window is and how solid; `None` once it is over.
fn flight_at(from: Rectangle<i32, Logical>, to: Rectangle<i32, Logical>, elapsed: Duration, length: Duration) -> Option<(Rectangle<i32, Logical>, f32)> {
    if elapsed >= length {
        return None;
    }
    let p = ease(elapsed.as_secs_f64() / length.as_secs_f64());
    Some((morph(from, from, to, p), p as f32))
}

/// Further than any screen reaches; what a program sends beyond it would overflow the arithmetic of the animation.
const FAR: i32 = 1 << 16;

/// The rectangle a window takes from its taskbar button: `None` when the button has no size, or is nowhere near a
/// screen.
pub fn button_rect(x: i32, y: i32, width: i32, height: i32) -> Option<Rectangle<i32, Logical>> {
    let near = [x, y, width, height].iter().all(|v| (-FAR..=FAR).contains(v));
    (near && width > 0 && height > 0).then(|| Rectangle::new((x, y).into(), (width, height).into()))
}

impl Closed {
    /// Where the picture is now and how solid; `None` once it is over.
    pub fn now(&self, length: Duration) -> Option<(Rectangle<i32, Logical>, f32)> {
        if self.since.elapsed() >= length {
            return None;
        }
        let t = self.since.elapsed().as_secs_f64() / length.as_secs_f64();
        Some(match &self.to {
            Some(s) => (morph(self.place, s.from, s.to, ease(t)), (1.0 - t) as f32),
            None => {
                let way = ways().close;
                if way == Way::None {
                    return None;
                }
                let look = Look::closing(t, way);
                (Rectangle::new(self.place.loc + Point::from((look.across, look.down)), self.place.size), look.alpha)
            }
        })
    }
}

/// `place` moved and stretched as `from` is on its way to `to`, `p` of the way there.
fn morph(place: Rectangle<i32, Logical>, from: Rectangle<i32, Logical>, to: Rectangle<i32, Logical>, p: f64) -> Rectangle<i32, Logical> {
    let mix = |a: i32, b: i32| f64::from(a) + f64::from(b - a) * p;
    let (w, h) = (mix(from.size.w, to.size.w), mix(from.size.h, to.size.h));
    let (sx, sy) = (w / f64::from(from.size.w.max(1)), h / f64::from(from.size.h.max(1)));
    let x = mix(from.loc.x, to.loc.x) + f64::from(place.loc.x - from.loc.x) * sx;
    let y = mix(from.loc.y, to.loc.y) + f64::from(place.loc.y - from.loc.y) * sy;
    Rectangle::new(
        (x.round() as i32, y.round() as i32).into(),
        ((f64::from(place.size.w) * sx).round() as i32, (f64::from(place.size.h) * sy).round() as i32).into(),
    )
}

/// The place a window stretches from and to when it changes place, or `None` when nothing should move: the place is
/// the same, or the window is full screen.
pub fn stretch(from: Rectangle<i32, Logical>, to: Rectangle<i32, Logical>, full_screen: bool) -> Option<(Rectangle<i32, Logical>, Rectangle<i32, Logical>)> {
    (!full_screen && from != to).then_some((from, to))
}

pub fn mark(window: &Window) -> Option<&Mark> {
    window.user_data().insert_if_missing(Mark::default);
    window.user_data().get::<Mark>()
}

/// Shown as it is, with no arrival.
pub fn settle(window: &Window) {
    if let Some(mark) = mark(window) {
        mark.set(Arrival::Never);
    }
}

impl State {
    pub fn animations_on(&self) -> bool {
        self.animations_hand.unwrap_or(self.config.appearance.animations != Some(false))
    }

    /// A window that will appear once it has a picture.
    pub fn await_arrival(&self, window: &Window) {
        if let Some(mark) = mark(window).filter(|_| !windows::is_still(window)) {
            mark.set(Arrival::Awaited);
        }
    }

    /// Starts the clock of a window that has been waiting for its first picture.
    pub fn arrive_if_ready(&self, window: &Window) {
        let size = window.geometry().size;
        if let Some(mark) = mark(window).filter(|m| matches!(m.get(), Arrival::Awaited)) {
            if size.w > 0 && size.h > 0 {
                mark.set(Arrival::Since(Instant::now()));
            }
        }
    }

    pub fn arrive_now(&self, window: &Window) {
        if let Some(mark) = mark(window).filter(|_| !windows::is_still(window)) {
            mark.set(Arrival::Since(Instant::now()));
        }
    }

    /// Whether a minimised window goes to its button on the taskbar.
    pub fn flies_to_button(&self) -> bool {
        ways().minimise == Way::ToButton
    }

    pub fn leave(&mut self, window: &Window, at: Point<i32, Logical>) {
        let length = duration();
        self.leaving.retain(|l| l.look(length).is_some() && &l.window != window);
        if self.animations_on() && !windows::is_still(window) {
            self.leaving.push(Leaving { window: window.clone(), at, since: Instant::now(), sideways: None });
        }
    }

    /// The title bar the compositor drew for a window at `at`, and its colour. Only one that sat right on top of it: not
    /// one from before the window drew its own.
    pub fn bar_above(&self, window: &Window, at: Point<i32, Logical>) -> Option<(Id, Rectangle<i32, Logical>, [u8; 3])> {
        self.last_title_bar(window).filter(|bar| bar.loc.y + bar.size.h == at.y && bar.loc.x == at.x).map(|bar| (Id::new(), bar, self.title_colour()))
    }

    /// Keeps the picture of a window that is closing, while its surface still has it.
    pub fn close_away(&mut self, window: &Window, surface: &WlSurface) {
        if let Some(mut closed) = self.picture_of(window, surface) {
            if let Some(at) = self.space.element_location(window) {
                closed.bar = self.bar_above(window, at);
            }
            self.closed.push(closed);
        }
    }

    /// The old picture of a window that is about to be `to`, stretching there as it fades over the new one. True when
    /// there was a picture to stretch.
    pub fn morph_away(&mut self, window: &Window, from: Rectangle<i32, Logical>, to: Rectangle<i32, Logical>) -> bool {
        let Some(surface) = window.toplevel().map(|t| t.wl_surface().clone()) else { return false };
        // one that is still on its way goes on from where it is seen now
        let from = self.stretching(window).unwrap_or(from);
        self.closed.retain(|c| c.to.as_ref().is_none_or(|s| &s.window != window));
        if from == to {
            return false;
        }
        let Some(mut picture) = self.picture_of(window, &surface) else { return false };
        // the picture was taken after the window had moved: put it back where it was seen
        if let Some(at) = self.space.element_location(window) {
            picture.place = morph(picture.place, Rectangle::new(at, window.geometry().size), from, 1.0);
        }
        picture.to = Some(Stretch { window: window.clone(), from, to });
        self.closed.push(picture);
        true
    }

    /// A window that comes back from its taskbar button: it is drawn growing from the button to where it is now.
    pub fn fly_from_button(&mut self, window: &Window) {
        let length = duration();
        let Some(from) = self.button_of(window) else { return };
        let Some(at) = self.space.element_location(window) else { return };
        // a window that did not fly to its button when it went does not come from it either
        match ways().minimise {
            Way::ToButton => {}
            Way::None => return settle(window),
            _ => return self.arrive_now(window),
        }
        if !self.animations_on() || windows::is_still(window) || self.lock.locked || length.is_zero() {
            return;
        }
        let to = Rectangle::new(at, window.geometry().size);
        self.flights.retain(|f| &f.window != window && f.now(length).is_some());
        if from != to {
            // the flight is its arrival: the ordinary one would fade and drop it a second time
            settle(window);
            self.flights.push(Flight { window: window.clone(), from, to, since: Instant::now() });
        }
    }

    /// Where a window that is changing its size is seen at this moment. The window itself is drawn there, with its old
    /// picture fading over it.
    pub fn stretching(&self, window: &Window) -> Option<Rectangle<i32, Logical>> {
        let length = duration();
        let shrinking = self.closed.iter().find_map(|c| {
            let s = c.to.as_ref().filter(|s| &s.window == window)?;
            let elapsed = c.since.elapsed();
            (elapsed < length).then(|| morph(s.from, s.from, s.to, ease(elapsed.as_secs_f64() / length.as_secs_f64())))
        });
        shrinking.or_else(|| self.flights.iter().find(|f| &f.window == window).and_then(|f| f.now(length)).map(|(seen, _)| seen))
    }

    fn picture_of(&mut self, window: &Window, surface: &WlSurface) -> Option<Closed> {
        let length = duration();
        self.closed.retain(|c| c.now(length).is_some());
        if !self.animations_on() || self.lock.locked {
            return None;
        }
        if windows::is_still(window) {
            return None;
        }
        let hidden = windows::hidden_from_capture(window);
        let at = self.space.element_location(window)?;
        let drawn = self.drawn_with.borrow().clone()?;
        let (texture, src, transform, offset, shown) = with_renderer_surface_state(surface, |s| {
            let texture = drawn.texture(s)?;
            let (view, size) = (s.view()?, s.buffer_size()?);
            let src = view.src.to_buffer(f64::from(s.buffer_scale()), s.buffer_transform(), &size.to_f64());
            Some((texture, src, s.buffer_transform(), view.offset, view.dst))
        })??;
        let place = Rectangle::new(at - window.geometry().loc + offset, shown);
        Some(Closed { id: Id::new(), texture, src, transform, place, bar: None, since: Instant::now(), to: None, hidden })
    }

    /// How a window looks on the screen `area`; `None` when it is sliding across another screen, so it is not drawn here.
    pub fn window_look(&self, window: &Window, area: Rectangle<i32, Logical>) -> Option<Look> {
        if !self.animations_on() {
            return Some(Look::RESTING);
        }
        let mut look = mark(window).map_or(Look::RESTING, |m| m.get().look(duration()));
        if let Some((_, solid)) = self.flights.iter().find(|f| &f.window == window).and_then(|f| f.now(duration())) {
            look.alpha *= solid;
        }
        // the desktop follows the fingers of a swipe
        if let Some(drag) = self.gesture.drag.filter(|d| d.share != 0.0 && !self.cubes() && !windows::is_sticky(window) && !windows::is_still(window)) {
            if self.screen_of(window) != Some(area) {
                return None;
            }
            look.across = (drag.share * f64::from(area.size.w)).round() as i32;
        }
        if let Some((_, side)) = self.sliding.iter().find(|(w, _)| w == window) {
            if let Some(across) = side.now(duration()) {
                if side.screen != area {
                    return None;
                }
                look.across = across;
            }
        }
        Some(look)
    }

    /// Whether any window is on its way somewhere now. A finished entry stays in its list until the next animation of
    /// its kind, so each is asked.
    pub fn windows_moving(&self) -> bool {
        let length = duration();
        self.desktops_held()
            || self.overview.as_ref().is_some_and(|o| o.shrinking())
            || self.cube.is_some_and(|turn| turn.progress(length).is_some())
            || self.leaving.iter().any(|l| l.look(length).is_some())
            || self.closed.iter().any(|c| c.now(length).is_some())
            || self.flights.iter().any(|f| f.now(length).is_some())
            || self.sliding.iter().any(|(_, side)| side.now(length).is_some())
    }

    /// The screen a window is on, in points.
    pub fn screen_of(&self, window: &Window) -> Option<Rectangle<i32, Logical>> {
        self.space.output_geometry(&self.output_for(window)?)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_higher_speed_takes_less_time_within_limits() {
        let ms = |base, speed| super::duration_of(base, speed).as_millis();
        assert_eq!(ms(150, 1.0), 150);
        assert_eq!(ms(150, 2.0), 75);
        assert_eq!(ms(150, 0.25), 600);
        assert_eq!(ms(9000, 0.25), 10_000, "capped");
        for odd in [f64::NAN, 0.0, -2.0, f64::INFINITY] {
            assert_eq!(ms(150, odd), 150, "{odd}");
        }
    }

    use super::*;

    #[test]
    fn arriving_ends_in_place_and_leaving_ends_unseen() {
        assert_eq!(Look::arriving(0.0, Way::Rise), Look { alpha: 0.0, down: 14, across: 0 });
        assert_eq!(Look::arriving(1.0, Way::Rise), Look::RESTING);
        assert_eq!(Look::leaving(0.0, Way::Rise), Look::RESTING);
        assert_eq!(Look::leaving(1.0, Way::Rise), Look { alpha: 0.0, down: 40, across: 0 });
        let middle = Look::arriving(0.5, Way::Rise);
        assert!(middle.alpha > 0.5 && middle.alpha < 1.0, "fast at first: {middle:?}");
    }

    #[test]
    fn a_closed_window_fades_as_it_settles() {
        assert_eq!(Look::closing(0.0, Way::Rise), Look::RESTING);
        assert_eq!(Look::closing(1.0, Way::Rise), Look { alpha: 0.0, down: 14, across: 0 });
    }

    #[test]
    fn a_desktop_change_slides_one_screen_width_from_the_side_it_goes_to() {
        // going right: the old windows leave to the left, the new ones come from the right
        assert_eq!(slide_span(1280, true), (-1280, 1280));
        assert_eq!(slide_span(1280, false), (1280, -1280));
        assert_eq!(across(1280, 0, 0.0), 1280);
        assert_eq!(across(1280, 0, 1.0), 0);
        assert_eq!(across(-1280, 0, 1.0), 0);
        let middle = across(0, -1280, 0.5);
        assert!(middle < -640 && middle > -1280, "fast at first: {middle}");
        let side = Sideways { from: 0, to: -1280, screen: Rectangle::new((0, 0).into(), (1280, 800).into()), since: Instant::now() };
        assert_eq!(side.now(Duration::ZERO), None, "no time, no slide");
        assert_eq!(side.now(Duration::from_secs(60)), Some(0), "just started: still in place");
    }

    #[test]
    fn a_resized_window_stretches_from_the_old_place_to_the_new() {
        let from = Rectangle::new((100, 100).into(), (200, 100).into());
        let to = Rectangle::new((0, 0).into(), (800, 600).into());
        // a shadow ten points wide around the old window
        let place = Rectangle::new((90, 90).into(), (220, 120).into());
        assert_eq!(morph(place, from, to, 0.0), place);
        assert_eq!(morph(from, from, to, 1.0), to);
        assert_eq!(morph(from, from, to, 0.5), Rectangle::new((50, 50).into(), (500, 350).into()));
    }

    #[test]
    fn a_snap_stretches_only_when_the_place_changes() {
        let half = Rectangle::new((0, 0).into(), (400, 600).into());
        let whole = Rectangle::new((0, 0).into(), (800, 600).into());
        assert_eq!(stretch(whole, half, false), Some((whole, half)));
        assert_eq!(stretch(half, half, false), None);
        assert_eq!(stretch(whole, half, true), None);
    }

    #[test]
    fn a_button_has_a_size_or_it_has_no_place() {
        assert_eq!(button_rect(10, 20, 160, 32), Some(Rectangle::new((10, 20).into(), (160, 32).into())));
        assert_eq!(button_rect(10, 20, 0, 32), None, "an empty rectangle takes the button away");
        assert_eq!(button_rect(10, 20, 160, -1), None);
        assert_eq!(button_rect(i32::MAX, 20, 160, 32), None, "no overflow on the way to it");
        assert_eq!(button_rect(10, i32::MIN, 160, 32), None);
        assert_eq!(button_rect(10, 20, i32::MAX, 32), None);
    }

    #[test]
    fn a_window_flies_from_its_button_to_its_place_and_grows_solid() {
        let from = Rectangle::new((1100, 760).into(), (160, 32).into());
        let to = Rectangle::new((100, 100).into(), (800, 600).into());
        let (start, solid) = flight_at(from, to, Duration::ZERO, Duration::from_secs(1)).unwrap();
        assert_eq!(start, from, "just started: at the button");
        assert!(solid < 0.01, "and not solid yet: {solid}");
        let (end, solid) = flight_at(from, to, Duration::from_millis(999), Duration::from_secs(1)).unwrap();
        assert_eq!(end, to, "nearly over: at the place");
        assert!(solid > 0.99, "and solid: {solid}");
        assert!(flight_at(from, to, Duration::from_secs(1), Duration::from_secs(1)).is_none(), "over at the end");
        assert!(flight_at(from, to, Duration::ZERO, Duration::ZERO).is_none(), "no time, no flight");
    }

    #[test]
    fn what_never_arrived_rests() {
        assert_eq!(Arrival::Never.look(Duration::from_secs(1)), Look::RESTING);
        assert_eq!(Arrival::Since(Instant::now()).look(Duration::ZERO), Look::RESTING);
    }

    #[test]
    fn each_way_starts_from_its_own_side_and_ends_in_place() {
        let start = |way| Look::arriving(0.0, way);
        assert_eq!((start(Way::Drop).across, start(Way::Drop).down), (0, -14));
        assert_eq!((start(Way::FromLeft).across, start(Way::FromLeft).down), (-42, 0));
        assert_eq!((start(Way::FromRight).across, start(Way::FromRight).down), (42, 0));
        assert_eq!(start(Way::Fade), Look { alpha: 0.0, down: 0, across: 0 });
        for way in [Way::Rise, Way::Drop, Way::FromLeft, Way::FromRight, Way::Fade] {
            assert_eq!(Look::arriving(1.0, way), Look::RESTING, "{way:?}");
            assert_eq!(Look::leaving(0.0, way), Look::RESTING, "{way:?}");
        }
        // it goes back to where it came from
        assert!(Look::closing(1.0, Way::FromRight).across > 0 && Look::leaving(1.0, Way::Drop).down < 0);
    }
}
