//! Nobody is there: programs that asked are told (`ext-idle-notify`), and after a while the screens are switched off,
//! unless a visible program asks for them to stay on (a film, `idle-inhibit`). Any key, movement or touch wakes them.

use std::{collections::HashSet, time::{Duration, Instant}};

use smithay::{
    desktop::{WindowSurfaceType, layer_map_for_output},
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        wayland_server::{DisplayHandle, protocol::wl_surface::WlSurface},
    },
    utils::IsAlive,
    wayland::{
        idle_inhibit::{IdleInhibitHandler, IdleInhibitManagerState},
        idle_notify::{IdleNotifierHandler, IdleNotifierState},
    },
};

use crate::{state::State, windows};

const LOOK: Duration = Duration::from_secs(1);

pub struct Idle {
    notifier: IdleNotifierState<State>,
    _inhibit: IdleInhibitManagerState,
    inhibitors: HashSet<WlSurface>,
    last_input: Instant,
    pub screens_off: bool,
    /// When the pointer last moved, was clicked or scrolled.
    pointer_seen: Instant,
    /// Not drawn for now (the settings hide it). Where it is and what is under it are not changed.
    pub pointer_hidden: bool,
}

/// Whether the pointer has been still long enough to hide: `after` seconds, 0 never.
fn still_long_enough(after: u64, still: Duration) -> bool {
    after != 0 && still >= Duration::from_secs(after)
}

impl Idle {
    pub fn new(dh: &DisplayHandle, handle: smithay::reexports::calloop::LoopHandle<'static, State>) -> Self {
        Self {
            notifier: IdleNotifierState::new(dh, handle),
            _inhibit: IdleInhibitManagerState::new::<State>(dh),
            inhibitors: HashSet::new(),
            last_input: Instant::now(),
            screens_off: false,
            pointer_seen: Instant::now(),
            pointer_hidden: false,
        }
    }
}

impl IdleNotifierHandler for State {
    fn idle_notifier_state(&mut self) -> &mut IdleNotifierState<Self> {
        &mut self.idle.notifier
    }
}

impl IdleInhibitHandler for State {
    fn inhibit(&mut self, surface: WlSurface) {
        self.idle.inhibitors.insert(surface);
    }

    fn uninhibit(&mut self, surface: WlSurface) {
        self.idle.inhibitors.remove(&surface);
    }
}

impl State {
    /// A key, movement or touch.
    pub fn someone_is_here(&mut self) {
        self.idle.last_input = Instant::now();
        self.forget_idle_suspend();
        let seat = self.seat.clone();
        self.idle.notifier.notify_activity(&seat);
        if self.idle.screens_off {
            self.idle.screens_off = false;
            #[cfg(feature = "drm")]
            self.screens_on();
            self.announce_power();
        }
        self.wake_program_offs();
    }

    /// The pointer moved, was clicked or scrolled: it is drawn again.
    pub fn pointer_used(&mut self) {
        self.idle.pointer_seen = Instant::now();
        self.idle.pointer_hidden = false;
    }

    /// A key was pressed: with `hide_while_typing` the pointer is not drawn until it is used again.
    pub fn key_pressed_for_pointer(&mut self) {
        if self.config.mouse.hide_while_typing {
            self.idle.pointer_hidden = true;
        }
    }

    /// Hides the pointer once it has been still for `hide_after` seconds.
    fn hide_still_pointer(&mut self) {
        if still_long_enough(self.config.mouse.hide_after, self.idle.pointer_seen.elapsed()) {
            self.idle.pointer_hidden = true;
        }
    }

    /// Time that must not count: nothing of what is done elsewhere is seen here.
    pub fn not_idle(&mut self) {
        self.idle.last_input = Instant::now();
    }

    /// How long since a key, movement or touch (or since a program stopped keeping the screen on).
    pub fn idle_for(&self) -> Duration {
        self.idle.last_input.elapsed()
    }

    /// Whether a program that is on the screen asks for it to stay on. Hidden programs do not count.
    pub fn kept_awake(&self) -> bool {
        // behind the lock nothing is on the screen
        if self.lock.locked {
            return false;
        }
        // a window rule's `idle_inhibit = "fullscreen"`
        let full = |w: &smithay::desktop::Window| windows::keeps_awake_fullscreen(w) && windows::mode(w) == windows::Mode::Fullscreen;
        if self.space.elements().any(full) {
            return true;
        }
        self.idle.inhibitors.iter().any(|surface| {
            if !surface.alive() || !windows::has_picture(surface) {
                return false;
            }
            let root = crate::protocols::root_of(surface);
            self.space.elements().any(|w| w.toplevel().is_some_and(|t| t.wl_surface() == &root))
                || self.space.outputs().any(|o| layer_map_for_output(o).layer_for_surface(&root, WindowSurfaceType::TOPLEVEL).is_some())
        })
    }

    /// Called every round: tells idle watchers when a program starts or stops keeping the screen on.
    pub fn sync_idle(&mut self) {
        self.idle.inhibitors.retain(|s| s.alive());
        let awake = self.kept_awake();
        self.idle.notifier.set_is_inhibited(awake);
        // time spent kept awake does not count towards switching off
        if awake {
            self.idle.last_input = Instant::now();
        }
    }

    pub fn watch_idle(&mut self) {
        let added = self.handle.insert_source(Timer::from_duration(LOOK), |_, _, state| {
            state.reap_children();
            let after = state.config.power.screen_off_after;
            if after > 0 && !state.idle.screens_off && state.idle.last_input.elapsed() >= Duration::from_secs(after) && !state.kept_awake() {
                state.idle.screens_off = true;
                #[cfg(feature = "drm")]
                state.screens_off();
                state.announce_power();
            }
            state.idle_suspend();
            state.hide_still_pointer();
            TimeoutAction::ToDuration(LOOK)
        });
        if let Err(e) = added {
            eprintln!("zohara-session: the screen will stay on: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_is_hidden_after_the_chosen_time_only() {
        assert!(!still_long_enough(0, Duration::from_secs(100_000)));
        assert!(!still_long_enough(30, Duration::from_secs(29)));
        assert!(still_long_enough(30, Duration::from_secs(30)));
    }
}
