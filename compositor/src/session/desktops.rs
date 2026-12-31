//! Virtual desktops: each window is on one of them, and only those of the one shown are on the screens. A minimised window
//! keeps its desktop; a taskbar lists the windows of all of them, and choosing one goes to its desktop.
//! How many there are, what they are called and whether they come and go by themselves is the [`Layout`]: from the
//! settings file, or from the state file where the person changed the number or a name by hand.

use std::time::{Duration, Instant};

use smithay::{
    desktop::Window,
    reexports::calloop::timer::{TimeoutAction, Timer},
    utils::{IsAlive, Logical, Point, Rectangle},
};

use crate::{animation, animation::Leaving, config, desktop_memory, key_hints, state::State, windows};

/// How many desktops there are when the settings do not say.
pub const DEFAULT: usize = 4;
/// The most desktops there can be.
pub const MOST: usize = 16;
/// The longest name of a desktop, in characters.
pub const MOST_NAME: usize = 24;

/// A name from the settings, a state file or the overview, made safe to show: control characters are taken out, the
/// ends are trimmed and it is kept to [`MOST_NAME`] characters. Empty when nothing is left: the desktop has its number.
pub fn clean_name(raw: &str) -> String {
    let kept: String = raw.chars().filter(|c| !c.is_control()).collect();
    kept.trim().chars().take(MOST_NAME).collect::<String>().trim().to_owned()
}

/// Each name cleaned, and no more than [`MOST`] of them.
pub fn clean_names(raw: &[String]) -> Vec<String> {
    raw.iter().take(MOST).map(|n| clean_name(n)).collect()
}

/// What a desktop is called: its name from the list, else "Desktop" and its number (counted from 1).
pub fn label(names: &[String], desktop: usize) -> String {
    match names.get(desktop) {
        Some(name) if !name.is_empty() => name.clone(),
        _ => format!("Desktop {}", desktop + 1),
    }
}

/// The desktop that Super+BackSpace goes back to: the one shown before, if it is a desktop and not the one shown now.
pub fn back_to(last: Option<usize>, current: usize, count: usize) -> Option<usize> {
    last.filter(|&n| n < count && n != current)
}

/// The desktop next to one, going round at the ends.
pub fn beside(desktop: usize, left: bool, count: usize) -> usize {
    let count = count.max(1);
    (desktop + if left { count - 1 } else { 1 }) % count
}

/// How long a dragged window is held at a side edge before the desktop changes.
const EDGE_DWELL: Duration = Duration::from_millis(700);

/// Where a window's desktop goes when the desktop shown (`current`) is closed: the windows of it go to the one on the
/// left, or, from the first, the second one's join it; the desktops after it come down one.
pub fn closed(current: usize, desktop: usize) -> usize {
    if desktop >= current.max(1) { desktop - 1 } else { desktop }
}

/// The desktops after one is moved from place `from` to place `to`, as the old numbers in their new order. Numbers that
/// are not desktops, and a move to its own place, change nothing.
pub fn reordered(count: usize, from: usize, to: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..count).collect();
    if from < count && to < count {
        let moved = order.remove(from);
        order.insert(to, moved);
    }
    order
}

/// The desktop that a window held at this point goes to: the one before at a left edge, the one after at a right edge.
/// None away from the edges, at an edge shared with another screen, and past the first or last desktop.
pub fn flip_side(
    pos: Point<f64, Logical>,
    screen: Rectangle<i32, Logical>,
    screens: &[Rectangle<i32, Logical>],
    current: usize,
    count: usize,
    edge: f64,
) -> Option<usize> {
    let screen = screen.to_f64();
    let open = |x: f64| !screens.iter().any(|s| s.to_f64().contains((x, pos.y)));
    if pos.x <= screen.loc.x + edge && open(screen.loc.x - 1.0) {
        next_over(true, current, count)
    } else if pos.x >= screen.loc.x + screen.size.w - 1.0 - edge && open(screen.loc.x + screen.size.w) {
        next_over(false, current, count)
    } else {
        None
    }
}

/// The desktop on one side of `current` (`left`: the one before), if there is one: no going round.
pub fn next_over(left: bool, current: usize, count: usize) -> Option<usize> {
    if left { current.checked_sub(1) } else { Some(current + 1).filter(|&n| n < count) }
}

/// The wait at a side edge: it starts when the edge is reached, and fires once until the edge has been left.
#[derive(Debug, Default)]
pub struct EdgeWatch {
    /// The edge being held: true for the left one.
    on: Option<bool>,
    wait: u64,
}

impl EdgeWatch {
    /// The drag is at this edge now (or at none). Returns the number of a new wait to start, if one is to.
    pub fn moved(&mut self, edge: Option<bool>) -> Option<u64> {
        if edge == self.on {
            return None;
        }
        self.on = edge;
        self.wait = self.wait.wrapping_add(1);
        edge.map(|_| self.wait)
    }

    /// Whether the wait that ran out is still the one under way.
    pub fn is_current(&self, wait: u64) -> bool {
        self.on.is_some() && self.wait == wait
    }

    pub fn cancel(&mut self) {
        self.moved(None);
    }
}

/// The desktops in order: a name for each one (empty for its number). `dynamic`: they come and go by themselves.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub names: Vec<String>,
    pub dynamic: bool,
    /// The settings it was made from. None until the settings have been read once.
    pub source: Option<config::Desktops>,
}

impl Layout {
    /// Before the settings are read: the usual desktops, which the first reading replaces.
    pub fn unset() -> Self {
        Self { names: vec![String::new(); DEFAULT], dynamic: false, source: None }
    }

    /// The desktops the settings ask for, or the number and names the state file kept by hand when it was made from these
    /// same settings.
    pub fn start(settings: &config::Desktops, saved: Option<(usize, Vec<String>)>) -> Self {
        let (count, names) = saved.unwrap_or_else(|| (settings.count, settings.names.clone()));
        let names = (0..count).map(|i| names.get(i).cloned().unwrap_or_default()).collect();
        Self { names, dynamic: settings.dynamic, source: Some(settings.clone()) }
    }

    pub fn count(&self) -> usize {
        self.names.len()
    }

    pub fn label(&self, desktop: usize) -> String {
        label(&self.names, desktop)
    }

    /// Whether the strip has a plus that adds a desktop.
    pub fn can_add(&self) -> bool {
        !self.dynamic && self.count() < MOST
    }

    /// Whether a desktop may be removed (by its cross): not the one shown, and not the last one left. An empty one only.
    pub fn can_remove(&self, desktop: usize, shown: usize) -> bool {
        !self.dynamic && self.count() > 1 && desktop < self.count() && desktop != shown
    }
}

/// The desktops kept when they come and go by themselves: each one with windows, the one shown, and one empty desktop
/// after the last of those (when there is room). The entries are the old numbers, or None for a new empty desktop.
/// `occupied` says which desktops have windows.
pub fn kept(occupied: &[bool], shown: usize) -> Vec<Option<usize>> {
    let len = occupied.len().max(shown + 1);
    let busy = |i: usize| occupied.get(i).copied().unwrap_or(false) || i == shown;
    let mut out: Vec<Option<usize>> = (0..len).filter(|&i| busy(i)).map(Some).collect();
    let last = out.last().copied().flatten().unwrap_or(shown);
    if out.len() < MOST {
        // the desktop after the last one, which is there already when it is empty, or else is made
        out.push((last + 1 < len).then_some(last + 1));
    }
    out
}

/// Whether the screens must be filled again after the desktops changed: the one shown changed, or a window that was put
/// away is now on the one shown (its own desktop went, and the one it moved to is the one shown).
pub fn must_show(changed: bool, mut away: impl Iterator<Item = usize>, shown: usize) -> bool {
    changed || away.any(|d| d == shown)
}

/// Where a window's desktop goes when the desktops are remade as `keep` says: its new number, the last one if its own is
/// not kept.
pub fn moved_to(keep: &[Option<usize>], old: usize) -> usize {
    keep.iter().position(|k| *k == Some(old)).unwrap_or(keep.len().max(1) - 1)
}

impl State {
    /// The desktops, as the settings and the state file say them.
    pub fn apply_desktops(&mut self, settings: &config::Desktops) {
        let path = desktop_memory::path();
        let saved = path.as_ref().and_then(|p| desktop_memory::chosen(p, settings));
        // a state file made from other settings is out of date
        if saved.is_none() {
            if let Some(path) = &path {
                desktop_memory::forget(path);
            }
        }
        self.set_layout(Layout::start(settings, saved));
    }

    /// Every window that is alive, once each: on the screens, minimised, or on another desktop.
    fn every_window(&self) -> Vec<Window> {
        let mut out: Vec<Window> = Vec::new();
        for w in self.space.elements().chain(self.minimized.iter()).chain(self.parked.iter()) {
            if w.alive() && !out.contains(w) {
                out.push(w.clone());
            }
        }
        out
    }

    /// Which desktops have a window on them (a minimised one counts; the one shown always has a window on the screens).
    pub fn occupied(&self) -> Vec<bool> {
        let mut busy = vec![false; self.layout.count()];
        for w in self.every_window() {
            if let Some(b) = busy.get_mut(windows::desktop_of(&w)) {
                *b = true;
            }
        }
        if let (true, Some(b)) = (self.space.elements().next().is_some(), busy.get_mut(self.desktop)) {
            *b = true;
        }
        busy
    }

    /// Puts the windows of the desktop shown on the screens and the others away, without a slide.
    pub(crate) fn show_here(&mut self) {
        let here = self.desktop;
        for window in self.every_window() {
            if windows::is_sticky(&window) {
                windows::set_desktop(&window, here);
            }
        }
        let away: Vec<Window> = self.space.elements().filter(|w| windows::desktop_of(w) != here && !windows::is_sticky(w)).cloned().collect();
        for window in away {
            if let Some(at) = self.space.element_location(&window) {
                windows::remember_place(&window, at);
            }
            window.set_activated(false);
            self.space.unmap_elem(&window);
            self.parked.push(window);
        }
        let (back, others): (Vec<Window>, Vec<Window>) = std::mem::take(&mut self.parked).into_iter().partition(|w| windows::desktop_of(w) == here);
        self.parked = others;
        for window in back {
            self.map_back(&window);
        }
        self.focus_top();
        self.send_window_states();
    }

    /// Makes `layout` the desktops. Windows of desktops that go move to the last one left, and nothing is lost.
    pub fn set_layout(&mut self, layout: Layout) {
        let count = layout.count().max(1);
        for window in self.every_window() {
            if windows::desktop_of(&window) >= count {
                windows::set_desktop(&window, count - 1);
            }
        }
        self.last_desktop = self.last_desktop.filter(|&d| d < count);
        let shown = self.desktop.min(count - 1);
        let changed = shown != self.desktop;
        self.desktop = shown;
        self.layout = layout;
        if must_show(changed, self.parked.iter().map(windows::desktop_of), shown) {
            self.show_here();
        }
        self.settle_desktops();
        self.after_layout();
    }

    /// Dynamic desktops: the empty ones that are not shown go, and one empty one is kept at the end. Windows keep theirs.
    pub fn settle_desktops(&mut self) {
        if !self.layout.dynamic || self.layout.count() == 0 {
            return;
        }
        let keep = kept(&self.occupied(), self.desktop);
        let unchanged = keep.len() == self.layout.count() && keep.iter().enumerate().all(|(n, k)| *k == Some(n));
        if unchanged {
            return;
        }
        for window in self.every_window() {
            let to = moved_to(&keep, windows::desktop_of(&window));
            windows::set_desktop(&window, to);
        }
        self.last_desktop = self.last_desktop.and_then(|d| keep.iter().position(|k| *k == Some(d)));
        self.desktop = moved_to(&keep, self.desktop);
        self.layout.names = keep.iter().map(|k| k.and_then(|o| self.layout.names.get(o).cloned()).unwrap_or_default()).collect();
        self.overview_renumber(&keep);
        self.after_layout();
    }

    /// Tells the taskbars and an open overview about the desktops as they are now.
    fn after_layout(&mut self) {
        self.sync_workspaces_layout();
        if self.overview.is_some() {
            let chosen = self.overview_mark();
            self.overview_relayout(None, None, chosen);
        }
        self.send_window_states();
    }

    /// Keeps the number and names the person chose by hand, for the next start.
    fn save_layout(&self) {
        let (Some(path), Some(settings)) = (desktop_memory::path(), self.layout.source.as_ref()) else { return };
        if let Err(e) = desktop_memory::remember(&path, self.layout.count(), &self.layout.names, settings) {
            eprintln!("zohara-session: desktops not remembered: {e}");
        }
    }

    /// The overview's plus: a new desktop at the end, and the strip is laid out again.
    pub fn add_desktop(&mut self) {
        if !self.layout.can_add() {
            return;
        }
        let mut names = self.layout.names.clone();
        names.push(String::new());
        eprintln!("overview: desktop added, {} in all", names.len());
        self.set_layout(Layout { names, ..self.layout.clone() });
        self.save_layout();
    }

    /// The overview's cross on an empty desktop: it goes, and the ones after it come down one.
    pub fn remove_desktop(&mut self, desktop: usize) {
        if !self.layout.can_remove(desktop, self.desktop) || self.occupied().get(desktop).copied().unwrap_or(true) {
            return;
        }
        for window in self.every_window() {
            let d = windows::desktop_of(&window);
            if d > desktop {
                windows::set_desktop(&window, d - 1);
            }
        }
        self.last_desktop = self.last_desktop.and_then(|d| match d.cmp(&desktop) {
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(d - 1),
            std::cmp::Ordering::Less => Some(d),
        });
        if self.desktop > desktop {
            self.desktop -= 1;
        }
        let mut names = self.layout.names.clone();
        names.remove(desktop);
        eprintln!("overview: desktop {desktop} removed, {} left", names.len());
        self.set_layout(Layout { names, ..self.layout.clone() });
        self.save_layout();
    }

    /// Gives a desktop a name typed by hand; an empty name gives it its number back.
    pub fn name_desktop(&mut self, desktop: usize, typed: &str) {
        if desktop >= self.layout.count() {
            return;
        }
        self.layout.names[desktop] = clean_name(typed);
        self.after_layout();
        self.save_layout();
    }

    pub fn switch_desktop(&mut self, to: usize) {
        self.switch_desktop_towards(to, None);
    }

    /// Changes desktop. `right` is the way the key pointed, if the caller knows it: true when the new windows come in
    /// from the right. Without it, a higher desktop comes from the right.
    pub fn switch_desktop_towards(&mut self, to: usize, right: Option<bool>) {
        self.change_desktop(to, right, &[]);
    }

    /// The change of desktop. `carried` are windows in the person's hand: they stay on the screens and go along.
    fn change_desktop(&mut self, to: usize, right: Option<bool>, carried: &[Window]) {
        if to >= self.layout.count() || to == self.desktop {
            return;
        }
        // a menu goes with its window; something being dragged stays in the hand, so nothing changes under it
        self.dismiss_popups();
        self.close_window_menu();
        self.close_switcher();
        self.close_overview();
        let held = self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) || self.seat.get_touch().is_some_and(|t| t.is_grabbed());
        if held && carried.is_empty() {
            return;
        }
        carried.iter().for_each(|w| windows::set_desktop(w, to));
        let right = right.unwrap_or(to > self.desktop);
        let animate = self.animations_on();
        // the cube turns whole desktops; a window in the hand goes along flat
        let cube = animate && carried.is_empty() && self.config.desktops.switch_style == config::SwitchStyle::Cube;
        let slide = animate && !cube;
        let length = animation::duration();
        // a slide still under way goes on from where it is; the windows of the desktop before that had left are not drawn
        let before = std::mem::take(&mut self.sliding);
        // where the fingers of a swipe left the desktops, as a share of a screen's width
        let dragged = std::mem::take(&mut self.gesture.slide_start);
        self.leaving.retain(|l| l.sideways.is_none());
        // a window on every desktop comes along
        self.space.elements().chain(self.minimized.iter()).filter(|w| windows::is_sticky(w)).for_each(|w| windows::set_desktop(w, to));
        let out: Vec<Window> = self.space.elements().filter(|w| !windows::is_sticky(w) && !carried.contains(w)).cloned().collect();
        let mut gone = Vec::new();
        for window in out {
            if let Some(at) = self.space.element_location(&window) {
                let from = before.iter().find(|(w, _)| *w == window).and_then(|(_, s)| s.now(length)).unwrap_or(0);
                let sideways = (slide && !windows::is_still(&window)).then(|| self.screen_of(&window)).flatten().map(|screen| {
                    let (to_x, _) = animation::slide_span(screen.size.w, right);
                    let from = from + (dragged * f64::from(screen.size.w)).round() as i32;
                    animation::Sideways { from, to: to_x, screen, since: Instant::now() }
                });
                windows::remember_place(&window, at);
                window.set_activated(false);
                self.space.unmap_elem(&window);
                if let Some(sideways) = sideways {
                    gone.push(Leaving { window: window.clone(), at, since: Instant::now(), sideways: Some(sideways) });
                }
                self.parked.push(window);
            }
        }
        // drawn from the front, while the windows are listed from the back
        self.leaving.extend(gone.into_iter().rev());
        self.last_desktop = Some(self.desktop);
        self.cube = cube.then(|| crate::cube::Turn { from: self.desktop, right, since: Instant::now(), start: dragged.abs().min(1.0) });
        self.desktop = to;
        let (back, others): (Vec<Window>, Vec<Window>) = std::mem::take(&mut self.parked).into_iter().partition(|w| windows::desktop_of(w) == to);
        self.parked = others;
        for window in back {
            self.map_back(&window);
            let slide = slide && !windows::is_still(&window);
            if slide || cube {
                // it slides in as it is, without fading
                animation::settle(&window);
            }
            if let Some(screen) = self.screen_of(&window).filter(|_| slide) {
                let (_, from_x) = animation::slide_span(screen.size.w, right);
                let from = from_x + (dragged * f64::from(screen.size.w)).round() as i32;
                self.sliding.push((window.clone(), animation::Sideways { from, to: 0, screen, since: Instant::now() }));
            }
        }
        self.focus_top();
        self.send_window_states();
        // dynamic desktops: the empty ones left go, and the number of the one shown may change with them
        self.settle_desktops();
        if self.config.notices.desktop {
            let name = self.layout.label(self.desktop);
            self.spawn(&format!("exec zohara-shell --notice desktop {}", key_hints::quote(&name)));
        }
    }

    /// A new desktop, and the screens go to it. Dynamic desktops have their empty one at the end already.
    pub fn new_desktop(&mut self) {
        self.dismiss_popups();
        if self.something_held() {
            return;
        }
        if !self.layout.dynamic {
            if !self.layout.can_add() {
                return;
            }
            self.add_desktop();
        } else if self.occupied().last() != Some(&false) {
            // all 16 are in use: there is no empty one to go to
            return;
        }
        self.switch_desktop(self.layout.count() - 1);
    }

    /// Closes the desktop shown. Its windows go to the one beside it, and none is closed. See [`closed`].
    pub fn close_desktop(&mut self) {
        let gone = self.desktop;
        self.dismiss_popups();
        if self.layout.count() < 2 || self.something_held() {
            return;
        }
        self.close_window_menu();
        self.close_switcher();
        self.close_overview();
        // nothing is left sliding from a change still under way
        self.sliding.clear();
        self.leaving.retain(|l| l.sideways.is_none());
        let front: Vec<Window> = self.space.elements().cloned().collect();
        for window in self.every_window() {
            let to = closed(gone, windows::desktop_of(&window));
            windows::set_desktop(&window, to);
        }
        self.last_desktop = self.last_desktop.filter(|&d| d != gone).map(|d| closed(gone, d));
        self.desktop = gone.saturating_sub(1);
        let mut names = self.layout.names.clone();
        names.remove(gone);
        self.show_here();
        // the windows that were in front stay in front of those that joined them
        front.iter().filter(|w| windows::desktop_of(w) == self.desktop).for_each(|w| self.space.raise_element(w, false));
        self.focus_top();
        eprintln!("desktops: closed {gone}, {} left", names.len());
        self.set_layout(Layout { names, ..self.layout.clone() });
        self.save_layout();
    }

    /// A desktop dragged in the overview's strip to the place of another: its name and windows go with it.
    pub fn move_desktop(&mut self, from: usize, to: usize) {
        let count = self.layout.count();
        if from == to || from >= count || to >= count {
            return;
        }
        let order = reordered(count, from, to);
        let new = |old: usize| order.iter().position(|&o| o == old).unwrap_or(old);
        for window in self.every_window() {
            let d = new(windows::desktop_of(&window));
            windows::set_desktop(&window, d);
        }
        self.desktop = new(self.desktop);
        self.last_desktop = self.last_desktop.map(new);
        let names = order.iter().map(|&old| self.layout.names[old].clone()).collect();
        self.overview_renumber(&order.iter().map(|&old| Some(old)).collect::<Vec<_>>());
        eprintln!("overview: desktop moved {from} to {to}");
        self.set_layout(Layout { names, ..self.layout.clone() });
        self.save_layout();
    }

    /// Goes to desktop `to` with the window that is being dragged, and its dialogs.
    fn carry_to_desktop(&mut self, window: &Window, to: usize) {
        if to >= self.layout.count() || to == self.desktop {
            return;
        }
        let family = self.family_of(window);
        eprintln!("desktops: window carried to {to}");
        self.change_desktop(to, Some(to > self.desktop), &family);
        // the windows that came onto the screens were put above it
        self.focus_window(window);
    }

    /// A window is being dragged from `from` and is at `at` now: held at a side edge it goes to the next desktop, with
    /// `[windows] drag_to_desktop`.
    pub fn edge_flip(&mut self, window: &Window, from: Point<f64, Logical>, at: Point<f64, Logical>, finger: bool) {
        let to = self.flip_target(window, from, at, finger);
        let left = to.map(|to| to < self.desktop);
        let Some(wait) = self.edge_watch.moved(left) else { return };
        let Some(left) = left else { return };
        let window = window.clone();
        let added = self.handle.insert_source(Timer::from_duration(EDGE_DWELL), move |_, _, state| {
            // still in the hand: not minimised, or made large by a key, while it was held there
            let held = window.alive() && state.space.element_location(&window).is_some() && windows::mode(&window) == windows::Mode::Normal;
            if state.edge_watch.is_current(wait) && !state.lock.locked && held {
                // asked now, not when the wait began: dynamic desktops renumber when a window closes meanwhile
                if let Some(to) = next_over(left, state.desktop, state.layout.count()) {
                    state.carry_to_desktop(&window, to);
                }
            }
            TimeoutAction::Drop
        });
        if let Err(e) = added {
            eprintln!("zohara-session: a window cannot be dragged to another desktop: {e}");
        }
    }

    fn flip_target(&self, window: &Window, from: Point<f64, Logical>, at: Point<f64, Logical>, finger: bool) -> Option<usize> {
        if !self.config.windows.drag_to_desktop || windows::is_pip(window) || !self.drop_begins(window, from, at) {
            return None;
        }
        let screen = self.space.output_geometry(&self.output_at(at)?)?;
        let screens: Vec<_> = self.space.outputs().filter_map(|o| self.space.output_geometry(o)).collect();
        let edge = if finger { windows::EDGE_FINGER } else { windows::EDGE_POINTER };
        flip_side(at, screen, &screens, self.desktop, self.layout.count(), edge)
    }

    fn something_held(&self) -> bool {
        self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) || self.seat.get_touch().is_some_and(|t| t.is_grabbed())
    }

    /// The window and the dialogs under it, however deep, shown, minimised or on another desktop. They move together.
    /// A modal dialog takes its parent with it (and that one's, when it is modal too): the family is that of the parent.
    pub fn family_of(&self, window: &Window) -> Vec<Window> {
        let root = windows::follow(window.clone(), windows::MOST_CHAIN, |w| self.parent_window(w).filter(|_| windows::is_modal(w)));
        let mut family = vec![root.clone()];
        family.extend(windows::below(&root, &self.every_window(), |w| self.parent_window(w)));
        family
    }

    /// Moves a window and its dialogs to another desktop, and with `follow` goes there with it. A modal dialog or any
    /// other dialog of the window goes too; on every desktop goes off for all of them.
    pub fn send_to_desktop(&mut self, window: &Window, to: usize, follow: bool) {
        if to >= self.layout.count() || to == self.desktop {
            return;
        }
        self.dismiss_popups();
        let family = self.family_of(window);
        let mut shown = false;
        for w in &family {
            shown |= self.send_one(w, to);
        }
        if follow {
            self.switch_desktop(to);
            self.focus_window(window);
        } else {
            if shown {
                self.focus_top();
            }
            self.send_window_states();
            self.settle_desktops();
        }
    }

    /// Puts a window on every desktop, or back on one, with its dialogs. A dialog of it that waits on another desktop is
    /// put on the screens at once.
    pub fn set_on_all_desktops(&mut self, window: &Window, on: bool) {
        let family = self.family_of(window);
        for w in &family {
            windows::set_sticky(w, on);
        }
        if on && family.iter().any(|w| self.parked.contains(w)) {
            self.show_here();
        }
    }

    /// Puts one window on desktop `to`, from the screens, from minimised or from another desktop. Returns whether it was
    /// on the screens (so that the keyboard has to look for another window).
    fn send_one(&mut self, window: &Window, to: usize) -> bool {
        windows::set_sticky(window, false);
        // a minimised window has no place on a screen: only its desktop changes, and it stays minimised
        if self.minimized.contains(window) {
            windows::set_desktop(window, to);
            return false;
        }
        let Some(at) = self.space.element_location(window) else {
            // on another desktop already: it moves to `to` and waits there
            windows::set_desktop(window, to);
            return false;
        };
        windows::remember_place(window, at);
        windows::set_desktop(window, to);
        window.set_activated(false);
        self.space.unmap_elem(window);
        self.parked.push(window.clone());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn closing_a_desktop_moves_its_windows_left_and_from_the_first_takes_the_second_in() {
        let all = |current| (0..3).map(|d| closed(current, d)).collect::<Vec<_>>();
        assert_eq!(all(0), [0, 0, 1]);
        assert_eq!(all(1), [0, 0, 1]);
        assert_eq!(all(2), [0, 1, 1]);
        assert_eq!(closed(0, 0), 0, "a single desktop is left as it is");
    }

    #[test]
    fn a_desktop_moved_takes_its_place_and_the_others_close_up() {
        assert_eq!(reordered(4, 0, 2), [1, 2, 0, 3]);
        assert_eq!(reordered(4, 3, 1), [0, 3, 1, 2]);
        for (from, to) in [(2, 2), (4, 0), (0, 4)] {
            assert_eq!(reordered(4, from, to), [0, 1, 2, 3], "{from} to {to}");
        }
        // where an old desktop went, which is what its windows, the one shown and the last one follow
        let order = reordered(4, 0, 2);
        let new: Vec<usize> = (0..4).map(|old| order.iter().position(|&o| o == old).unwrap()).collect();
        assert_eq!(new, [2, 0, 1, 3]);
    }

    #[test]
    fn the_desktop_over_an_edge_does_not_go_round() {
        assert_eq!(next_over(true, 2, 4), Some(1));
        assert_eq!(next_over(false, 2, 4), Some(3));
        assert_eq!(next_over(true, 0, 4), None);
        assert_eq!(next_over(false, 3, 4), None);
        assert_eq!(next_over(false, 5, 2), None, "the desktops became fewer during the wait");
    }

    #[test]
    fn only_an_outer_side_edge_with_a_desktop_beyond_it_flips() {
        let screen = Rectangle::<i32, Logical>::new((0, 0).into(), (1280, 800).into());
        let second = Rectangle::<i32, Logical>::new((1280, 0).into(), (1280, 800).into());
        let at = |x: f64, screens: &[Rectangle<i32, Logical>], current, edge| flip_side((x, 400.0).into(), screen, screens, current, 4, edge);
        let one = [screen];
        assert_eq!(at(0.0, &one, 1, 2.0), Some(0));
        assert_eq!(at(1279.0, &one, 1, 2.0), Some(2));
        assert_eq!(at(640.0, &one, 1, 2.0), None);
        assert_eq!(at(1279.0, &[screen, second], 1, 2.0), None, "a way through to the next screen");
        assert_eq!(at(0.0, &one, 0, 2.0), None, "no going round from the first");
        assert_eq!(at(1279.0, &one, 3, 2.0), None, "nor from the last");
        assert_eq!(at(20.0, &one, 1, 2.0), None);
        assert_eq!(at(20.0, &one, 1, 24.0), Some(0), "a finger has a wider margin");
    }

    #[test]
    fn the_wait_at_an_edge_is_started_once_and_an_old_one_does_nothing() {
        let mut watch = EdgeWatch::default();
        let wait = watch.moved(Some(true)).unwrap();
        assert_eq!(watch.moved(Some(true)), None, "still there: no second wait, so it fires once");
        assert!(watch.is_current(wait));
        assert_eq!(watch.moved(None), None);
        assert!(!watch.is_current(wait), "let go of the edge");
        let again = watch.moved(Some(true)).unwrap();
        assert!(watch.is_current(again) && !watch.is_current(wait));
        watch.cancel();
        assert!(!watch.is_current(again));
    }

    #[test]
    fn a_desktop_is_named_or_numbered() {
        let names = names(&["Work", "", "Home"]);
        assert_eq!(label(&names, 0), "Work");
        assert_eq!(label(&names, 1), "Desktop 2", "an empty name is the number");
        assert_eq!(label(&names, 2), "Home");
        assert_eq!(label(&names, 3), "Desktop 4");
        assert_eq!(label(&[], 0), "Desktop 1");
    }

    #[test]
    fn names_lose_control_characters_and_are_kept_short() {
        assert_eq!(clean_name("  Work\u{7}\nnow  "), "Worknow");
        assert_eq!(clean_name("\u{1b}[31m"), "[31m");
        assert_eq!(clean_name("   "), "");
        assert_eq!(clean_name(&"x".repeat(40)).chars().count(), MOST_NAME);
        assert_eq!(clean_names(&vec!["a".to_owned(); MOST + 5]).len(), MOST);
    }

    #[test]
    fn the_last_desktop_is_one_that_was_shown_and_is_not_now() {
        assert_eq!(back_to(Some(2), 0, 4), Some(2));
        assert_eq!(back_to(Some(0), 0, 4), None, "the one shown now");
        assert_eq!(back_to(None, 1, 4), None, "nothing shown before");
        assert_eq!(back_to(Some(5), 1, 4), None, "a desktop that is gone");
        assert_eq!(back_to(Some(9), 1, 12), Some(9), "more desktops than four");
    }

    #[test]
    fn the_desktops_go_round_for_any_number() {
        assert_eq!(beside(0, false, 4), 1);
        assert_eq!(beside(0, true, 4), 3);
        assert_eq!(beside(3, false, 4), 0);
        assert_eq!(beside(15, false, 16), 0);
        assert_eq!(beside(0, true, 1), 0, "one desktop stays where it is");
    }

    #[test]
    fn the_settings_say_how_many_and_the_state_file_wins_only_for_its_own_settings() {
        let settings = config::Desktops { count: 6, names: names(&["Mail"]), dynamic: false, switch_style: Default::default(), overview_strip: Default::default(), cube_side_panel: true };
        let plain = Layout::start(&settings, None);
        assert_eq!(plain.count(), 6);
        assert_eq!(plain.names, names(&["Mail", "", "", "", "", ""]));
        let kept = Layout::start(&settings, Some((2, names(&["A", "B"]))));
        assert_eq!(kept.names, names(&["A", "B"]));
        let dynamic = Layout::start(&config::Desktops { dynamic: true, ..settings.clone() }, None);
        assert!(dynamic.dynamic && !dynamic.can_add() && !dynamic.can_remove(0, 1));
        assert!(plain.can_add() && plain.can_remove(0, 1) && !plain.can_remove(1, 1), "the one shown stays");
        assert!(!Layout::start(&config::Desktops { count: 1, ..settings }, None).can_remove(0, 0), "the last one stays");
    }

    #[test]
    fn dynamic_desktops_keep_the_busy_ones_the_one_shown_and_one_empty_at_the_end() {
        // desktop 1 and 3 have windows, 0 is shown: 0, 1, 3 and an empty one after 3 (made, as there is none)
        let busy = [false, true, false, true];
        assert_eq!(kept(&busy, 0), vec![Some(0), Some(1), Some(3), None]);
        // nothing busy, the first shown: it and one empty after it
        assert_eq!(kept(&[false, false, false, false], 0), vec![Some(0), Some(1)]);
        // the empty one in the middle goes when nothing is on it and it is not shown
        assert_eq!(kept(&[true, false, true], 2), vec![Some(0), Some(2), None]);
        assert_eq!(kept(&[true, false, false, true], 0), vec![Some(0), Some(3), None], "the empty ones between go");
        // a new desktop is made at the end when the last one is busy
        assert_eq!(kept(&[true, true], 1), vec![Some(0), Some(1), None]);
        // a full set of busy desktops makes no new one
        let full = vec![true; MOST];
        assert_eq!(kept(&full, 0).len(), MOST);
    }

    #[test]
    fn a_window_that_moved_to_the_shown_desktop_is_put_back_on_the_screens() {
        // four desktops become two while the second is shown: a window of the fourth is now on the second
        assert!(must_show(false, [1].into_iter(), 1));
        assert!(!must_show(false, [0, 2].into_iter(), 1), "nothing of the one shown was put away");
        assert!(must_show(true, std::iter::empty(), 0));
    }

    #[test]
    fn a_window_follows_its_desktop_when_the_desktops_are_remade() {
        let keep = kept(&[true, false, true], 2);
        assert_eq!(moved_to(&keep, 0), 0);
        assert_eq!(moved_to(&keep, 2), 1);
        assert_eq!(moved_to(&keep, 9), keep.len() - 1, "a desktop that is gone goes to the last one left");
    }
}
