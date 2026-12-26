//! Turning the built-in screen with the laptop. A sensor service (`iio-sensor-proxy`, optional, see the PKGBUILD) says
//! which way the laptop is held. Only the built-in panel turns, and only while turning is wanted: `[display]
//! auto_rotate` is `tablet` (the default: while tablet mode is on), `always` or `never`. A new position must hold for
//! `HOLD` before the panel follows it. Rotation lock (Super+O, or its quick settings tile) keeps the turn the panel has
//! when it is locked; the lock and that turn are kept in `zohara/rotation` under `XDG_STATE_HOME` across sign-ins. A turn
//! from the sensor is never saved to the screens' settings. Without a sensor nothing here changes: the screens are only
//! touched while the sensor is followed, and once afterwards to give the settings' turn back.
//!
//! The D-Bus side (`listen`) runs on a thread of its own: the compositor never waits for it. The decisions are plain
//! functions below, so they can be tested without a sensor.

use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use smithay::{
    reexports::calloop::{
        channel::{self, Sender},
        timer::{TimeoutAction, Timer},
    },
    utils::Transform,
};
use zbus::{
    blocking::{Connection, Proxy, connection, proxy::Builder},
    proxy::CacheProperties,
    zvariant::OwnedValue,
};

use crate::state::State;

/// How long a new position must hold before the panel follows it.
pub const HOLD: Duration = Duration::from_millis(500);

/// The orientation word the sensor service gives, as the turn of the panel. Any other word is not a turn.
pub fn turn_of_word(word: &str) -> Option<Transform> {
    match word {
        "normal" => Some(Transform::Normal),
        "left-up" => Some(Transform::_90),
        "bottom-up" => Some(Transform::_180),
        "right-up" => Some(Transform::_270),
        _ => None,
    }
}

/// Keeps a position the sensor reports only once it has held for `HOLD`. A flicker back to the settled position, or
/// to another one, starts the wait again.
#[derive(Debug, Default)]
pub struct Settle {
    seen: Option<(Transform, Instant)>,
    settled: Option<Transform>,
}

impl Settle {
    /// The position reported now. Returns it when it has just held long enough to be followed (once per change).
    pub fn offer(&mut self, position: Transform, now: Instant) -> Option<Transform> {
        let since = match self.seen {
            Some((seen, since)) if seen == position => since,
            _ => {
                self.seen = Some((position, now));
                now
            }
        };
        if self.settled != Some(position) && now.saturating_duration_since(since) >= HOLD {
            self.settled = Some(position);
            return Some(position);
        }
        None
    }

    /// The position the panel is to follow, once one has held.
    pub fn settled(&self) -> Option<Transform> {
        self.settled
    }
}

/// Whether the sensor is followed at all: `auto_rotate` is `always`, or `tablet` while tablet mode is on. Needs a
/// sensor that is there.
pub fn follows(auto_rotate: &str, tablet: bool, sensor: bool) -> bool {
    sensor
        && match auto_rotate {
            "always" => true,
            "tablet" => tablet,
            _ => false,
        }
}

/// The turn the built-in panel should have now. Not followed: the turn the settings give it. Followed and locked: the
/// turn kept by the lock. Followed: the sensor's settled position, or the present turn until the sensor has said one.
pub fn panel_turn(follows: bool, locked: Option<Transform>, present: Transform, sensed: Option<Transform>, settings: Transform) -> Transform {
    if !follows { settings } else { locked.or(sensed).unwrap_or(present) }
}

fn word_of(turn: Transform) -> Option<&'static str> {
    ["normal", "left-up", "bottom-up", "right-up"].into_iter().find(|w| turn_of_word(w) == Some(turn))
}

/// What the lock file says: whether it is locked, and the turn it was locked at when that is one of the four. The text
/// is `locked`, or `locked WORD` with the sensor's word; anything else (or no file) is unlocked.
pub fn lock_in(text: &str) -> (bool, Option<Transform>) {
    let mut words = text.split_whitespace();
    match (words.next(), words.next(), words.next()) {
        (Some("locked"), None, _) => (true, None),
        (Some("locked"), Some(word), None) => match turn_of_word(word) {
            Some(turn) => (true, Some(turn)),
            None => (false, None),
        },
        _ => (false, None),
    }
}

/// What the lock file says for `locked` at `kept`.
pub fn lock_text(locked: bool, kept: Option<Transform>) -> String {
    match (locked, kept.and_then(word_of)) {
        (true, Some(word)) => format!("locked {word}\n"),
        (true, None) => "locked\n".into(),
        (false, _) => "unlocked\n".into(),
    }
}

/// Where the lock file is: under `XDG_STATE_HOME`, or else under `~/.local/state`. Relative paths are not used.
pub fn lock_path_from(state: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let absolute = |p: &OsString| Some(PathBuf::from(p)).filter(|p| p.is_absolute());
    let dir = state.as_ref().and_then(absolute).or_else(|| home.as_ref().and_then(absolute).map(|h| h.join(".local/state")))?;
    Some(dir.join("zohara/rotation"))
}

/// The lock file's path in this session, if there is a home directory.
pub fn lock_path() -> Option<PathBuf> {
    lock_path_from(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"))
}

/// What the lock file at `file` says (see `lock_in`). Missing, unreadable, too big or junk: unlocked.
pub fn read_lock(file: &Path) -> (bool, Option<Transform>) {
    let unlocked = (false, None);
    let Ok(meta) = std::fs::metadata(file) else { return unlocked };
    if !meta.is_file() || meta.len() > 64 {
        return unlocked;
    }
    std::fs::read_to_string(file).map_or(unlocked, |text| lock_in(&text))
}

/// What the sensor thread tells the compositor.
pub enum Event {
    /// The service has an accelerometer (or not): nothing is claimed or turned without one.
    Present(bool),
    /// The orientation word the sensor gives now.
    Position(String),
}

/// The turning state the compositor keeps. The sensor thread's messages arrive through a calloop channel; the claims go
/// to a worker thread, so that the compositor never waits on D-Bus.
#[derive(Default)]
pub struct Rotation {
    /// A sensor is there.
    pub sensor: bool,
    /// The lock: the panel keeps its turn.
    pub locked: bool,
    /// The turn the panel had when it was locked.
    kept: Option<Transform>,
    /// The panel was turned for the sensor and has not been given the settings' turn back.
    turned: bool,
    /// A turn that did not take: it is not asked for again each round.
    refused: Option<Transform>,
    /// The sensor is claimed, as last asked.
    claimed: bool,
    /// The latest position the sensor reported.
    reading: Option<Transform>,
    settle: Settle,
    /// The text last written to the shell's state file.
    written: Option<String>,
    want: Option<std::sync::mpsc::Sender<bool>>,
}

/// The system's bus, or for tests the one `ZOHARA_SENSOR_BUS` names (where a stand-in sensor service listens).
fn connect() -> zbus::Result<Connection> {
    match std::env::var("ZOHARA_SENSOR_BUS") {
        Ok(address) => connection::Builder::address(address.as_str())?.build(),
        Err(_) => Connection::system(),
    }
}

const SERVICE: &str = "net.hadess.SensorProxy";
const PATH: &str = "/net/hadess/SensorProxy";

fn sensor_proxy(connection: &Connection) -> zbus::Result<Proxy<'static>> {
    // nothing kept from before: the position is asked each time
    Builder::new(connection)
        .destination(SERVICE)?
        .path(PATH)?
        .interface(SERVICE)?
        .cache_properties(CacheProperties::No)
        .build()
}

/// Runs on a thread of its own: reads whether there is a sensor, then each position the service announces.
fn listen(connection: Connection, events: Sender<Event>) -> zbus::Result<()> {
    let proxy = sensor_proxy(&connection)?;
    let present: bool = proxy.get_property("HasAccelerometer")?;
    if events.send(Event::Present(present)).is_err() || !present {
        return Ok(());
    }
    if let Ok(word) = proxy.get_property::<String>("AccelerometerOrientation") {
        let _ = events.send(Event::Position(word));
    }
    let properties = Builder::<Proxy<'static>>::new(&connection)
        .destination(SERVICE)?
        .path(PATH)?
        .interface("org.freedesktop.DBus.Properties")?
        .build()?;
    for signal in properties.receive_signal("PropertiesChanged")? {
        let Ok((interface, changed, _)) = signal.body().deserialize::<(String, HashMap<String, OwnedValue>, Vec<String>)>() else {
            continue;
        };
        if interface != SERVICE {
            continue;
        }
        if let Some(word) = changed.get("AccelerometerOrientation").and_then(|v| String::try_from(v.clone()).ok()) {
            if events.send(Event::Position(word)).is_err() {
                break;
            }
        }
    }
    Ok(())
}

/// Whether the bus says that there is no such service, which is how most computers are: nothing is wrong then.
fn not_there(error: &zbus::Error) -> bool {
    let name = match error {
        zbus::Error::MethodError(name, _, _) => name.as_str(),
        zbus::Error::FDO(e) => return matches!(**e, zbus::fdo::Error::ServiceUnknown(_) | zbus::fdo::Error::NameHasNoOwner(_)),
        _ => return false,
    };
    matches!(name, "org.freedesktop.DBus.Error.ServiceUnknown" | "org.freedesktop.DBus.Error.NameHasNoOwner")
}

/// Runs on a thread of its own: claims and releases the sensor in the order they were asked. After a claim the position
/// is read: the service announces only changes, and the laptop may have been turned while nobody held the sensor.
fn claims(connection: Connection, wanted: std::sync::mpsc::Receiver<bool>, events: Sender<Event>) {
    let Ok(proxy) = sensor_proxy(&connection) else { return };
    for claim in wanted {
        let method = if claim { "ClaimAccelerometer" } else { "ReleaseAccelerometer" };
        if let Err(e) = proxy.call_noreply(method, &()) {
            eprintln!("zohara-session: the sensor could not be {}: {e}", if claim { "claimed" } else { "released" });
        } else if claim && let Ok(word) = proxy.get_property::<String>("AccelerometerOrientation") {
            let _ = events.send(Event::Position(word));
        }
    }
}

impl Rotation {
    /// The panel is turned for the sensor now.
    pub fn turned(&self) -> bool {
        self.turned
    }
}

impl State {
    /// Starts listening to the sensor service. Without a system bus or the service nothing is turned. The lock is read
    /// from its file, so that it is kept across sign-ins.
    pub fn watch_rotation(&mut self) {
        (self.rotation.locked, self.rotation.kept) = lock_path().map_or((false, None), |file| read_lock(&file));
        let (events, from_thread) = channel::channel::<Event>();
        let added = self.handle.insert_source(from_thread, |event, _, state| {
            if let channel::Event::Msg(event) = event {
                state.rotation_event(event);
            }
        });
        if let Err(e) = added {
            eprintln!("zohara-session: the screen does not turn with the sensor: {e}");
            return;
        }
        let (want, wanted) = std::sync::mpsc::channel::<bool>();
        self.rotation.want = Some(want);
        std::thread::spawn(move || {
            let Ok(connection) = connect() else { return };
            let (worker, positions) = (connection.clone(), events.clone());
            std::thread::spawn(move || claims(worker, wanted, positions));
            match listen(connection, events) {
                Err(e) if not_there(&e) => println!("zohara-session: no sensor service, the screen does not turn by itself"),
                Err(e) => eprintln!("zohara-session: the sensor service does not answer: {e}"),
                Ok(()) => {}
            }
        });
    }

    fn rotation_event(&mut self, event: Event) {
        match event {
            Event::Present(present) => self.rotation.sensor = present,
            Event::Position(word) => {
                let Some(turn) = turn_of_word(&word) else { return };
                self.rotation.reading = Some(turn);
                // a round just after the hold, since nothing else may come before it (the hold starts a moment after this)
                let _ = self.handle.insert_source(Timer::from_duration(HOLD + Duration::from_millis(20)), |_, _, state| {
                    state.sync_rotation();
                    TimeoutAction::Drop
                });
            }
        }
        self.sync_rotation();
    }

    /// Called every round: claims the sensor while turning is wanted, follows a settled position, and tells the shell.
    pub fn sync_rotation(&mut self) {
        if let Some(turn) = self.rotation.reading {
            self.rotation.settle.offer(turn, Instant::now());
        }
        let auto = self.config.display.auto_rotate.clone().unwrap_or_else(|| "tablet".into());
        let wanted = follows(&auto, self.tablet.on, self.rotation.sensor);
        if wanted != self.rotation.claimed {
            self.rotation.claimed = wanted;
            if !wanted {
                // what was said before the release is old by the next claim
                (self.rotation.reading, self.rotation.settle) = (None, Settle::default());
            }
            if let Some(want) = &self.rotation.want {
                let _ = want.send(wanted);
            }
        }
        let text = format!("locked {}\nsensor {}\n", if self.rotation.locked { "yes" } else { "no" }, if self.rotation.sensor { "yes" } else { "no" });
        if self.rotation.written.as_deref() != Some(text.as_str()) {
            self.write_file("zohara-rotation", &text);
            self.rotation.written = Some(text);
        }
        // the screens are touched only while the sensor is followed, and once after that to give the settings' turn back
        if !wanted && !self.rotation.turned {
            self.rotation.refused = None;
            return;
        }
        // nothing turns while a finger, a button or a dragged window is in the way
        if self.buttons_down > 0 || !self.fingers.is_empty() || self.seat.get_pointer().is_some_and(|p| p.is_grabbed()) {
            return;
        }
        let Some((present, settings)) = self.panel_turns() else { return };
        let locked = self.rotation.locked.then(|| self.rotation.kept.unwrap_or(present));
        let target = panel_turn(wanted, locked, present, self.rotation.settle.settled(), settings);
        self.rotation.turned &= wanted;
        if target == present {
            self.rotation.refused = None;
            return;
        }
        if self.rotation.refused == Some(target) {
            return;
        }
        self.rotation.turned = wanted;
        if let Err(e) = self.turn_panel(target) {
            eprintln!("zohara-session: the screen could not be turned: {e}");
        }
        if self.panel_turns().is_some_and(|(lit, _)| lit != target) {
            self.rotation.refused = Some(target);
        }
    }

    /// The rotation lock is switched on or off (Super+O, the quick settings tile). On: the panel keeps its turn. With no
    /// sensor there is nothing to lock and nothing changes.
    pub fn set_rotation_lock(&mut self, on: Option<bool>) {
        let locked = on.unwrap_or(!self.rotation.locked);
        if !self.rotation.sensor || locked == self.rotation.locked {
            return;
        }
        self.rotation.locked = locked;
        self.rotation.kept = self.panel_turns().filter(|_| locked).map(|(present, _)| present);
        if let Some(file) = lock_path() {
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(e) = std::fs::write(&file, lock_text(locked, self.rotation.kept)) {
                eprintln!("zohara-session: the rotation lock could not be kept: {e}");
            }
        }
        eprintln!("zohara-session: rotation {}", if locked { "locked" } else { "unlocked" });
        if self.config.notices.rotation_lock && !self.lock.locked {
            self.spawn(&format!("exec zohara-shell --notice rotation-lock {}", if locked { "on" } else { "off" }));
        }
        self.sync_rotation();
    }

    #[cfg(feature = "drm")]
    fn panel_turns(&self) -> Option<(Transform, Transform)> {
        self.panel_turns_now()
    }

    #[cfg(not(feature = "drm"))]
    fn panel_turns(&self) -> Option<(Transform, Transform)> {
        None
    }

    #[cfg(feature = "drm")]
    fn turn_panel(&mut self, turn: Transform) -> Result<(), String> {
        self.turn_panel_now(turn)
    }

    #[cfg(not(feature = "drm"))]
    fn turn_panel(&mut self, _turn: Transform) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn a_missing_service_is_told_from_one_that_fails() {
        use zbus::fdo::Error;
        assert!(not_there(&zbus::Error::FDO(Box::new(Error::ServiceUnknown("x".into())))));
        assert!(not_there(&zbus::Error::FDO(Box::new(Error::NameHasNoOwner("x".into())))));
        assert!(!not_there(&zbus::Error::FDO(Box::new(Error::AccessDenied("x".into())))));
        assert!(!not_there(&zbus::Error::InterfaceNotFound));
    }

    #[test]
    fn the_four_positions_are_the_four_turns_and_other_words_are_not() {
        assert_eq!(turn_of_word("normal"), Some(Transform::Normal));
        assert_eq!(turn_of_word("left-up"), Some(Transform::_90));
        assert_eq!(turn_of_word("bottom-up"), Some(Transform::_180));
        assert_eq!(turn_of_word("right-up"), Some(Transform::_270));
        assert_eq!(turn_of_word("undefined"), None);
        assert_eq!(turn_of_word(""), None);
        assert_eq!(turn_of_word("Left-Up"), None);
    }

    #[test]
    fn a_position_must_hold_for_the_hold_time_before_it_is_followed() {
        let start = Instant::now();
        let mut settle = Settle::default();
        assert_eq!(settle.offer(Transform::_90, start), None);
        assert_eq!(settle.offer(Transform::_90, start + Duration::from_millis(499)), None);
        assert_eq!(settle.offer(Transform::_90, start + HOLD), Some(Transform::_90));
        assert_eq!(settle.offer(Transform::_90, start + HOLD * 3), None, "once per change");
        assert_eq!(settle.settled(), Some(Transform::_90));
    }

    #[test]
    fn a_flicker_is_ignored_and_restarts_the_wait() {
        let start = Instant::now();
        let mut settle = Settle::default();
        settle.offer(Transform::_90, start);
        settle.offer(Transform::_180, start + Duration::from_millis(300));
        assert_eq!(settle.offer(Transform::_90, start + Duration::from_millis(600)), None, "back before it held");
        assert_eq!(settle.offer(Transform::_90, start + Duration::from_millis(1100)), Some(Transform::_90));
        assert_eq!(settle.settled(), Some(Transform::_90));
    }

    #[test]
    fn a_settled_turn_going_back_to_normal_is_followed_again() {
        let start = Instant::now();
        let mut settle = Settle::default();
        settle.offer(Transform::_90, start);
        settle.offer(Transform::_90, start + HOLD);
        settle.offer(Transform::Normal, start + HOLD * 2);
        assert_eq!(settle.offer(Transform::Normal, start + HOLD * 3), Some(Transform::Normal));
    }

    #[test]
    fn the_decision_table_of_auto_rotate_tablet_and_sensor() {
        // (auto_rotate, tablet, sensor) -> followed
        let cases = [
            ("tablet", true, true, true),
            ("tablet", false, true, false),
            ("always", false, true, true),
            ("always", true, true, true),
            ("never", true, true, false),
            ("never", false, true, false),
            ("tablet", true, false, false),
            ("always", true, false, false),
            ("sometimes", true, true, false),
            ("", true, true, false),
        ];
        for (auto, tablet, sensor, want) in cases {
            assert_eq!(follows(auto, tablet, sensor), want, "{auto} tablet {tablet} sensor {sensor}");
        }
    }

    #[test]
    fn the_panel_turn_settings_lock_and_sensor() {
        let normal = Transform::Normal;
        // not followed: the settings' own turn, whatever is present or locked
        assert_eq!(panel_turn(false, None, Transform::_90, Some(Transform::_180), normal), normal);
        assert_eq!(panel_turn(false, Some(Transform::_90), Transform::_90, None, normal), normal);
        // followed and unlocked: the sensor's position
        assert_eq!(panel_turn(true, None, normal, Some(Transform::_270), normal), Transform::_270);
        // followed, no position yet: the present turn stays
        assert_eq!(panel_turn(true, None, Transform::_90, None, normal), Transform::_90);
        // locked: the kept turn, whatever the sensor says, also after the panel was at the settings' turn meanwhile
        assert_eq!(panel_turn(true, Some(Transform::_90), normal, Some(Transform::_180), normal), Transform::_90);
    }

    #[test]
    fn the_lock_file_says_locked_and_at_which_turn_and_nothing_else_is_locked() {
        assert_eq!(lock_in("locked\n"), (true, None));
        assert_eq!(lock_in("  locked left-up\n"), (true, Some(Transform::_90)));
        for junk in ["unlocked\n", "locked please", "locked left-up now", "\u{0}\u{1}junk", ""] {
            assert_eq!(lock_in(junk), (false, None), "{junk:?}");
        }
        for turn in [Transform::Normal, Transform::_90, Transform::_180, Transform::_270] {
            assert_eq!(lock_in(&lock_text(true, Some(turn))), (true, Some(turn)));
        }
        assert_eq!(lock_text(true, None), "locked\n");
        assert_eq!(lock_text(false, Some(Transform::_90)), "unlocked\n");
    }

    #[test]
    fn the_lock_file_is_under_the_state_home_or_the_home() {
        let got = lock_path_from(Some("/s".into()), Some("/h".into()));
        assert_eq!(got, Some(PathBuf::from("/s/zohara/rotation")));
        assert_eq!(lock_path_from(None, Some("/h".into())), Some(PathBuf::from("/h/.local/state/zohara/rotation")));
        assert_eq!(lock_path_from(Some("relative".into()), Some("/h".into())), Some(PathBuf::from("/h/.local/state/zohara/rotation")));
        assert_eq!(lock_path_from(None, None), None);
    }

    #[test]
    fn a_lock_file_with_junk_or_too_big_is_unlocked() {
        let dir = std::env::temp_dir().join(format!("zohara-rotate-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("rotation");
        assert!(!read_lock(&file).0, "missing");
        std::fs::write(&file, "locked right-up\n").unwrap();
        assert_eq!(read_lock(&file), (true, Some(Transform::_270)));
        std::fs::write(&file, format!("locked{}", " ".repeat(100))).unwrap();
        assert!(!read_lock(&file).0, "too big");
        std::fs::write(&file, [0xff, 0xfe, 0x00]).unwrap();
        assert!(!read_lock(&file).0, "not text");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
