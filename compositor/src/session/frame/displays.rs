//! The displays panel (Super+P): the layouts of the screens (this screen only, mirror, extend, second screen only) in the
//! look of the window switcher, sharing its code. A layout that turns a screen off or changes its picture asks "Keep these screens?": without
//! an answer within `KEEP` seconds the screens go back, and so they do at once on Go back, Escape, a lock, or a change in
//! the number of screens. A layout never leaves every screen dark.

use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use smithay::{
    backend::renderer::{ImportAll, ImportMem},
    reexports::calloop::timer::{TimeoutAction, Timer},
    utils::{Logical, Point, Rectangle},
};

use super::{
    menu::MenuMetrics,
    switcher::{Kept, Press, SwitcherKey, draw_rows, panel, press_at},
};
use crate::{
    render::{Drawn, Screen},
    screens::{self, Layout},
    state::State,
};

/// What the screens are put back with: the state before a layout was chosen.
#[cfg(feature = "drm")]
pub type Undo = crate::drm::ScreenUndo;
/// Without screens of its own (the nested build) there is nothing to put back.
#[cfg(not(feature = "drm"))]
pub type Undo = ();

/// Seconds "Keep these screens?" waits for an answer before the screens go back.
pub const KEEP: u32 = 15;
/// How many layouts there are to choose from.
const LAYOUTS: usize = Layout::ALL.len();

/// Counts the panels opened, so that a timer only acts on the panel it was made for.
static OPENED: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Choosing a layout.
    Choose,
    /// A layout is in place: this many seconds are left to keep it.
    Keep(u32),
}

pub struct DisplayPanel {
    id: u64,
    stage: Stage,
    /// The row chosen: the layout while choosing; Keep (0) or Go back (1) while keeping.
    chosen: usize,
    /// The screen the panel is in the middle of.
    screen: Rectangle<i32, Logical>,
    /// The screen the panel was opened on, by its connector name: "this screen" for the layouts.
    this_name: String,
    /// The screens plugged when the panel opened, by their connector names.
    names: Vec<String>,
    /// Which layouts can be chosen: enough screens, and for a mirror a size they share.
    can: [bool; LAYOUTS],
    /// While keeping: what Go back puts back.
    undo: Option<Undo>,
    picture: Kept,
}

/// The layout one step on from `chosen`, going round, and skipping those that cannot be chosen.
pub fn next_offered(chosen: usize, can: [bool; LAYOUTS], down: bool) -> usize {
    let n = LAYOUTS;
    (1..n)
        .map(|k| if down { (chosen + k) % n } else { (chosen + n - k) % n })
        .find(|&i| can[i])
        .unwrap_or(chosen)
}

/// A row of the choice: the layout, and why it cannot be chosen if it cannot.
fn row(layout: Layout, count: usize, can: bool) -> String {
    if !layout.offered(count) {
        format!("{} (needs a second screen)", layout.label())
    } else if !can && layout == Layout::Mirror {
        format!("{} (no picture size in common)", layout.label())
    } else if !can {
        format!("{} (not with these settings)", layout.label())
    } else {
        layout.label().to_string()
    }
}

/// The question, with the seconds left.
fn question(left: u32) -> String {
    format!("Keep these screens? going back in {left} s")
}

impl DisplayPanel {
    fn area(&self, metrics: MenuMetrics) -> Rectangle<i32, Logical> {
        panel(self.screen, metrics, self.rows())
    }

    /// The layouts, or the question with Keep and Go back.
    fn rows(&self) -> usize {
        match self.stage {
            Stage::Choose => LAYOUTS,
            Stage::Keep(_) => 3,
        }
    }

    fn labels(&self) -> Vec<String> {
        match self.stage {
            Stage::Choose => Layout::ALL.iter().zip(self.can).map(|(l, can)| row(*l, self.names.len(), can)).collect(),
            // the question is a row of its own, above the two answers
            Stage::Keep(left) => vec![question(left), "Keep".into(), "Go back".into()],
        }
    }

    /// The row lit: the layout, or the answer (the question is row 0).
    fn selected(&self) -> usize {
        match self.stage {
            Stage::Choose => self.chosen,
            Stage::Keep(_) => self.chosen + 1,
        }
    }
}

/// The panel on this screen, if it is up and in the middle of it.
pub fn draw<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let Some(p) = &state.displays else { return };
    let area = p.area(state.frames.metrics.menu);
    draw_rows(renderer, state, screen, out, area, p.labels(), Vec::new(), Some(p.selected()), &p.picture);
}

/// The screens plugged, each with whether it is lit. The nested build has none.
#[cfg(feature = "drm")]
fn lit_now(state: &State) -> Vec<(String, bool)> {
    state.screens_lit()
}
#[cfg(not(feature = "drm"))]
fn lit_now(_: &State) -> Vec<(String, bool)> {
    Vec::new()
}

/// Whether a layout can be put in place, for a panel opened on screen `this`.
#[cfg(feature = "drm")]
fn possible(state: &mut State, names: &[String], layout: Layout, this: usize) -> bool {
    state.can_light_screens(names, layout, this)
}
#[cfg(not(feature = "drm"))]
fn possible(_: &mut State, _: &[String], _: Layout, _: usize) -> bool {
    false
}

/// Counts the arrangements the settings file and screen programs have asked for.
#[cfg(feature = "drm")]
fn asked_now(state: &State) -> u64 {
    state.screens_asked()
}
#[cfg(not(feature = "drm"))]
fn asked_now(_: &State) -> u64 {
    0
}

/// Puts a layout in place, and keeps what was before.
#[cfg(feature = "drm")]
fn light(state: &mut State, names: &[String], layout: Layout, this: usize) -> Result<Undo, String> {
    state.light_screens(names, layout, this)
}
#[cfg(not(feature = "drm"))]
fn light(_: &mut State, _: &[String], _: Layout, _: usize) -> Result<Undo, String> {
    Err("the screens are not switched in this build".into())
}

/// Whether a screen that was lit before shows another mode or picture now.
#[cfg(feature = "drm")]
fn picture_changed(state: &State, undo: &Undo) -> bool {
    state.picture_changed(undo)
}
#[cfg(not(feature = "drm"))]
fn picture_changed(_: &State, _: &Undo) -> bool {
    false
}

/// Remembers the layout kept for the screens plugged.
#[cfg(feature = "drm")]
fn remember(state: &mut State) {
    state.remember_screens();
}
#[cfg(not(feature = "drm"))]
fn remember(_: &mut State) {}

#[cfg(feature = "drm")]
fn back(state: &mut State, undo: Undo) {
    state.go_back_screens(undo);
}
#[cfg(not(feature = "drm"))]
fn back(_: &mut State, _: Undo) {}

/// One second of "Keep these screens?": the count goes down, and at the last second the screens go back.
fn tick(state: &mut State, id: u64) -> TimeoutAction {
    let Some(p) = state.displays.as_mut().filter(|p| p.id == id) else { return TimeoutAction::Drop };
    let Stage::Keep(left) = p.stage else { return TimeoutAction::Drop };
    if left > 1 {
        p.stage = Stage::Keep(left - 1);
        return TimeoutAction::ToDuration(Duration::from_secs(1));
    }
    state.go_back_display();
    TimeoutAction::Drop
}

impl State {
    /// The screen under the pointer, or else the first, by its connector name.
    fn screen_under_pointer(&self) -> Option<(String, Rectangle<i32, Logical>)> {
        let outputs = || self.space.outputs().filter_map(|o| Some((o.name(), self.space.output_geometry(o)?)));
        outputs().find(|(_, g)| g.to_f64().contains(self.pointer_location)).or_else(|| outputs().next())
    }

    /// Super+P: opens the displays panel in the middle of the screen under the pointer. Not while locked, and not in
    /// the nested build, which has no screens of its own.
    pub fn open_displays(&mut self) {
        if self.displays.is_some() || self.lock.locked || !self.on_real_screen() {
            return;
        }
        let names: Vec<String> = lit_now(self).into_iter().map(|(n, _)| n).collect();
        let Some((this_name, screen)) = self.screen_under_pointer() else { return };
        if names.is_empty() {
            return;
        }
        let this = names.iter().position(|n| *n == this_name).unwrap_or(0);
        let can = Layout::ALL.map(|l| l.offered(names.len()) && possible(self, &names, l, this));
        // as the switcher: a window menu or a program's popup does not stay over the panel
        self.end_key_move(true);
        self.close_window_menu();
        self.dismiss_popups();
        let id = OPENED.fetch_add(1, Ordering::Relaxed);
        self.displays = Some(DisplayPanel { id, stage: Stage::Choose, chosen: 0, screen, this_name, names, can, undo: None, picture: Kept::default() });
        self.pointer_back();
    }

    /// The panel's keys: Tab and the arrows move, Return chooses, Escape gives up (while keeping it goes back). Super+P
    /// again does the same as Escape; the other keys do nothing.
    pub fn display_key(&mut self, key: SwitcherKey) {
        let Some(p) = self.displays.as_mut() else { return };
        match (p.stage, key) {
            (_, SwitcherKey::Close) => {}
            (Stage::Choose, SwitcherKey::Cancel) => self.close_displays(),
            (Stage::Choose, SwitcherKey::Next | SwitcherKey::Down) => p.chosen = next_offered(p.chosen, p.can, true),
            (Stage::Choose, SwitcherKey::Previous | SwitcherKey::Up) => p.chosen = next_offered(p.chosen, p.can, false),
            (Stage::Choose, SwitcherKey::Confirm) => self.choose_display(),
            (Stage::Keep(_), SwitcherKey::Cancel) => self.go_back_display(),
            (Stage::Keep(_), SwitcherKey::Next | SwitcherKey::Previous | SwitcherKey::Up | SwitcherKey::Down) => p.chosen = 1 - p.chosen,
            (Stage::Keep(_), SwitcherKey::Confirm) => {
                if p.chosen == 0 {
                    self.keep_displays();
                } else {
                    self.go_back_display();
                }
            }
        }
    }

    /// Puts the screens back at once, when no question can be shown.
    fn go_back_screens_now(&mut self, undo: Undo) {
        back(self, undo);
        self.pointer_back();
    }

    /// "Keep these screens?" answered Keep: the layout stays, and is remembered for these screens.
    fn keep_displays(&mut self) {
        remember(self);
        self.close_displays();
    }

    /// Closes the panel and changes nothing.
    fn close_displays(&mut self) {
        self.displays = None;
        self.pointer_back();
    }

    /// Puts the screens back as they were before the layout that the question was asked about.
    pub fn go_back_display(&mut self) {
        let Some(p) = self.displays.take() else { return };
        if let Some(undo) = p.undo {
            back(self, undo);
        }
        self.pointer_back();
    }

    /// Chooses the highlighted layout. It is put in place; when that turns a screen off or changes its
    /// picture, the question is asked.
    fn choose_display(&mut self) {
        let Some(p) = self.displays.as_ref() else { return };
        let Some(layout) = Layout::ALL.get(p.chosen).copied().filter(|_| p.can.get(p.chosen) == Some(&true)) else { return };
        let (this_name, names) = (p.this_name.clone(), p.names.clone());
        let current = lit_now(self);
        // a screen plugged or unplugged since the panel opened: the choice is not made on what it was shown
        if !current.iter().map(|(n, _)| n).eq(names.iter()) {
            self.close_displays();
            return;
        }
        let now: Vec<bool> = current.iter().map(|(_, on)| *on).collect();
        let this = names.iter().position(|n| *n == this_name).unwrap_or(0);
        let turns_off = screens::turns_off(&now, &layout.lit(names.len(), this));
        self.displays = None;
        match light(self, &names, layout, this) {
            Ok(undo) if turns_off || picture_changed(self, &undo) => self.keep_question(undo, this_name, names),
            Ok(_) => remember(self),
            Err(e) => eprintln!("zohara-session: the displays panel could not make that layout: {e}"),
        }
        self.pointer_back();
    }

    /// "Keep these screens?": Go back is the highlighted answer. The timer takes the screens back when no answer comes.
    /// The question is in the middle of a screen that is lit now: the screen it was opened on may have gone dark.
    fn keep_question(&mut self, undo: Undo, this_name: String, names: Vec<String>) {
        let Some((_, screen)) = self.screen_under_pointer() else {
            self.go_back_screens_now(undo);
            return;
        };
        let id = OPENED.fetch_add(1, Ordering::Relaxed);
        self.displays = Some(DisplayPanel { id, stage: Stage::Keep(KEEP), chosen: 1, screen, this_name, names, can: [false; LAYOUTS], undo: Some(undo), picture: Kept::default() });
        let timer = Timer::from_duration(Duration::from_secs(1));
        if let Err(e) = self.handle.insert_source(timer, move |_, _, state| tick(state, id)) {
            // without a timer nothing would take the screens back, so they go back now
            eprintln!("zohara-session: the screens go back now; the question has no timer: {e}");
            self.go_back_display();
        }
    }

    /// Each round: a lock, or a change in which screens are plugged, closes the choice. A question still open goes back,
    /// unless the settings file or a screen program has asked something newer, which stands.
    pub fn check_displays(&mut self) {
        let Some(p) = self.displays.as_ref() else { return };
        let keeping = matches!(p.stage, Stage::Keep(_));
        #[cfg(feature = "drm")]
        if p.undo.as_ref().is_some_and(|u| u.asked != asked_now(self)) {
            self.close_displays();
            return;
        }
        let changed = !lit_now(self).iter().map(|(n, _)| n).eq(p.names.iter());
        if !(changed || self.lock.locked) {
            return;
        }
        if keeping {
            self.go_back_display();
        } else {
            self.close_displays();
        }
    }

    /// A press on the open panel: a row is chosen, its edge does nothing, and a press outside gives up while choosing.
    fn display_press(&mut self, at: Point<f64, Logical>) {
        let Some(p) = self.displays.as_ref() else { return };
        let press = press_at(p.area(self.frames.metrics.menu), self.frames.metrics.menu.row, 0..p.rows(), at);
        match (p.stage, press) {
            (Stage::Choose, Press::Row(i)) => {
                if let Some(p) = self.displays.as_mut() {
                    p.chosen = i;
                }
                self.choose_display();
            }
            (Stage::Choose, Press::Outside) => self.close_displays(),
            (Stage::Keep(_), Press::Row(1)) => self.keep_displays(),
            (Stage::Keep(_), Press::Row(2)) => self.go_back_display(),
            _ => {}
        }
    }

    /// A pointer button while the panel is open. True when it is the panel's: no program gets that press or its release.
    pub fn display_button(&mut self, code: u32, pressed: bool) -> bool {
        if !pressed {
            if self.swallowed_button == Some(code) {
                self.swallowed_button = None;
                return true;
            }
            return false;
        }
        if self.displays.is_none() {
            return false;
        }
        self.display_press(self.pointer_location);
        self.swallowed_button = Some(code);
        true
    }

    /// A finger put down while the panel is open: a tap on a row chooses it, and no program gets the finger.
    pub fn display_touch(&mut self, at: Point<f64, Logical>) -> bool {
        if self.displays.is_none() {
            return false;
        }
        self.display_press(at);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_one_screen_the_choice_stays_on_this_screen() {
        let can = [true, false, false, false];
        assert_eq!(next_offered(0, can, true), 0);
        assert_eq!(next_offered(0, can, false), 0);
    }

    #[test]
    fn with_two_screens_the_choice_goes_round_them_all() {
        let can = [true; LAYOUTS];
        assert_eq!(next_offered(0, can, true), 1);
        assert_eq!(next_offered(1, can, true), 2);
        assert_eq!(next_offered(3, can, true), 0);
        assert_eq!(next_offered(0, can, false), 3);
    }

    #[test]
    fn a_layout_that_cannot_be_is_passed_over_and_says_why() {
        assert_eq!(next_offered(0, [true, false, true, false], false), 2);
        assert_eq!(row(Layout::Mirror, 2, false), "Mirror (no picture size in common)");
        assert_eq!(row(Layout::SecondScreen, 2, false), "Second screen only (not with these settings)");
        assert_eq!(row(Layout::Extend, 1, false), "Extend (needs a second screen)");
        assert_eq!(row(Layout::Extend, 2, true), "Extend");
    }

    #[test]
    fn the_question_says_how_long_is_left() {
        assert_eq!(question(15), "Keep these screens? going back in 15 s");
        assert_eq!(KEEP, 15);
    }
}
