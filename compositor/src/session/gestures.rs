//! The decisions behind touchpad and touchscreen gestures, kept apart from the input code so they can be tested alone:
//! which way a swipe goes, whether a slide of the desktops goes on to the next one or springs back, which edge a touch
//! started from and whether a swipe from that edge is ours, and the names read from `[gestures]`.

use std::collections::{BTreeMap, VecDeque};

use smithay::utils::{Logical, Point, Rectangle};

use crate::config::Action;

/// Movement, in pixels, before a swipe has a direction.
pub const SWIPE_MIN: f64 = 16.0;
/// Speed, in pixels a second, at which a slide goes on to the next desktop however far it has come.
pub const SLIDE_SPEED: f64 = 600.0;
/// How near an edge a touch must start to be a candidate for an edge swipe.
pub const EDGE_MARGIN: f64 = 8.0;
/// How far a swipe must have gone, when the fingers lift, to run an action.
pub const ACT_MIN: f64 = 60.0;
/// The movement that opens the overview all the way.
pub const OVERVIEW_TRAVEL: f64 = 300.0;
/// How far inwards a finger must go from an edge of a touchscreen for the swipe to be ours.
pub const EDGE_TRAVEL: f64 = 48.0;
/// How long a touch at an edge is held back while the finger rests: short, so a long press on a bar is not felt late.
pub const EDGE_REST_MS: u64 = 120;
/// How long it is held back at most, once the finger is on its way in.
pub const EDGE_WAIT_MS: u64 = 300;
/// How far inwards a finger has gone by the end of the rest to count as on its way.
const EDGE_STILL: f64 = 6.0;
/// The newest movement a speed is measured over, in milliseconds.
const SPEED_SPAN_MS: u32 = 100;
/// Share of the movement that is kept past the first or last desktop (the soft stop).
const SOFT_STOP: f64 = 0.3;
/// Longest name a config gesture may name, in bytes.
const NAME_MAX: usize = 40;

/// Which way a swipe went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

/// Which edge of the screen a touch started on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// Where a slide of the desktops ends up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settle {
    /// The desktop before the one in use.
    Previous,
    /// Back where it started.
    Stay,
    /// The desktop after the one in use.
    Next,
}

/// The direction of a swipe from its total movement, once it is far enough. The larger axis wins; a tie goes to the
/// horizontal one.
pub fn direction(dx: f64, dy: f64) -> Option<Direction> {
    if dx.abs().max(dy.abs()) < SWIPE_MIN {
        return None;
    }
    if dx.abs() >= dy.abs() {
        Some(if dx < 0.0 { Direction::Left } else { Direction::Right })
    } else {
        Some(if dy < 0.0 { Direction::Up } else { Direction::Down })
    }
}

/// The movement a slide follows: the fingers move the desktops 1:1 when `natural` is set, the other way round otherwise.
pub fn slide_offset(finger_dx: f64, natural: bool) -> f64 {
    if natural { finger_dx } else { -finger_dx }
}

/// The offset as shown: at the first or last desktop the movement is kept only in part, so the slide stops softly.
pub fn resist(offset: f64, at_first: bool, at_last: bool) -> f64 {
    if (offset > 0.0 && at_first) || (offset < 0.0 && at_last) { offset * SOFT_STOP } else { offset }
}

/// Where a slide ends when the fingers lift: past half the width, or fast enough the same way, it goes on to the next desktop in the
/// direction of the slide; otherwise it springs back. A slide to the left of the first desktop never goes further.
/// `offset` is positive for a slide towards the previous desktop.
pub fn settle(offset: f64, speed: f64, width: f64, at_first: bool, at_last: bool) -> Settle {
    // a flick back towards the start is no reason to go on
    let far = offset.abs() > width / 2.0 || speed * offset.signum() > SLIDE_SPEED;
    let going = if offset > 0.0 { Settle::Previous } else { Settle::Next };
    if !far || offset == 0.0 {
        return Settle::Stay;
    }
    match going {
        Settle::Previous if at_first => Settle::Stay,
        Settle::Next if at_last => Settle::Stay,
        other => other,
    }
}

/// The edges of `screen` a touch at `at` starts from: none, one, or the two of a corner (the top or bottom one first).
pub fn edges_at(at: Point<f64, Logical>, screen: Rectangle<i32, Logical>) -> Vec<Edge> {
    let (left, top) = (f64::from(screen.loc.x), f64::from(screen.loc.y));
    let (right, bottom) = (left + f64::from(screen.size.w), top + f64::from(screen.size.h));
    let near = [
        (Edge::Bottom, bottom - at.y),
        (Edge::Top, at.y - top),
        (Edge::Left, at.x - left),
        (Edge::Right, right - at.x),
    ];
    near.into_iter().filter(|(_, away)| *away < EDGE_MARGIN).map(|(edge, _)| edge).collect()
}

/// How far a movement goes in from an edge, and how far it goes along it.
fn inwards(edge: Edge, dx: f64, dy: f64) -> (f64, f64) {
    match edge {
        Edge::Left => (dx, dy.abs()),
        Edge::Right => (-dx, dy.abs()),
        Edge::Top => (dy, dx.abs()),
        Edge::Bottom => (-dy, dx.abs()),
    }
}

/// What a swipe does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bind {
    Nothing,
    /// The desktops follow the fingers (sideways only).
    Desktops,
    Run(Action),
}

/// The bindings of one number of fingers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Swipes {
    pub left_right: Bind,
    pub up: Bind,
    pub down: Bind,
}

impl Swipes {
    pub fn any(&self) -> bool {
        [self.left_right, self.up, self.down].iter().any(|b| *b != Bind::Nothing)
    }
}

/// `[gestures]`, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gestures {
    pub enabled: bool,
    pub natural: bool,
    pub three: Swipes,
    pub four: Swipes,
    pub edge_left: Bind,
    pub edge_right: Bind,
    pub edge_top: Bind,
    pub edge_bottom: Bind,
}

impl Default for Gestures {
    fn default() -> Self {
        let swipes = Swipes { left_right: Bind::Desktops, up: Bind::Run(Action::Overview), down: Bind::Run(Action::ShowDesktop) };
        Self {
            enabled: true,
            natural: true,
            three: swipes,
            four: swipes,
            edge_left: Bind::Run(Action::Overview),
            edge_right: Bind::Run(Action::Notifications),
            edge_top: Bind::Nothing,
            edge_bottom: Bind::Run(Action::StartMenu),
        }
    }
}

impl Gestures {
    /// The swipes of this many fingers, when they are ours: three or four, and something is bound.
    pub fn swipes(&self, fingers: u32) -> Option<Swipes> {
        let swipes = match fingers {
            3 => self.three,
            4 => self.four,
            _ => return None,
        };
        (self.enabled && swipes.any()).then_some(swipes)
    }

    pub fn edge(&self, edge: Edge) -> Bind {
        if !self.enabled {
            return Bind::Nothing;
        }
        match edge {
            Edge::Left => self.edge_left,
            Edge::Right => self.edge_right,
            Edge::Top => self.edge_top,
            Edge::Bottom => self.edge_bottom,
        }
    }

    /// The settings from the file's table, and what was left out. Four fingers are as three where they are not set.
    pub fn read(table: &BTreeMap<String, toml::Value>) -> (Self, Vec<String>) {
        let mut out = Self::default();
        let mut wrong = Vec::new();
        let short = |key: &str| key.chars().filter(|c| !c.is_control()).take(NAME_MAX).collect::<String>();
        // "4" keys are read after "3" keys, which they start from
        for pass in [false, true] {
            if pass {
                out.four = out.three;
            }
            for (key, value) in table.iter().filter(|(k, _)| k.starts_with("swipe_4_") == pass) {
                let good = match key.as_str() {
                    "enabled" => value.as_bool().map(|v| out.enabled = v),
                    "natural" => value.as_bool().map(|v| out.natural = v),
                    _ => {
                        let bind = value.as_str().and_then(bind_named);
                        let place = match key.as_str() {
                            "swipe_3_left_right" => Some((&mut out.three.left_right, true)),
                            "swipe_3_up" => Some((&mut out.three.up, false)),
                            "swipe_3_down" => Some((&mut out.three.down, false)),
                            "swipe_4_left_right" => Some((&mut out.four.left_right, true)),
                            "swipe_4_up" => Some((&mut out.four.up, false)),
                            "swipe_4_down" => Some((&mut out.four.down, false)),
                            "edge_left" => Some((&mut out.edge_left, false)),
                            "edge_right" => Some((&mut out.edge_right, false)),
                            "edge_top" => Some((&mut out.edge_top, false)),
                            "edge_bottom" => Some((&mut out.edge_bottom, false)),
                            _ => None,
                        };
                        match (place, bind) {
                            (Some((place, sideways)), Some(bind)) if sideways || bind != Bind::Desktops => Some(*place = bind),
                            _ => None,
                        }
                    }
                };
                if good.is_none() {
                    wrong.push(format!("gestures.{} left out: not a setting, or a value it cannot take", short(key)));
                }
            }
        }
        (out, wrong)
    }
}

/// "none", "desktops", "start-menu" or the name of an action of the shortcuts.
fn bind_named(value: &str) -> Option<Bind> {
    Some(match value {
        "none" => Bind::Nothing,
        "desktops" => Bind::Desktops,
        "start-menu" => Bind::Run(Action::StartMenu),
        name if name.len() <= NAME_MAX => Bind::Run(Action::named(name)?),
        _ => return None,
    })
}

/// The movement of a swipe so far: where the fingers are, which way it was first seen to go, and how fast they are now.
#[derive(Debug, Clone, Default)]
pub struct Track {
    pub dx: f64,
    pub dy: f64,
    /// Set once the swipe has a direction, and kept.
    pub first: Option<Direction>,
    /// The time and movement of the newest updates.
    recent: VecDeque<(u32, f64, f64)>,
}

impl Track {
    pub fn add(&mut self, time: u32, dx: f64, dy: f64) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        self.dx += dx;
        self.dy += dy;
        self.first = self.first.or_else(|| direction(self.dx, self.dy));
        self.recent.push_back((time, dx, dy));
        self.forget(time);
    }

    fn forget(&mut self, now: u32) {
        while self.recent.front().is_some_and(|(at, ..)| now.wrapping_sub(*at) > SPEED_SPAN_MS) {
            self.recent.pop_front();
        }
    }

    /// Pixels a second over the last tenth of a second; nothing when the fingers rested before lifting.
    pub fn speed(&mut self, now: u32) -> (f64, f64) {
        self.forget(now);
        let per = 1000.0 / f64::from(SPEED_SPAN_MS);
        let (x, y) = self.recent.iter().fold((0.0, 0.0), |(x, y), (_, dx, dy)| (x + dx, y + dy));
        (x * per, y * per)
    }
}

/// Whether the edge of `screens[on]` is an outer one: no other screen goes on behind it at this point.
pub fn outer_edge(edge: Edge, at: Point<f64, Logical>, on: Rectangle<i32, Logical>, screens: &[Rectangle<i32, Logical>]) -> bool {
    let beyond: Point<f64, Logical> = match edge {
        Edge::Left => (f64::from(on.loc.x) - 1.0, at.y).into(),
        Edge::Right => (f64::from(on.loc.x + on.size.w) + 1.0, at.y).into(),
        Edge::Top => (at.x, f64::from(on.loc.y) - 1.0).into(),
        Edge::Bottom => (at.x, f64::from(on.loc.y + on.size.h) + 1.0).into(),
    };
    !screens.iter().any(|s| s.to_f64().contains(beyond))
}

/// What a touch held back at an edge turns out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeSays {
    Wait,
    Ours(Edge),
    Programs,
}

/// What a finger that came down at these edges (`edges_at`) is, having moved this far. It is an edge swipe only when it
/// goes in from one of them more than along it. In a corner the way it goes decides, not the place; a finger exactly on
/// the diagonal belongs to the edge listed first. A touch that goes along an edge or back out is the program's.
pub fn edge_says(edges: &[Edge], dx: f64, dy: f64) -> EdgeSays {
    if direction(dx, dy).is_none() {
        return EdgeSays::Wait;
    }
    let goes = edges.iter().map(|&edge| (edge, inwards(edge, dx, dy))).find(|(_, (into, along))| into >= along);
    match goes {
        None => EdgeSays::Programs,
        Some((edge, (into, _))) if into >= EDGE_TRAVEL => EdgeSays::Ours(edge),
        Some(_) => EdgeSays::Wait,
    }
}

/// Whether a finger that was held back has started on its way in by the end of the rest.
pub fn edge_under_way(edges: &[Edge], dx: f64, dy: f64) -> bool {
    edges.iter().any(|&edge| inwards(edge, dx, dy).0 >= EDGE_STILL)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smithay::utils::Size;

    fn screen() -> Rectangle<i32, Logical> {
        Rectangle::new((0, 0).into(), Size::from((1280, 800)))
    }

    #[test]
    fn a_short_movement_has_no_direction() {
        assert_eq!(direction(5.0, 3.0), None);
        assert_eq!(direction(-40.0, 2.0), Some(Direction::Left));
    }

    #[test]
    fn the_larger_axis_decides_and_a_tie_is_horizontal() {
        assert_eq!(direction(30.0, -90.0), Some(Direction::Up));
        assert_eq!(direction(30.0, 90.0), Some(Direction::Down));
        assert_eq!(direction(50.0, 50.0), Some(Direction::Right));
    }

    #[test]
    fn natural_direction_follows_the_fingers() {
        assert_eq!(slide_offset(40.0, true), 40.0);
        assert_eq!(slide_offset(40.0, false), -40.0);
    }

    #[test]
    fn the_first_and_last_desktop_stop_softly() {
        assert!((resist(100.0, true, false) - 30.0).abs() < 1e-9);
        assert!((resist(-100.0, false, true) + 30.0).abs() < 1e-9);
        assert_eq!(resist(100.0, false, true), 100.0);
    }

    #[test]
    fn a_slide_past_half_way_or_fast_goes_on() {
        assert_eq!(settle(-700.0, 0.0, 1280.0, false, false), Settle::Next);
        assert_eq!(settle(700.0, 0.0, 1280.0, false, false), Settle::Previous);
        assert_eq!(settle(-300.0, 0.0, 1280.0, false, false), Settle::Stay);
        assert_eq!(settle(100.0, 0.0, 1280.0, false, false), Settle::Stay);
        assert_eq!(settle(100.0, 900.0, 1280.0, false, false), Settle::Previous);
        assert_eq!(settle(0.0, 900.0, 1280.0, false, false), Settle::Stay);
    }

    #[test]
    fn a_slide_never_goes_past_the_ends() {
        assert_eq!(settle(400.0, 0.0, 1280.0, true, false), Settle::Stay);
        assert_eq!(settle(-400.0, 0.0, 1280.0, false, true), Settle::Stay);
    }

    #[test]
    fn a_touch_near_an_edge_is_an_edge_touch() {
        assert_eq!(edges_at(Point::from((3.0, 400.0)), screen()), [Edge::Left]);
        assert_eq!(edges_at(Point::from((1275.0, 400.0)), screen()), [Edge::Right]);
        assert_eq!(edges_at(Point::from((600.0, 795.0)), screen()), [Edge::Bottom]);
        assert_eq!(edges_at(Point::from((600.0, 2.0)), screen()), [Edge::Top]);
        assert!(edges_at(Point::from((600.0, 400.0)), screen()).is_empty());
        assert_eq!(edges_at(Point::from((2.0, 798.0)), screen()), [Edge::Bottom, Edge::Left]);
        assert_eq!(edges_at(Point::from((1278.0, 798.0)), screen()), [Edge::Bottom, Edge::Right]);
    }

    #[test]
    fn only_an_inward_swipe_from_an_edge_is_ours() {
        let ours = |edge, dx, dy| edge_says(&[edge], dx, dy) == EdgeSays::Ours(edge);
        assert!(ours(Edge::Bottom, 0.0, -80.0));
        assert!(!ours(Edge::Bottom, 0.0, 80.0));
        assert!(!ours(Edge::Bottom, 90.0, -10.0));
        assert!(ours(Edge::Right, -80.0, 0.0));
        assert!(!ours(Edge::Right, 0.0, -80.0));
        assert!(!ours(Edge::Left, 10.0, 0.0));
        assert!(!ours(Edge::Top, 0.0, -80.0));
    }

    #[test]
    fn in_a_bottom_corner_the_way_the_finger_goes_decides() {
        let corner = [Edge::Bottom, Edge::Left];
        assert_eq!(edge_says(&corner, 5.0, -80.0), EdgeSays::Ours(Edge::Bottom));
        assert_eq!(edge_says(&corner, 80.0, -5.0), EdgeSays::Ours(Edge::Left));
        assert_eq!(edge_says(&corner, 60.0, -60.0), EdgeSays::Ours(Edge::Bottom), "the diagonal is the bottom's");
        assert_eq!(edge_says(&corner, -30.0, 30.0), EdgeSays::Programs);
        assert_eq!(edge_says(&[Edge::Bottom, Edge::Right], 0.0, -80.0), EdgeSays::Ours(Edge::Bottom));
        assert_eq!(edge_says(&[Edge::Bottom, Edge::Right], -80.0, 0.0), EdgeSays::Ours(Edge::Right));
    }

    #[test]
    fn a_resting_finger_is_not_on_its_way() {
        assert!(!edge_under_way(&[Edge::Bottom], 0.0, 0.0));
        assert!(!edge_under_way(&[Edge::Bottom], 12.0, -3.0), "a drag along a bar");
        assert!(edge_under_way(&[Edge::Bottom], 0.0, -10.0));
        assert!(edge_under_way(&[Edge::Bottom, Edge::Left], 10.0, 0.0));
        assert!(EDGE_REST_MS < EDGE_WAIT_MS);
    }

    fn read(text: &str) -> (Gestures, Vec<String>) {
        Gestures::read(&toml::from_str(text).unwrap())
    }

    #[test]
    fn bad_values_are_left_out_and_named() {
        let (g, wrong) = read("swipe_3_up = \"rm -rf\"\nswipe_3_down = 3\nedge_top = \"desktops\"\nnonsense = true\nedge_left = \"lock\"");
        assert_eq!(wrong.len(), 4, "{wrong:?}");
        assert_eq!(g.three, Gestures::default().three);
        assert_eq!(g.edge_top, Bind::Nothing);
        assert_eq!(g.edge_left, Bind::Run(Action::Lock));
    }

    #[test]
    fn four_fingers_are_as_three_unless_set() {
        let (g, wrong) = read("swipe_3_up = \"none\"\nswipe_4_down = \"lock\"");
        assert!(wrong.is_empty());
        assert_eq!(g.four.up, Bind::Nothing);
        assert_eq!(g.four.down, Bind::Run(Action::Lock));
        assert_eq!(g.three.down, Bind::Run(Action::ShowDesktop));
    }

    #[test]
    fn only_three_and_four_bound_fingers_are_ours() {
        let g = Gestures::default();
        assert!(g.swipes(3).is_some() && g.swipes(4).is_some());
        assert!(g.swipes(2).is_none() && g.swipes(5).is_none());
        let (off, _) = read("enabled = false");
        assert!(off.swipes(3).is_none());
        assert_eq!(off.edge(Edge::Bottom), Bind::Nothing);
        let (none, _) = read("swipe_3_left_right = \"none\"\nswipe_3_up = \"none\"\nswipe_3_down = \"none\"");
        assert!(none.swipes(3).is_none() && none.swipes(4).is_none());
    }

    #[test]
    fn a_flick_back_does_not_go_on() {
        assert_eq!(settle(100.0, -900.0, 1280.0, false, false), Settle::Stay);
        assert_eq!(settle(-100.0, -900.0, 1280.0, false, false), Settle::Next);
    }

    #[test]
    fn a_swipe_keeps_its_first_direction_and_its_speed_is_the_newest() {
        let mut t = Track::default();
        t.add(0, -40.0, 0.0);
        t.add(10, 0.0, -90.0);
        assert_eq!(t.first, Some(Direction::Left));
        t.add(500, -30.0, 0.0);
        assert_eq!(t.speed(500), (-300.0, 0.0));
        assert_eq!(t.speed(900), (0.0, 0.0), "the fingers rested");
        t.add(901, f64::NAN, 0.0);
        assert_eq!(t.dx, -70.0);
    }

    #[test]
    fn an_edge_shared_with_a_screen_is_no_edge() {
        let two = [screen(), Rectangle::new((1280, 0).into(), Size::from((1280, 800)))];
        assert!(!outer_edge(Edge::Right, Point::from((1279.0, 100.0)), two[0], &two));
        assert!(outer_edge(Edge::Left, Point::from((1.0, 100.0)), two[0], &two));
        assert!(outer_edge(Edge::Bottom, Point::from((100.0, 799.0)), two[0], &two));
    }

    #[test]
    fn a_touch_at_an_edge_is_decided_by_where_it_goes() {
        assert_eq!(edge_says(&[Edge::Bottom], 0.0, -10.0), EdgeSays::Wait);
        assert_eq!(edge_says(&[Edge::Bottom], 0.0, -30.0), EdgeSays::Wait);
        assert_eq!(edge_says(&[Edge::Bottom], 0.0, -60.0), EdgeSays::Ours(Edge::Bottom));
        assert_eq!(edge_says(&[Edge::Bottom], 40.0, -5.0), EdgeSays::Programs);
        assert_eq!(edge_says(&[Edge::Left], -20.0, 0.0), EdgeSays::Programs);
    }
}
