//! A finger held still on a window of a program listed in `[touchscreen] hold_right_click` is a right click. The program
//! saw the finger go down, so its touches are cancelled first; the finger's later movement and lift go nowhere.

use smithay::{
    backend::input::{ButtonState, InputTime, TouchSlot},
    desktop::Window,
    reexports::calloop::timer::{TimeoutAction, Timer},
    utils::{Logical, Point},
};

use crate::{
    frame::{DRAG_FINGER, LONG_PRESS},
    state::State,
    window_rule::glob,
    windows::{self, Target},
};

const BTN_RIGHT: u32 = 0x111;

/// Whether a program with this app id is one of those listed.
fn listed(patterns: &[String], app_id: Option<&str>) -> bool {
    app_id.is_some_and(|id| patterns.iter().any(|p| glob(p, id)))
}

/// Whether the only finger on the screen is still this one, near where it went down. A finger can leave or move on without
/// `TouchHold` hearing of it: one held back at a screen's edge and then given to its program does.
fn still_held(fingers: &[(TouchSlot, Point<f64, Logical>)], slot: TouchSlot, from: Point<f64, Logical>) -> bool {
    matches!(fingers, [(s, at)] if *s == slot && (at.x - from.x).hypot(at.y - from.y) <= DRAG_FINGER)
}

#[derive(Default)]
pub struct TouchHold {
    /// The finger that may be holding, where it went down, and the number of that press.
    waiting: Option<(TouchSlot, Point<f64, Logical>)>,
    press: u64,
    /// Fingers that have made their right click and are still on the screen.
    used: Vec<TouchSlot>,
}

impl TouchHold {
    fn arm(&mut self, slot: TouchSlot, at: Point<f64, Logical>) -> u64 {
        self.press = self.press.wrapping_add(1);
        self.waiting = Some((slot, at));
        self.press
    }

    /// Nothing is waited for any more (another finger, a cancel).
    pub fn cancel(&mut self) {
        self.waiting = None;
    }

    /// A finger went down: the wait for another ends, and whatever had this slot before is gone, also when its lift never
    /// came (the touch screen was switched off under it).
    pub fn new_finger(&mut self, slot: TouchSlot) {
        self.cancel();
        self.used.retain(|s| *s != slot);
    }

    /// The finger moved. True when it has already made its click: the movement goes no further.
    pub fn moved(&mut self, slot: TouchSlot, to: Point<f64, Logical>) -> bool {
        if let Some((_, from)) = self.waiting.filter(|w| w.0 == slot) {
            if (to.x - from.x).hypot(to.y - from.y) > DRAG_FINGER {
                self.cancel();
            }
        }
        self.used.contains(&slot)
    }

    /// The finger was lifted. True when it has made its click: the lift goes no further.
    pub fn lifted(&mut self, slot: TouchSlot) -> bool {
        if self.waiting.is_some_and(|w| w.0 == slot) {
            self.cancel();
        }
        let had = self.used.len();
        self.used.retain(|s| *s != slot);
        had != self.used.len()
    }

    /// Every finger is gone.
    pub fn all_gone(&mut self) {
        self.cancel();
        self.used.clear();
    }

    /// The finger that `press` waits for and where it went down, if it still does.
    fn waiting(&self, press: u64) -> Option<(TouchSlot, Point<f64, Logical>)> {
        self.waiting.filter(|_| self.press == press)
    }

    /// The time of `press` is up: where to click, if that finger is still held.
    fn due(&mut self, press: u64) -> Option<Point<f64, Logical>> {
        if self.press != press {
            return None;
        }
        let (slot, at) = self.waiting.take()?;
        self.used.push(slot);
        Some(at)
    }
}

impl State {
    /// The window of a listed program at `at`, where a finger held still may click: not on its frame or a menu, and nothing
    /// of ours open over it.
    fn holdable(&self, at: Point<f64, Logical>) -> Option<Window> {
        let patterns = &self.config.touchscreen.hold_right_click;
        let busy = self.lock.locked
            || self.buttons_down > 0
            || self.choosing()
            || self.overview.is_some()
            || self.switcher.is_some()
            || self.displays.is_some();
        if patterns.is_empty() || busy || self.frame_at(at).is_some() {
            return None;
        }
        let hit = self.hit(at)?;
        let Target::Window(window) = hit.target else { return None };
        let app_id = window.toplevel().and_then(|t| windows::app_id_of(t.wl_surface()));
        (!self.in_popup(&hit.surface) && listed(patterns, app_id.as_deref())).then_some(window)
    }

    /// After a finger went down and the program under it was told: waits for a hold, when it is the only finger.
    pub(crate) fn touch_hold_start(&mut self, slot: TouchSlot, at: Point<f64, Logical>) {
        self.touch_hold.cancel();
        if self.fingers.len() != 1 {
            return;
        }
        let Some(window) = self.holdable(at) else { return };
        let press = self.touch_hold.arm(slot, at);
        let added = self.handle.insert_source(Timer::from_duration(LONG_PRESS), move |_, _, state| {
            state.touch_hold_fired(press, &window);
            TimeoutAction::Drop
        });
        if let Err(e) = added {
            eprintln!("zohara-session: a held finger cannot be timed: {e}");
        }
    }

    /// The click goes where the finger went down, so all of it is asked again: the finger still there, the same window
    /// still under it, and no menu that the program opened meanwhile.
    fn touch_hold_fired(&mut self, press: u64, window: &Window) {
        let Some((slot, at)) = self.touch_hold.waiting(press) else { return };
        let menu = self.popup_grab.as_ref().is_some_and(|(_, grab)| !grab.has_ended());
        if menu || !still_held(&self.fingers, slot, at) || self.holdable(at).as_ref() != Some(window) {
            self.touch_hold.cancel();
            return;
        }
        let Some(at) = self.touch_hold.due(press) else { return };
        self.cancel_touches();
        let time = InputTime::now();
        self.pointer_to(at, time);
        self.pointer_button(BTN_RIGHT, ButtonState::Pressed, time);
        self.pointer_button(BTN_RIGHT, ButtonState::Released, time);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(n: u32) -> TouchSlot {
        Some(n).into()
    }

    #[test]
    fn only_a_listed_program_is_clicked_for() {
        let list = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(listed(&list(&["org.example.Editor"]), Some("org.example.Editor")));
        assert!(!listed(&list(&["org.example.Editor"]), Some("org.example.Other")));
        assert!(listed(&list(&["*"]), Some("anything")));
        assert!(!listed(&list(&[]), Some("anything")));
        assert!(!listed(&list(&["*"]), None), "a window that names no program");
    }

    #[test]
    fn a_finger_held_still_is_due_once_and_then_goes_no_further() {
        let mut hold = TouchHold::default();
        let press = hold.arm(slot(0), (100.0, 100.0).into());
        assert!(!hold.moved(slot(0), (111.0, 100.0).into()), "11 points is still held");
        assert_eq!(hold.due(press), Some((100.0, 100.0).into()));
        assert_eq!(hold.due(press), None);
        assert!(hold.moved(slot(0), (300.0, 100.0).into()), "what it does next is not the program's");
        assert!(!hold.moved(slot(1), (300.0, 100.0).into()));
        assert!(hold.lifted(slot(0)));
        assert!(!hold.lifted(slot(0)), "the next finger in that place is an ordinary one");
    }

    #[test]
    fn a_new_finger_in_the_same_place_is_not_the_one_that_clicked() {
        let mut hold = TouchHold::default();
        let press = hold.arm(slot(0), (100.0, 100.0).into());
        assert!(hold.due(press).is_some());
        // its lift never came: the touch screen was switched off under it
        hold.new_finger(slot(1));
        assert!(hold.moved(slot(0), (101.0, 100.0).into()), "another finger changes nothing for it");
        hold.new_finger(slot(0));
        assert!(!hold.moved(slot(0), (300.0, 100.0).into()), "the new finger's movement is the program's");
        assert!(!hold.lifted(slot(0)), "and so is its lift");
    }

    #[test]
    fn a_click_needs_the_one_finger_still_there() {
        let from: Point<f64, Logical> = (100.0, 100.0).into();
        assert!(still_held(&[(slot(0), from)], slot(0), from));
        assert!(still_held(&[(slot(0), (112.0, 100.0).into())], slot(0), from));
        assert!(!still_held(&[], slot(0), from), "lifted: a tap at a screen's edge");
        assert!(!still_held(&[(slot(0), (113.0, 100.0).into())], slot(0), from), "moved on");
        assert!(!still_held(&[(slot(1), from)], slot(0), from), "another finger");
        assert!(!still_held(&[(slot(0), from), (slot(1), from)], slot(0), from), "two fingers");
    }

    #[test]
    fn a_drag_a_second_finger_a_lift_and_an_old_timer_give_no_click() {
        let mut hold = TouchHold::default();
        let press = hold.arm(slot(0), (100.0, 100.0).into());
        hold.moved(slot(0), (100.0, 113.0).into());
        assert_eq!(hold.due(press), None, "13 points is a drag");
        let press = hold.arm(slot(0), (100.0, 100.0).into());
        hold.cancel();
        assert_eq!(hold.due(press), None, "a second finger");
        let press = hold.arm(slot(0), (100.0, 100.0).into());
        assert!(!hold.lifted(slot(0)), "an early lift is a tap, the program's own");
        assert_eq!(hold.due(press), None);
        let old = hold.arm(slot(0), (100.0, 100.0).into());
        hold.arm(slot(0), (200.0, 100.0).into());
        assert_eq!(hold.due(old), None);
        hold.all_gone();
    }
}
