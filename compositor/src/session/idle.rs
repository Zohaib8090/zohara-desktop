//! Nobody is there: programs that asked are told (`ext-idle-notify`), and after a while the screens are switched off,
//! unless a visible program asks for them to stay on (a film, `idle-inhibit`). Any key, movement or touch wakes them.

use std::{
    collections::HashSet,
    sync::{Arc, atomic::{AtomicBool, Ordering}},
    time::{Duration, Instant},
};

use smithay::{
    backend::renderer::element::Id,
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
    /// The process that asked through quick settings for the screens to stay on: held while it runs.
    held_by: Option<u32>,
    last_input: Instant,
    /// The last key, movement or touch by a person: unlike `last_input`, a program keeping the screens on leaves it.
    pub last_hand: Instant,
    /// The keyboard light put out, to be put back (`kbd_light.rs`).
    pub kbd_put: Option<crate::kbd_light::Put>,
    pub screens_off: bool,
    /// When the pointer last moved, was clicked or scrolled.
    pointer_seen: Instant,
    /// Not drawn for now (the settings hide it). Where it is and what is under it are not changed.
    pub pointer_hidden: bool,
    /// The black cover of the dim: one id for the whole session, so an unchanged cover is not drawn again.
    pub dim_id: Id,
    /// The light chosen in software (`screen-dim`), 100 at start and never saved.
    pub software_percent: u8,
    /// The light last written to the state file, so it is written only when it changes.
    pub dim_written: Option<u8>,
    /// Locked already for this idle period: set by the idle lock, cleared by any input.
    pub locked_this_period: bool,
    /// The latest input lit screens that were off, by idle time or a program: the press only woke them (`power_keys`).
    pub woke: bool,
    /// No password can unlock this account (`passwd -S` says `L`, as for some live sessions).
    shut_out: Arc<AtomicBool>,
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
            held_by: None,
            last_input: Instant::now(),
            last_hand: Instant::now(),
            kbd_put: None,
            screens_off: false,
            pointer_seen: Instant::now(),
            pointer_hidden: false,
            dim_id: Id::new(),
            software_percent: 100,
            dim_written: None,
            locked_this_period: false,
            woke: false,
            shut_out: ask_whether_shut_out(),
        }
    }
}

/// Whether `passwd -S` says that the account's password is disabled. No answer, or any other, is no.
fn says_disabled(status: &str) -> bool {
    status.split_whitespace().nth(1) == Some("L")
}

/// Asked once, in a thread: the session does not wait for it. An account whose password is disabled later is not seen
/// before the next sign-in.
fn ask_whether_shut_out() -> Arc<AtomicBool> {
    let answer = Arc::new(AtomicBool::new(false));
    let told = answer.clone();
    let _ = std::thread::Builder::new().name("account".into()).spawn(move || {
        let out = std::process::Command::new("/usr/bin/passwd")
            .arg("-S")
            .env("LC_ALL", "C")
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output();
        if out.is_ok_and(|o| o.status.success() && says_disabled(&String::from_utf8_lossy(&o.stdout))) {
            eprintln!("idle: this account's password is disabled, so the screen is not locked by itself");
            told.store(true, Ordering::Relaxed);
        }
    });
    answer
}

impl Idle {
    /// Whether nobody could unlock this account: then it is not locked by idle time alone.
    pub fn shut_out(&self) -> bool {
        self.shut_out.load(Ordering::Relaxed)
    }

    /// Whether the screens are held on from quick settings.
    pub fn held(&self) -> bool {
        self.held_by.is_some()
    }
}

/// Whether a request to stay awake is taken: from our own shell alone when we started one, else from who sent it.
fn may_hold(sender: Option<u32>, shell: Option<u32>) -> bool {
    sender.is_some() && shell.is_none_or(|pid| sender == Some(pid))
}

/// Whether the process is still there.
fn running(pid: u32) -> bool {
    std::path::Path::new("/proc").join(pid.to_string()).exists()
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
        self.idle.last_hand = Instant::now();
        self.idle.locked_this_period = false;
        self.forget_idle_suspend();
        let seat = self.seat.clone();
        self.idle.notifier.notify_activity(&seat);
        self.idle.woke = self.idle.screens_off || !self.power.off.is_empty();
        if self.idle.screens_off {
            self.idle.screens_off = false;
            #[cfg(feature = "drm")]
            self.screens_on();
            self.announce_power();
        }
        self.wake_program_offs();
        self.kbd_light_back();
    }

    /// Keeps the screens on for `sender` while it runs, or lets them go dark again.
    pub fn stay_awake(&mut self, on: bool, sender: Option<u32>) {
        if !may_hold(sender, self.shell.pid()) {
            eprintln!("control: the screens are held on for our shell alone");
            return;
        }
        self.idle.held_by = sender.filter(|_| on);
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
        if self.idle.held() {
            return true;
        }
        // a recording: nobody need touch anything while something is being recorded (the replay alone holds nothing)
        if self.record.busy() {
            return true;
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
        // a shell that stopped holds nothing: its tile cannot switch it off any more
        self.idle.held_by = self.idle.held_by.filter(|&pid| running(pid));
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
                state.hide_shown_password();
                #[cfg(feature = "drm")]
                state.screens_off();
                state.announce_power();
            }
            state.lock_left_dark();
            state.idle_suspend();
            state.critical_battery();
            state.power_events();
            state.sync_kbd_light();
            state.sync_blocks();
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
    fn only_a_disabled_password_stops_the_idle_lock() {
        assert!(super::says_disabled("live L 2026-12-25 -1 -1 -1 -1\n"));
        for other in ["zed P 2026-12-25 0 99999 7 -1", "kid NP 2026-12-25", "L", ""] {
            assert!(!super::says_disabled(other), "{other}");
        }
    }

    #[test]
    fn the_screens_are_held_for_our_shell_or_a_known_sender() {
        assert!(may_hold(Some(7), Some(7)));
        assert!(!may_hold(Some(8), Some(7)), "another program than our shell");
        assert!(may_hold(Some(8), None), "no shell of ours to tell apart");
        assert!(!may_hold(None, None), "a sender that is not known cannot be watched");
        assert!(!may_hold(None, Some(7)));
        assert!(running(std::process::id()));
        assert!(!running(u32::MAX));
    }

    #[test]
    fn the_pointer_is_hidden_after_the_chosen_time_only() {
        assert!(!still_long_enough(0, Duration::from_secs(100_000)));
        assert!(!still_long_enough(30, Duration::from_secs(29)));
        assert!(still_long_enough(30, Duration::from_secs(30)));
    }
}
