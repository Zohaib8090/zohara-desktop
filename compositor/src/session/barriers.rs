//! Frame pacing for programs that ask for it: `wp-fifo-v1` (a commit waits until the picture before it has been shown)
//! and `wp-commit-timing-v1` (a commit waits until its time). Smithay holds the commits; a fifo barrier is noted when a
//! picture with it is sent to a screen and let go when that picture is shown (or at once when nothing changed), times are
//! let go by a sweep while any barrier is held, and the held commits are then applied (`blocker_cleared`). The sweep
//! lets go of a fifo barrier that has waited `PATIENCE` sweeps (hidden, minimised, not mapped yet, screens off), so that
//! no program is blocked for ever. It stops when nothing is held. A destroyed surface lets go of all of its barriers.

use std::time::Duration;

use smithay::{
    desktop::{PopupManager, layer_map_for_output},
    input::pointer::CursorImageStatus,
    output::Output,
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        wayland_server::{Client, Resource, protocol::wl_surface::WlSurface},
    },
    utils::{Clock, Monotonic, Time},
    wayland::{
        commit_timing::{CommitTimerBarrierState, CommitTimerBarrierStateUserData, CommitTimerStateUserData},
        compositor::{Barrier, CompositorHandler, TraversalAction, with_states, with_surface_tree_downward},
        fifo::{FifoBarrierCachedState, FifoCachedState},
    },
};

use crate::state::State;

/// How often the sweep looks while a barrier is held.
pub const SWEEP: Duration = Duration::from_millis(8);
/// Sweeps a fifo barrier may wait for its picture to be shown (about 100 ms) before it is let go anyway.
pub const PATIENCE: u32 = 12;

/// The fifo barrier a picture on its way to a screen holds, and that screen.
type Drawn<S> = Option<(S, Barrier)>;

/// A surface that has used a barrier.
struct Held {
    surface: WlSurface,
    /// Sweeps since the last barrier was let go.
    waited: u32,
    #[cfg_attr(not(feature = "drm"), allow(dead_code))]
    drawn: Drawn<Output>,
}

/// The clock commit times are read against, and the surfaces that hold barriers.
pub struct Barriers {
    clock: Clock<Monotonic>,
    /// Whether a sweep is scheduled.
    sweeping: bool,
    held: Vec<Held>,
}

impl Barriers {
    pub fn new() -> Self {
        Self { clock: Clock::new(), sweeping: false, held: Vec::new() }
    }

    pub fn now(&self) -> Time<Monotonic> {
        self.clock.now()
    }
}

impl Default for Barriers {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether a fifo barrier is let go by the sweep: when it has waited too long.
pub fn let_go_by_sweep(waited: u32) -> bool {
    waited > PATIENCE
}

/// A picture with the surface was sent to `screen`, while the surface's fifo barrier was `current`. A barrier already on
/// its way to a screen stays with that one: else two screens taking turns could keep replacing each other's note.
#[cfg(any(feature = "drm", test))]
fn note<S>(drawn: &mut Drawn<S>, screen: S, current: Option<Barrier>) {
    if !on_its_way(drawn, current.as_ref()) {
        *drawn = current.map(|barrier| (screen, barrier));
    }
}

#[cfg(any(feature = "drm", test))]
fn on_its_way<S>(drawn: &Drawn<S>, current: Option<&Barrier>) -> bool {
    drawn.as_ref().is_some_and(|(_, barrier)| Some(barrier) == current)
}

/// `screen` has shown its picture: the barrier that was in it, if any.
#[cfg(any(feature = "drm", test))]
fn shown<S: PartialEq>(drawn: &mut Drawn<S>, screen: &S) -> Option<Barrier> {
    drawn.take_if(|(s, _)| s == screen).map(|(_, barrier)| barrier)
}

#[cfg(feature = "drm")]
fn current_fifo(surface: &WlSurface) -> Option<Barrier> {
    with_states(surface, |s| s.cached_state.get::<FifoBarrierCachedState>().current().barrier.clone())
}

/// Signals a noted fifo barrier. A newer one of the same surface stays.
#[cfg(feature = "drm")]
fn let_go(surface: &WlSurface, barrier: &Barrier) {
    with_states(surface, |s| {
        s.cached_state.get::<FifoBarrierCachedState>().current().barrier.take_if(|b| b == barrier);
    });
    barrier.signal();
}

/// Signals every time of a surface, however far off. Returns whether there was any.
fn signal_every_time(timers: &mut CommitTimerBarrierState) -> bool {
    let mut any = false;
    while let Some(next) = timers.next_deadline() {
        any |= timers.signal_until(next);
    }
    any
}

/// Signals all barriers of a surface that is going away. Returns whether there was any.
fn release_all(surface: &WlSurface) -> bool {
    with_states(surface, |s| {
        let mut fifo = s.cached_state.get::<FifoBarrierCachedState>();
        // pending still has the last one set, also when its commit is not applied yet
        let barriers = [fifo.pending().barrier.take(), fifo.current().barrier.take()];
        let mut any = false;
        for barrier in barriers.into_iter().flatten() {
            barrier.signal();
            any = true;
        }
        if let Some(timers) = s.data_map.get::<CommitTimerBarrierStateUserData>() {
            any |= signal_every_time(&mut timers.lock().unwrap());
        }
        any
    })
}

/// Signals one surface's barriers: the times that have come, and the fifo barrier when `fifo` says so. Returns whether
/// any was signalled.
fn release(surface: &WlSurface, now: Time<Monotonic>, fifo: bool) -> bool {
    with_states(surface, |s| {
        let mut signalled = false;
        if fifo {
            if let Some(b) = s.cached_state.get::<FifoBarrierCachedState>().current().barrier.take() {
                b.signal();
                signalled = true;
            }
        }
        if let Some(timer) = s.data_map.get::<CommitTimerBarrierStateUserData>() {
            signalled |= timer.lock().unwrap().signal_until(now);
        }
        signalled
    })
}

/// Whether the surface holds a barrier now.
fn holds(surface: &WlSurface) -> bool {
    with_states(surface, |s| {
        s.cached_state.get::<FifoBarrierCachedState>().current().barrier.is_some()
            || s.data_map.get::<CommitTimerBarrierStateUserData>().is_some_and(|t| t.lock().unwrap().next_deadline().is_some())
    })
}

/// Whether the commit being made asks for a barrier or a time. Read before Smithay's own hooks take it.
fn asks(surface: &WlSurface) -> bool {
    with_states(surface, |s| {
        let fifo = *s.cached_state.get::<FifoCachedState>().pending();
        fifo.set_barrier || fifo.wait_barrier || s.data_map.get::<CommitTimerStateUserData>().is_some_and(|t| t.borrow().timestamp.is_some())
    })
}

/// A surface with everything hung from it: its subsurfaces and its popups. These may use fifo too.
pub fn tree_of(root: &WlSurface) -> Vec<WlSurface> {
    let mut out = Vec::new();
    let popups = PopupManager::popups_for_surface(root).map(|(popup, _)| popup.wl_surface().clone());
    for top in std::iter::once(root.clone()).chain(popups) {
        with_surface_tree_downward(&top, (), |_, _, _| TraversalAction::DoChildren(()), |s, _, _| out.push(s.clone()), |_, _, _| true);
    }
    out
}

impl State {
    /// A commit is being made. A held commit never reaches `commit`, so the sweep is started from here (a hook added to
    /// every new surface, before Smithay's own).
    pub fn note_barrier_request(&mut self, surface: &WlSurface) {
        if asks(surface) {
            self.watch_barrier(surface);
        }
    }

    /// A commit was applied: if it left a barrier held, the sweep runs.
    pub fn note_barrier_commit(&mut self, surface: &WlSurface) {
        if holds(surface) {
            self.watch_barrier(surface);
        }
    }

    /// A surface is destroyed. A synchronized subsurface's commit waits inside its parent's: without this the parent's
    /// window would be frozen for ever.
    pub fn barrier_surface_destroyed(&mut self, surface: &WlSurface) {
        if !release_all(surface) {
            return;
        }
        if let Some(client) = surface.client() {
            // after the surface is gone, not in the middle of destroying it
            self.handle.insert_idle(move |state| state.apply_cleared(vec![client]));
        }
    }

    fn watch_barrier(&mut self, surface: &WlSurface) {
        if !self.barriers.held.iter().any(|h| &h.surface == surface) {
            self.barriers.held.push(Held { surface: surface.clone(), waited: 0, drawn: None });
        }
        if self.barriers.sweeping {
            return;
        }
        let added = self.handle.insert_source(Timer::from_duration(SWEEP), |_, _, state| state.sweep_barriers());
        match added {
            Ok(_) => self.barriers.sweeping = true,
            Err(e) => eprintln!("zohara-session: frame pacing barriers may wait: {e}"),
        }
    }

    /// Applies the commits of these programs that waited for a barrier signalled just now.
    pub fn apply_cleared(&mut self, clients: Vec<Client>) {
        let dh = self.display_handle.clone();
        for client in clients {
            self.client_compositor_state(&client).blocker_cleared(self, &dh);
        }
    }

    /// A picture was sent to a screen: the fifo barriers now in it are noted, to be let go when it is shown.
    #[cfg(feature = "drm")]
    pub fn note_drawn_on(&mut self, output: &Output) {
        if self.barriers.held.is_empty() {
            return;
        }
        let drawn = self.surfaces_on(output);
        for held in &mut self.barriers.held {
            if held.surface.is_alive() && drawn.contains(&held.surface) {
                note(&mut held.drawn, output.clone(), current_fifo(&held.surface));
            }
        }
    }

    /// A screen has shown the picture sent to it: the barriers noted for it are let go, and the times that have come.
    #[cfg(feature = "drm")]
    pub fn release_shown_on(&mut self, output: &Output) {
        if self.barriers.held.is_empty() {
            return;
        }
        let now = self.barriers.clock.now();
        let mut clients = Vec::new();
        for held in &mut self.barriers.held {
            if !held.surface.is_alive() {
                continue;
            }
            let mut signalled = release(&held.surface, now, false);
            if let Some(barrier) = shown(&mut held.drawn, output) {
                let_go(&held.surface, &barrier);
                held.waited = 0;
                signalled = true;
            }
            if signalled {
                clients.extend(held.surface.client());
            }
        }
        self.apply_cleared(clients);
    }

    /// Nothing changed on a screen, so no picture was sent: what its surfaces committed is what it shows already. A
    /// barrier in a picture still on its way waits for that one.
    #[cfg(feature = "drm")]
    pub fn release_unchanged_on(&mut self, output: &Output) {
        if self.barriers.held.is_empty() {
            return;
        }
        let now = self.barriers.clock.now();
        let drawn = self.surfaces_on(output);
        let mut clients = Vec::new();
        for held in &mut self.barriers.held {
            if held.surface.is_alive()
                && drawn.contains(&held.surface)
                && !on_its_way(&held.drawn, current_fifo(&held.surface).as_ref())
                && release(&held.surface, now, true)
            {
                held.waited = 0;
                clients.extend(held.surface.client());
            }
        }
        self.apply_cleared(clients);
    }

    /// The surfaces drawn on this screen, with their subsurfaces and popups: the lock program's while locked, else the
    /// windows, layer surfaces and drag icon; and the pointer's own picture.
    pub fn surfaces_on(&self, output: &Output) -> Vec<WlSurface> {
        let mut out = Vec::new();
        let area = self.space.output_geometry(output).map(|g| g.to_f64());
        let on_screen = |at| area.is_some_and(|g| g.contains(at));
        if let CursorImageStatus::Surface(cursor) = &self.cursor_status {
            if !self.idle.pointer_hidden && on_screen(self.pointer_location) {
                out.extend(tree_of(cursor));
            }
        }
        if self.lock.locked {
            if let Some(surface) = self.lock_surface_on(output) {
                out.extend(tree_of(&surface));
            }
            return out;
        }
        if let Some(icon) = self.drag_icon.as_ref().filter(|i| on_screen(i.at)) {
            out.extend(tree_of(&icon.surface));
        }
        for window in self.space.elements_for_output(output) {
            if let Some(toplevel) = window.toplevel() {
                out.extend(tree_of(toplevel.wl_surface()));
            }
        }
        for layer in layer_map_for_output(output).layers() {
            out.extend(tree_of(layer.wl_surface()));
        }
        out
    }

    /// One sweep. Keeps going while a barrier is held, and stops after the last one.
    fn sweep_barriers(&mut self) -> TimeoutAction {
        let now = self.barriers.clock.now();
        self.barriers.held.retain(|h| h.surface.is_alive());
        let mut clients = Vec::new();
        for held in &mut self.barriers.held {
            held.waited += 1;
            if release(&held.surface, now, let_go_by_sweep(held.waited)) {
                held.waited = 0;
                clients.extend(held.surface.client());
            }
        }
        // applying a commit may leave the next barrier: it is looked for after this
        self.apply_cleared(clients);
        self.barriers.held.retain(|h| h.surface.is_alive() && holds(&h.surface));
        if self.barriers.held.is_empty() {
            self.barriers.sweeping = false;
            TimeoutAction::Drop
        } else {
            TimeoutAction::ToDuration(SWEEP)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_waits_longer_than_the_patience() {
        assert!(!let_go_by_sweep(1) && !let_go_by_sweep(PATIENCE));
        assert!(let_go_by_sweep(PATIENCE + 1));
        // about 100 ms: a sweep every 8 ms
        assert!(SWEEP * PATIENCE <= Duration::from_millis(120));
    }

    #[test]
    fn a_barrier_is_let_go_only_by_the_screen_whose_picture_it_was_in() {
        let (first, newer) = (Barrier::new(false), Barrier::new(false));
        let mut drawn = None;
        // committed after the picture was sent: that picture's flip lets nothing go
        assert_eq!(shown(&mut drawn, &1), None);
        note(&mut drawn, 1, Some(first.clone()));
        // a second screen does not take it over
        note(&mut drawn, 2, Some(first.clone()));
        assert!(on_its_way(&drawn, Some(&first)) && !on_its_way(&drawn, Some(&newer)));
        assert_eq!(shown(&mut drawn, &2), None);
        assert_eq!(shown(&mut drawn, &1), Some(first.clone()));
        assert_eq!(shown(&mut drawn, &1), None);
        // a newer barrier replaces the note, and none clears it
        note(&mut drawn, 1, Some(first));
        note(&mut drawn, 2, Some(newer.clone()));
        assert_eq!(shown(&mut drawn, &2), Some(newer.clone()));
        note(&mut drawn, 1, Some(newer));
        note(&mut drawn, 1, None);
        assert!(drawn.is_none());
    }

    #[test]
    fn a_destroyed_surface_lets_go_of_times_far_off() {
        let mut timers = CommitTimerBarrierState::default();
        let now = Clock::<Monotonic>::new().now();
        let held = [timers.register((now + Duration::from_secs(3600)).into()), timers.register((now + Duration::from_secs(7200)).into())];
        assert!(signal_every_time(&mut timers));
        assert!(held.iter().all(|b| b.is_signaled()) && timers.next_deadline().is_none());
        assert!(!signal_every_time(&mut timers));
    }
}
