//! Suspend, through `logind`: when the lid closes, or after a time without anybody there. Before any sleep (ours or one
//! asked elsewhere) the screen is locked: a "delay" inhibitor holds the system back until the lock is on the screen.
//! Should the lock program not manage that in time, the compositor locks by itself (black, and the program is started
//! again), so the machine does not wake up open.

use std::{
    os::fd::OwnedFd,
    path::Path,
    time::{Duration, Instant},
};

use smithay::reexports::calloop::{
    channel::{self, Sender},
    timer::{TimeoutAction, Timer},
};
use zbus::{
    blocking::{Connection, Proxy, connection, proxy::Builder},
    proxy::CacheProperties,
};

use crate::{config::Power, critical::Machine, power_keys::LidClose, screens, state::State};

/// logind's block on the power button, held always (the compositor acts on the key, or does nothing).
const POWER_KEY: &str = "handle-power-key";
/// logind's block on the lid, held when the lid does something other than "sleep" (logind would suspend on it).
const LID_SWITCH: &str = "handle-lid-switch";

/// `logind` waits 5 seconds (`InhibitDelayMaxSec`) unless set otherwise: the lock program gets 3 of them.
const LOCKER_HAS: Duration = Duration::from_secs(3);
/// And the black screen this long to be drawn, when the compositor locks by itself.
const BLACK_HAS: Duration = Duration::from_millis(500);
/// After a suspend that was refused (something holds it back) it is asked again this much later.
const ASK_AGAIN: Duration = Duration::from_secs(60);
/// How long the last other screen may be gone under a shut lid before the machine suspends.
#[cfg(feature = "drm")]
const UNPLUGGED_FOR: Duration = Duration::from_secs(5);
/// A power button press this soon after a wake is the one that woke the machine, and does not send it back to sleep.
const JUST_WOKE: Duration = Duration::from_secs(3);

enum Event {
    Connected(Connection),
    Inhibitor(OwnedFd),
    /// `PrepareForSleep`: true before the sleep, false after it.
    Sleeping(bool),
    /// `LidClosed`, asked after time in which the lid may have moved unheard.
    LidClosed(bool),
    /// An answer to a block asked for: the block held, or refused (logind then acts as it did before).
    Block(&'static str, Option<OwnedFd>),
    /// `CanHibernate` answered "yes".
    CanHibernate,
    /// `CanSuspendThenHibernate` answered "yes".
    CanSuspendThenHibernate,
}

#[derive(Default)]
pub struct Sleep {
    connection: Option<Connection>,
    /// While held, the system waits before it sleeps.
    inhibitor: Option<OwnedFd>,
    sleeping: bool,
    /// The compositor locked by itself: the timer lets go, once the screen has had time to go black.
    forced: bool,
    /// Counts the sleeps, so that a timer of an earlier one does nothing.
    round: u64,
    /// When an idle suspend was last asked for.
    asked: Option<Instant>,
    /// The lid is shut, as last heard.
    pub lid_shut: bool,
    /// The blocks held: each one while the console is in front and its setting wants it.
    blocks: Vec<(&'static str, OwnedFd)>,
    /// A block was asked for and not answered yet: one at a time.
    asking: bool,
    /// Blocks logind refused: not asked again until this console is in front once more.
    refused: Vec<&'static str>,
    /// The battery that runs out: the card and the action (`critical.rs`).
    pub critical: Machine,
    /// The charger and the saver level, as last read (`power_events.rs`).
    pub power_watch: crate::power_events::PowerWatch,
    /// When the computer last woke from a sleep.
    woke_at: Option<Instant>,
    /// `logind` says it can hibernate: the battery card names what will really happen.
    pub can_hibernate: bool,
    /// `logind` says it can suspend and hibernate later.
    can_suspend_then_hibernate: bool,
    /// What the shell was last told a sleep is (`zohara-sleep-mode`).
    pub mode_written: Option<&'static str>,
    events: Option<Sender<Event>>,
}

impl Sleep {
    /// The system bus, once `logind` answered.
    pub fn connection(&self) -> Option<Connection> {
        self.connection.clone()
    }
}

/// The seconds without input after which to suspend (0: never).
fn idle_after(power: &Power, on_battery: bool) -> u64 {
    if on_battery { power.suspend_after_on_battery } else { power.suspend_after }
}

fn due(after: u64, idle: Duration, kept_awake: bool, since_asked: Option<Duration>) -> bool {
    after > 0 && !kept_awake && idle >= Duration::from_secs(after) && since_asked.is_none_or(|t| t >= ASK_AGAIN)
}

/// With a second screen lit the laptop is taken to be on a desk, lid shut. `plugged` is each screen's connector name and
/// whether it is lit. A panel the lid has darkened does not change the answer, and a mirror counts as a screen. Without
/// a screen known as the panel, one lit screen may be it.
pub fn lid_suspends(wanted: bool, plugged: &[(String, bool)], test: Option<&str>) -> bool {
    let lit_others = plugged.iter().filter(|(name, lit)| *lit && !screens::is_panel(name, test)).count();
    let has_panel = plugged.iter().any(|(name, _)| screens::is_panel(name, test));
    wanted && lit_others <= usize::from(!has_panel)
}

/// The method of `logind` a sleep asks for.
pub fn sleep_method(then_hibernate: bool, can: bool) -> &'static str {
    if then_hibernate && can { "SuspendThenHibernate" } else { "Suspend" }
}

/// Whether `logind`'s list of blocked things ("sleep:idle:...") holds back an idle suspend.
fn blocked(list: &str) -> bool {
    list.split(':').any(|what| what == "idle" || what == "sleep")
}

/// Running from the machine's own battery: one is draining and no charger is in.
pub fn on_battery(supplies: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(supplies) else { return false };
    let mut draining = false;
    for entry in entries.flatten() {
        let read = |name: &str| std::fs::read_to_string(entry.path().join(name)).unwrap_or_default().trim().to_string();
        match read("type").as_str() {
            "Mains" if read("online") == "1" => return false,
            // a mouse's or keyboard's own battery says "Device"
            "Battery" if read("scope") != "Device" => draining |= read("status") == "Discharging",
            _ => {}
        }
    }
    draining
}

/// The system's bus, or for tests the one `ZOHARA_LOGIND_BUS` names (where a stand-in `logind` listens).
fn connect() -> zbus::Result<Connection> {
    match std::env::var("ZOHARA_LOGIND_BUS") {
        Ok(address) => connection::Builder::address(address.as_str())?.build(),
        Err(_) => Connection::system(),
    }
}

fn manager(connection: &Connection) -> zbus::Result<Proxy<'static>> {
    // nothing kept from before: what is blocked is asked each time
    Builder::new(connection)
        .destination("org.freedesktop.login1")?
        .path("/org/freedesktop/login1")?
        .interface("org.freedesktop.login1.Manager")?
        .cache_properties(CacheProperties::No)
        .build()
}

fn inhibit(manager: &Proxy<'_>) -> zbus::Result<OwnedFd> {
    let fd: zbus::zvariant::OwnedFd = manager.call("Inhibit", &("sleep", "Zohara", "lock the screen before sleep", "delay"))?;
    Ok(fd.into())
}

/// A block on one of logind's own actions, held for as long as the descriptor is open.
fn block(manager: &Proxy<'_>, what: &str) -> zbus::Result<OwnedFd> {
    let fd: zbus::zvariant::OwnedFd = manager.call("Inhibit", &(what, "Zohara", "the power button and the lid are the session's", "block"))?;
    Ok(fd.into())
}

/// Which blocks are wanted: the power button always while this console is in front, the lid when it does more than
/// "sleep" (`logind` would suspend on it otherwise). Nothing while another console is in front.
pub fn wanted_blocks(lid: LidClose, in_front: bool) -> Vec<&'static str> {
    match (in_front, lid) {
        (false, _) => vec![],
        (true, LidClose::Sleep) => vec![POWER_KEY],
        (true, _) => vec![POWER_KEY, LID_SWITCH],
    }
}

/// Runs on a thread of its own: D-Bus calls wait, the compositor must not.
fn listen(connection: Connection, events: Sender<Event>) -> zbus::Result<()> {
    let manager = manager(&connection)?;
    let signals = manager.receive_signal("PrepareForSleep")?;
    let take = || match inhibit(&manager) {
        Ok(fd) => {
            let _ = events.send(Event::Inhibitor(fd));
        }
        Err(e) => eprintln!("zohara-session: sleep cannot be held back until the screen is locked: {e}"),
    };
    let _ = events.send(Event::Connected(connection.clone()));
    take();
    if manager.call::<_, _, String>("CanHibernate", &()).is_ok_and(|can| can == "yes") {
        let _ = events.send(Event::CanHibernate);
    }
    if manager.call::<_, _, String>("CanSuspendThenHibernate", &()).is_ok_and(|can| can == "yes") {
        let _ = events.send(Event::CanSuspendThenHibernate);
    }
    for signal in signals {
        let Ok(before) = signal.body().deserialize::<bool>() else { continue };
        if events.send(Event::Sleeping(before)).is_err() {
            break;
        }
        if !before {
            take();
        }
    }
    Ok(())
}

impl State {
    pub fn watch_sleep(&mut self) {
        let (events, from_thread) = channel::channel::<Event>();
        let added = self.handle.insert_source(from_thread, |event, _, state| {
            if let channel::Event::Msg(event) = event {
                state.sleep_event(event);
            }
        });
        if let Err(e) = added {
            eprintln!("zohara-session: suspend is not watched: {e}");
            return;
        }
        self.sleep.events = Some(events.clone());
        std::thread::spawn(move || {
            if let Err(e) = connect().and_then(|c| listen(c, events)) {
                eprintln!("zohara-session: no logind: no suspend, and no lock before a sleep: {e}");
            }
        });
    }

    fn sleep_event(&mut self, event: Event) {
        match event {
            Event::Connected(connection) => self.sleep.connection = Some(connection),
            Event::Inhibitor(fd) => self.sleep.inhibitor = Some(fd),
            Event::Sleeping(true) => self.before_sleep(),
            Event::Sleeping(false) => {
                self.sleep.sleeping = false;
                self.sleep.forced = false;
                self.sleep.asked = None;
                self.sleep.critical.woke();
                self.sleep.power_watch.woke();
                self.sleep.woke_at = Some(Instant::now());
                // the screens come back, and the idle time starts again
                self.someone_is_here();
                // the lid may have been opened while the machine slept
                self.ask_lid();
            }
            Event::LidClosed(closed) => self.lid_is(closed),
            Event::Block(what, Some(fd)) => {
                self.sleep.asking = false;
                self.sleep.blocks.push((what, fd));
            }
            Event::Block(what, None) => {
                self.sleep.asking = false;
                self.sleep.refused.push(what);
            }
            Event::CanHibernate => self.sleep.can_hibernate = true,
            Event::CanSuspendThenHibernate => self.sleep.can_suspend_then_hibernate = true,
        }
    }

    /// Going to sleep, or woken a moment ago: the key that woke the machine may be read only now.
    pub fn sleeping_or_just_woke(&self) -> bool {
        self.sleep.sleeping || self.sleep.woke_at.is_some_and(|at| at.elapsed() < JUST_WOKE)
    }

    /// Whether the compositor holds logind's block on the power button: only then does it act on the key.
    pub fn holds_power_key(&self) -> bool {
        self.sleep.blocks.iter().any(|(what, _)| *what == POWER_KEY)
    }

    /// Called every second: holds the blocks the settings want while this console is in front, and lets go of the rest,
    /// so that logind acts on the power button and the lid while another console is in front.
    pub fn sync_blocks(&mut self) {
        // a nested compositor is a window on another desktop: the machine's button and lid are not its own
        let in_front = self.on_real_screen() && self.console_in_front();
        if !in_front {
            self.sleep.refused.clear();
        }
        let wanted = wanted_blocks(self.config.power.lid(), in_front);
        self.sleep.blocks.retain(|(what, _)| wanted.contains(what));
        if self.sleep.asking || self.sleep.connection.is_none() {
            return;
        }
        let Some(what) = wanted.into_iter().find(|w| !self.sleep.refused.contains(w) && !self.sleep.blocks.iter().any(|(held, _)| held == w)) else {
            return;
        };
        let (Some(connection), Some(events)) = (self.sleep.connection.clone(), self.sleep.events.clone()) else { return };
        self.sleep.asking = true;
        std::thread::spawn(move || {
            let answer = manager(&connection).and_then(|m| block(&m, what));
            let fd = match answer {
                Ok(fd) => Some(fd),
                Err(e) => {
                    eprintln!("zohara-session: {what} is not held, logind acts on it as before: {e}");
                    None
                }
            };
            let _ = events.send(Event::Block(what, fd));
        });
    }

    /// Asks `logind`, without waiting for it, whether the lid is really shut. Only when something here still says it is:
    /// an opening made while another console was in front is heard by nobody.
    pub fn ask_lid(&mut self) {
        if !(self.sleep.lid_shut || self.lid_holds_panel()) {
            return;
        }
        let (Some(connection), Some(events)) = (self.sleep.connection.clone(), self.sleep.events.clone()) else { return };
        std::thread::spawn(move || match manager(&connection).and_then(|m| m.get_property::<bool>("LidClosed")) {
            Ok(closed) => {
                let _ = events.send(Event::LidClosed(closed));
            }
            Err(e) => eprintln!("zohara-session: whether the lid is shut could not be asked: {e}"),
        });
    }

    fn lid_is(&mut self, closed: bool) {
        if !self.console_in_front() {
            return;
        }
        if closed {
            #[cfg(feature = "drm")]
            self.lid_follows_screens(false);
        } else {
            self.lid_opened();
        }
    }

    fn lid_holds_panel(&self) -> bool {
        #[cfg(feature = "drm")]
        return self.panel_held_dark();
        #[cfg(not(feature = "drm"))]
        false
    }

    /// Told of a sleep that has not ended yet.
    pub fn sleeping(&self) -> bool {
        self.sleep.sleeping
    }

    fn before_sleep(&mut self) {
        self.sleep.sleeping = true;
        self.record_end_all();
        self.sleep.forced = false;
        self.sleep.round += 1;
        let round = self.sleep.round;
        if !self.lock.locked {
            self.start_locker();
        }
        let added = self.handle.insert_source(Timer::from_duration(LOCKER_HAS), move |_, _, state| {
            if state.sleep.round != round || !state.sleep.sleeping {
                return TimeoutAction::Drop;
            }
            // the second time round: the black screen has had its moment
            if state.sleep.forced {
                state.sleep.inhibitor = None;
                return TimeoutAction::Drop;
            }
            if state.lock_is_confirmed() {
                return TimeoutAction::Drop;
            }
            eprintln!("zohara-session: the lock program was not ready before sleep; locking without it");
            state.lock_without_program();
            // it may have been locked already, with a screen still to be drawn
            state.sleep.forced = true;
            TimeoutAction::ToDuration(BLACK_HAS)
        });
        if let Err(e) = added {
            eprintln!("zohara-session: no time limit for the lock program: {e}");
            self.lock_without_program();
        }
        self.sync_sleep();
    }

    /// Called every round: once the lock is on the screen the system may sleep.
    pub fn sync_sleep(&mut self) {
        if self.sleep.sleeping && !self.sleep.forced && self.lock_is_confirmed() {
            self.sleep.inhibitor = None;
        }
    }

    /// Asks `logind` to suspend. `when_idle`: nobody asked for it, so whatever holds back idle actions counts.
    pub(crate) fn suspend(&mut self, when_idle: bool) {
        self.logind_call(self.sleep_call(), when_idle);
    }

    /// What a sleep is now: `[power] sleep_mode`, where the machine can.
    pub(crate) fn sleep_call(&self) -> &'static str {
        sleep_method(self.config.power.then_hibernates(), self.sleep.can_suspend_then_hibernate)
    }

    /// Asks `logind` to power the machine off (the power button's "shutdown").
    pub(crate) fn power_off(&mut self) {
        self.logind_call("PowerOff", false);
    }

    /// Asks `logind` to hibernate when it says it can (`CanHibernate` answers "yes"), else to suspend.
    pub(crate) fn hibernate_or_suspend(&mut self) {
        let Some(connection) = self.sleep.connection.clone() else {
            eprintln!("zohara-session: could not hibernate or suspend: no logind");
            return;
        };
        std::thread::spawn(move || {
            let asked = manager(&connection).and_then(|m| {
                let can = m.call::<_, _, String>("CanHibernate", &()).unwrap_or_default() == "yes";
                // a hibernation that is refused after all must not leave the battery to run empty
                if can && m.call::<_, _, ()>("Hibernate", &(false,)).is_ok() {
                    return Ok(());
                }
                m.call::<_, _, ()>("Suspend", &(false,))
            });
            if let Err(e) = asked {
                eprintln!("zohara-session: could not hibernate or suspend: {e}");
            }
        });
    }

    fn logind_call(&mut self, method: &'static str, when_idle: bool) {
        let Some(connection) = self.sleep.connection.clone() else {
            eprintln!("zohara-session: could not {method}: no logind");
            return;
        };
        std::thread::spawn(move || {
            let asked = manager(&connection).and_then(|m| {
                if when_idle && blocked(&m.get_property::<String>("BlockInhibited")?) {
                    return Ok(());
                }
                m.call::<_, _, ()>(method, &(false,))
            });
            if let Err(e) = asked {
                eprintln!("zohara-session: could not {method}: {e}");
            }
        });
    }

    /// Called every second.
    pub fn idle_suspend(&mut self) {
        if self.sleep.connection.is_none() || self.sleep.sleeping {
            return;
        }
        // with another console in front no input arrives here: somebody may well be working there
        if !self.console_in_front() {
            self.not_idle();
            return;
        }
        let after = idle_after(&self.config.power, on_battery(&crate::critical::supplies_dir()));
        if due(after, self.idle_for(), self.kept_awake(), self.sleep.asked.map(|t| t.elapsed())) {
            self.sleep.asked = Some(Instant::now());
            self.suspend(true);
        }
    }

    pub fn console_in_front(&self) -> bool {
        #[cfg(feature = "drm")]
        return self.drm.as_ref().is_none_or(|b| !b.paused());
        #[cfg(not(feature = "drm"))]
        true
    }

    /// Somebody is there: the next idle time counts afresh.
    pub fn forget_idle_suspend(&mut self) {
        self.sleep.asked = None;
    }

    pub fn lid_closed(&mut self) {
        self.sleep.lid_shut = true;
        let lid = self.config.power.lid();
        if self.lid_would_suspend() {
            self.suspend(false);
            return;
        }
        // "lock": with no other screen lit the screens go off and the lock is on, as an idle lock would
        if lid == LidClose::Lock && self.lid_alone() {
            self.lock_under_shut_lid();
        }
        // with another screen lit the laptop's own panel goes dark
        #[cfg(feature = "drm")]
        self.lid_closed_panel();
    }

    /// The lid set to "lock", with no other screen lit: locked, and the screens off.
    fn lock_under_shut_lid(&mut self) {
        if !self.lock.locked {
            self.start_locker();
        }
        self.idle.screens_off = true;
        // a password the eye holds open goes back to dots, as when the screens go off by idle time
        self.hide_shown_password();
        #[cfg(feature = "drm")]
        self.screens_off();
        self.announce_power();
    }

    /// The lid's own check: with the lid set to sleep, a closed lid with no other screen lit suspends.
    fn lid_would_suspend(&self) -> bool {
        self.lid_suspends_with(self.config.power.lid() == LidClose::Sleep)
    }

    /// No other screen is lit under the shut lid: the laptop is on its own.
    fn lid_alone(&self) -> bool {
        self.lid_suspends_with(true)
    }

    fn lid_suspends_with(&self, wanted: bool) -> bool {
        #[cfg(feature = "drm")]
        let (plugged, test) = (self.screens_lit(), self.test_panel_name());
        #[cfg(not(feature = "drm"))]
        let (plugged, test) = (self.space.outputs().map(|o| (o.name(), true)).collect::<Vec<_>>(), None::<String>);
        lid_suspends(wanted, &plugged, test.as_deref())
    }

    /// The only other screen was unplugged under the shut lid: the machine suspends (or locks, as set), unless the screen is back within a
    /// few seconds (some monitors drop off the cable and return).
    #[cfg(feature = "drm")]
    pub fn suspend_under_shut_lid(&mut self) {
        let added = self.handle.insert_source(Timer::from_duration(UNPLUGGED_FOR), |_, _, state| {
            if state.sleep.lid_shut && !state.sleep.sleeping && state.console_in_front() {
                if state.lid_would_suspend() {
                    state.suspend(false);
                } else if state.config.power.lid() == LidClose::Lock && state.lid_alone() {
                    state.lock_under_shut_lid();
                }
            }
            TimeoutAction::Drop
        });
        if let Err(e) = added {
            eprintln!("zohara-session: no suspend after the screen was unplugged: {e}");
        }
    }

    /// The lid opened: the laptop's own panel is lit again if the lid turned it off.
    pub fn lid_opened(&mut self) {
        // a "Keep these screens?" asked under the shut lid would bring the dark panel back when it runs out
        if std::mem::take(&mut self.sleep.lid_shut) {
            self.go_back_display();
        }
        #[cfg(feature = "drm")]
        self.lid_opened_panel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn idle_suspend_waits_its_time_and_respects_inhibitors() {
        assert!(due(60, secs(60), false, None));
        assert!(!due(60, secs(59), false, None));
        assert!(!due(0, secs(100_000), false, None));
        assert!(!due(60, secs(100), true, None));
        assert!(!due(60, secs(100), false, Some(secs(5))));
        assert!(due(60, secs(100), false, Some(ASK_AGAIN)));
    }

    #[test]
    fn mains_is_off_unless_set_and_battery_has_its_own_time() {
        let power = Power::default();
        assert_eq!((idle_after(&power, false), idle_after(&power, true)), (0, 900));
    }

    #[test]
    fn a_closed_lid_suspends_only_without_a_second_screen() {
        let of = |screens: &[(&str, bool)]| screens.iter().map(|(n, lit)| (n.to_string(), *lit)).collect::<Vec<_>>();
        let suspends = |screens: &[(&str, bool)]| lid_suspends(true, &of(screens), None);
        assert!(suspends(&[("eDP-1", true)]));
        assert!(!suspends(&[("eDP-1", true), ("DP-1", true)]), "a second screen, a mirror too");
        assert!(!suspends(&[("eDP-1", false), ("DP-1", true)]), "the lid shut again, the panel already dark");
        assert!(suspends(&[("eDP-1", true), ("DP-1", false)]), "a screen plugged but off is none");
        assert!(!lid_suspends(false, &of(&[("eDP-1", true)]), None));
        // no screen known as the panel: the one lit screen may be it
        assert!(suspends(&[("Virtual-1", true)]));
        assert!(!suspends(&[("Virtual-1", true), ("Virtual-2", true)]));
        assert!(!lid_suspends(true, &of(&[("Virtual-1", false), ("Virtual-2", true)]), Some("Virtual-1")));
    }

    #[test]
    fn each_lid_setting_asks_logind_for_its_own_blocks() {
        use LidClose::*;
        assert_eq!(wanted_blocks(Sleep, true), vec![POWER_KEY], "the lid is left to logind's own sleep");
        assert_eq!(wanted_blocks(Lock, true), vec![POWER_KEY, LID_SWITCH]);
        assert_eq!(wanted_blocks(Nothing, true), vec![POWER_KEY, LID_SWITCH]);
        assert!(wanted_blocks(Lock, false).is_empty(), "another console in front: all of them let go");
        assert!(wanted_blocks(Sleep, false).is_empty());
    }

    #[test]
    fn a_sleep_turns_into_hibernation_only_when_chosen_and_possible() {
        assert_eq!(sleep_method(true, true), "SuspendThenHibernate");
        for (chosen, can) in [(true, false), (false, true), (false, false)] {
            assert_eq!(sleep_method(chosen, can), "Suspend");
        }
    }

    #[test]
    fn only_idle_and_sleep_blocks_count() {
        assert!(blocked("shutdown:idle"));
        assert!(blocked("sleep"));
        assert!(!blocked("shutdown:handle-power-key"));
        assert!(!blocked(""));
    }

    #[test]
    fn battery_is_read_from_the_supplies() {
        let dir = std::env::temp_dir().join(format!("zohara-supplies-{}", std::process::id()));
        let put = |name: &str, files: &[(&str, &str)]| {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            for (file, text) in files {
                std::fs::write(dir.join(name).join(file), format!("{text}\n")).unwrap();
            }
        };
        put("hid-mouse", &[("type", "Battery"), ("scope", "Device"), ("status", "Discharging")]);
        assert!(!on_battery(&dir), "a mouse's battery");
        put("BAT0", &[("type", "Battery"), ("status", "Discharging")]);
        assert!(on_battery(&dir));
        put("AC", &[("type", "Mains"), ("online", "1")]);
        assert!(!on_battery(&dir));
        put("AC", &[("type", "Mains"), ("online", "0")]);
        assert!(on_battery(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!on_battery(&dir));
    }

    /// A stand-in `logind` on a private bus: the calls this module makes are the ones `logind` has.
    #[test]
    fn talks_to_logind() {
        use std::io::{BufRead, Read};
        struct Manager(std::sync::mpsc::Sender<OwnedFd>, std::sync::mpsc::Sender<String>);
        #[zbus::interface(name = "org.freedesktop.login1.Manager")]
        impl Manager {
            fn inhibit(&self, what: &str, _who: &str, _why: &str, mode: &str) -> zbus::zvariant::OwnedFd {
                assert!(matches!((what, mode), ("sleep", "delay") | ("handle-power-key", "block") | ("handle-lid-switch", "block")), "{what} {mode}");
                let _ = self.1.send(format!("inhibit {what} {mode}"));
                let (ours, theirs) = std::os::unix::net::UnixStream::pair().unwrap();
                self.0.send(ours.into()).unwrap();
                OwnedFd::from(theirs).into()
            }
            fn suspend(&self, interactive: bool) {
                self.1.send(format!("suspend {interactive}")).unwrap();
            }
            #[zbus(name = "PowerOff")]
            fn power_off(&self, interactive: bool) {
                self.1.send(format!("poweroff {interactive}")).unwrap();
            }
            fn suspend_then_hibernate(&self, interactive: bool) {
                self.1.send(format!("suspend-then-hibernate {interactive}")).unwrap();
            }
            fn can_hibernate(&self) -> &'static str {
                "na"
            }
            fn can_suspend_then_hibernate(&self) -> &'static str {
                "yes"
            }
            #[zbus(property)]
            fn lid_closed(&self) -> bool {
                true
            }
            #[zbus(property)]
            fn block_inhibited(&self) -> String {
                "shutdown".into()
            }
        }
        let daemon = std::process::Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(std::process::Stdio::piped())
            .spawn();
        let Ok(mut daemon) = daemon else {
            eprintln!("skipped: no dbus-daemon here");
            return;
        };
        let mut address = String::new();
        std::io::BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
        let bus = || connection::Builder::address(address.trim()).unwrap();
        let (inhibited, held) = std::sync::mpsc::channel();
        let (suspended, calls) = std::sync::mpsc::channel::<String>();
        let logind = bus()
            .name("org.freedesktop.login1")
            .unwrap()
            .serve_at("/org/freedesktop/login1", Manager(inhibited, suspended))
            .unwrap()
            .build()
            .unwrap();
        let connection = bus().build().unwrap();
        let (events, from_thread) = channel::channel::<Event>();
        let thread = connection.clone();
        std::thread::spawn(move || listen(thread, events));
        let next = || {
            let end = Instant::now() + secs(10);
            loop {
                if let Ok(event) = from_thread.try_recv() {
                    return event;
                }
                assert!(Instant::now() < end, "nothing from the listening thread");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        assert!(matches!(next(), Event::Connected(_)));
        let Event::Inhibitor(fd) = next() else { panic!("no inhibitor") };
        let mut theirs = std::os::unix::net::UnixStream::from(held.recv_timeout(secs(5)).unwrap());
        let signal = |before: bool| logind.emit_signal(None::<&str>, "/org/freedesktop/login1", "org.freedesktop.login1.Manager", "PrepareForSleep", &before).unwrap();
        assert!(matches!(next(), Event::CanSuspendThenHibernate), "and nothing for a hibernation it cannot do");
        signal(true);
        assert!(matches!(next(), Event::Sleeping(true)));
        // letting go is seen at the other end
        drop(fd);
        theirs.set_read_timeout(Some(secs(5))).unwrap();
        assert_eq!(theirs.read(&mut [0; 1]).unwrap(), 0);
        signal(false);
        assert!(matches!(next(), Event::Sleeping(false)));
        assert!(matches!(next(), Event::Inhibitor(_)), "a new one for the next sleep");
        let proxy = manager(&connection).unwrap();
        assert!(!blocked(&proxy.get_property::<String>("BlockInhibited").unwrap()));
        assert!(proxy.get_property::<bool>("LidClosed").unwrap());
        proxy.call::<_, _, ()>("Suspend", &(false,)).unwrap();
        proxy.call::<_, _, ()>(sleep_method(true, true), &(false,)).unwrap();
        // a block let go of is let go of at logind: no other copy of it stays open here (or in a program we start)
        let dropped = block(&proxy, LID_SWITCH).unwrap();
        let mut theirs = std::os::unix::net::UnixStream::from(held.recv_timeout(secs(5)).unwrap());
        theirs.set_read_timeout(Some(secs(5))).unwrap();
        let flags = std::fs::read_to_string(format!("/proc/self/fdinfo/{}", std::os::fd::AsRawFd::as_raw_fd(&dropped))).unwrap();
        let flags = flags.lines().find_map(|l| l.strip_prefix("flags:")).map(|f| u32::from_str_radix(f.trim(), 8).unwrap()).unwrap();
        assert_ne!(flags & 0o2000000, 0, "the block is not inherited by programs: {flags:o}");
        drop(dropped);
        assert_eq!(theirs.read(&mut [0]).unwrap(), 0, "dropping the block releases it");
        // the blocks the settings ask for, and the actions the compositor sends to logind
        let _power_key = block(&proxy, POWER_KEY).unwrap();
        let _lid = block(&proxy, LID_SWITCH).unwrap();
        proxy.call::<_, _, ()>("PowerOff", &(false,)).unwrap();
        let mut seen = Vec::new();
        while let Ok(call) = calls.recv_timeout(secs(5)) {
            seen.push(call);
            if seen.iter().any(|c| c == "poweroff false") {
                break;
            }
        }
        assert!(seen.contains(&"suspend false".to_string()), "{seen:?}");
        assert!(seen.contains(&"suspend-then-hibernate false".to_string()), "{seen:?}");
        assert!(seen.contains(&"inhibit handle-power-key block".to_string()), "{seen:?}");
        assert!(seen.contains(&"inhibit handle-lid-switch block".to_string()), "{seen:?}");
        assert!(seen.contains(&"poweroff false".to_string()), "{seen:?}");
        daemon.kill().unwrap();
        let _ = daemon.wait();
    }
}
