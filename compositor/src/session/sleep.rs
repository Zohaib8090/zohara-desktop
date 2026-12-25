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

use crate::{config::Power, screens, state::State};

/// `logind` waits 5 seconds (`InhibitDelayMaxSec`) unless set otherwise: the lock program gets 3 of them.
const LOCKER_HAS: Duration = Duration::from_secs(3);
/// And the black screen this long to be drawn, when the compositor locks by itself.
const BLACK_HAS: Duration = Duration::from_millis(500);
/// After a suspend that was refused (something holds it back) it is asked again this much later.
const ASK_AGAIN: Duration = Duration::from_secs(60);
/// How long the last other screen may be gone under a shut lid before the machine suspends.
#[cfg(feature = "drm")]
const UNPLUGGED_FOR: Duration = Duration::from_secs(5);

enum Event {
    Connected(Connection),
    Inhibitor(OwnedFd),
    /// `PrepareForSleep`: true before the sleep, false after it.
    Sleeping(bool),
    /// `LidClosed`, asked after time in which the lid may have moved unheard.
    LidClosed(bool),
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
    events: Option<Sender<Event>>,
}

/// The seconds without input after which to suspend (0: never).
fn idle_after(power: &Power, on_battery: bool) -> u64 {
    if on_battery { power.suspend_after_on_battery } else { power.suspend_after }
}

/// Whether something that waits for nobody to be there is to be asked for now: `after` seconds (0 never), and again
/// only after a while when it did not happen.
pub fn due(after: u64, idle: Duration, kept_awake: bool, since_asked: Option<Duration>) -> bool {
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

/// Whether `logind`'s list of blocked things ("sleep:idle:...") holds back an idle suspend.
fn blocked(list: &str) -> bool {
    list.split(':').any(|what| what == "idle" || what == "sleep")
}

/// Running from the machine's own battery: one is draining and no charger is in.
fn on_battery(supplies: &Path) -> bool {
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
                // the screens come back, and the idle time starts again
                self.someone_is_here();
                // the lid may have been opened while the machine slept
                self.ask_lid();
            }
            Event::LidClosed(closed) => self.lid_is(closed),
        }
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

    fn before_sleep(&mut self) {
        self.sleep.sleeping = true;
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
    fn suspend(&mut self, when_idle: bool) {
        let Some(connection) = self.sleep.connection.clone() else { return };
        std::thread::spawn(move || {
            let asked = manager(&connection).and_then(|m| {
                if when_idle && blocked(&m.get_property::<String>("BlockInhibited")?) {
                    return Ok(());
                }
                m.call::<_, _, ()>("Suspend", &(false,))
            });
            if let Err(e) = asked {
                eprintln!("zohara-session: could not suspend: {e}");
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
        let after = idle_after(&self.config.power, on_battery(Path::new("/sys/class/power_supply")));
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
        if self.lid_would_suspend() {
            self.suspend(false);
            return;
        }
        // with another screen lit the laptop's own panel goes dark
        #[cfg(feature = "drm")]
        self.lid_closed_panel();
    }

    fn lid_would_suspend(&self) -> bool {
        #[cfg(feature = "drm")]
        let (plugged, test) = (self.screens_lit(), self.test_panel_name());
        #[cfg(not(feature = "drm"))]
        let (plugged, test) = (self.space.outputs().map(|o| (o.name(), true)).collect::<Vec<_>>(), None::<String>);
        lid_suspends(self.config.power.suspend_on_lid_close, &plugged, test.as_deref())
    }

    /// The only other screen was unplugged under the shut lid: the machine suspends, unless the screen is back within a
    /// few seconds (some monitors drop off the cable and return).
    #[cfg(feature = "drm")]
    pub fn suspend_under_shut_lid(&mut self) {
        let added = self.handle.insert_source(Timer::from_duration(UNPLUGGED_FOR), |_, _, state| {
            if state.sleep.lid_shut && !state.sleep.sleeping && state.console_in_front() && state.lid_would_suspend() {
                state.suspend(false);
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
        struct Manager(std::sync::mpsc::Sender<OwnedFd>, std::sync::mpsc::Sender<bool>);
        #[zbus::interface(name = "org.freedesktop.login1.Manager")]
        impl Manager {
            fn inhibit(&self, what: &str, _who: &str, _why: &str, mode: &str) -> zbus::zvariant::OwnedFd {
                assert_eq!((what, mode), ("sleep", "delay"));
                let (ours, theirs) = std::os::unix::net::UnixStream::pair().unwrap();
                self.0.send(ours.into()).unwrap();
                OwnedFd::from(theirs).into()
            }
            fn suspend(&self, interactive: bool) {
                self.1.send(interactive).unwrap();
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
        let (suspended, suspends) = std::sync::mpsc::channel();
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
        assert_eq!(suspends.recv_timeout(secs(5)).unwrap(), false);
        daemon.kill().unwrap();
        let _ = daemon.wait();
    }
}
