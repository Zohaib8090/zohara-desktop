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
}

impl Idle {
    pub fn new(dh: &DisplayHandle, handle: smithay::reexports::calloop::LoopHandle<'static, State>) -> Self {
        Self {
            notifier: IdleNotifierState::new(dh, handle),
            _inhibit: IdleInhibitManagerState::new::<State>(dh),
            inhibitors: HashSet::new(),
            last_input: Instant::now(),
            screens_off: false,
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
            }
            state.idle_suspend();
            TimeoutAction::ToDuration(LOOK)
        });
        if let Err(e) = added {
            eprintln!("zohara-session: the screen will stay on: {e}");
        }
    }
}
