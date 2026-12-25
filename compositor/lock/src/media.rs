//! Previous, play or pause and next for a playing program (MPRIS over the session bus). Everything on the bus happens in
//! a thread of its own with a time limit on each call: a program that hangs or lies can never hold up typing or the
//! lock. Title and artist are read only when the settings ask for them.

use std::{
    collections::HashMap,
    sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel},
    time::{Duration, Instant},
};

use smithay_client_toolkit::reexports::calloop::channel::Sender;
use zbus::{
    blocking::{Connection, connection},
    zvariant::OwnedValue,
};

use crate::lock_settings::one_line;

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
/// The longest one call may take, and one look at all the players together.
const CALL: Duration = Duration::from_millis(500);
const LOOK: Duration = Duration::from_secs(2);
/// How often they are looked at.
const EVERY: Duration = Duration::from_secs(1);
/// More players than this are not asked.
const MOST_PLAYERS: usize = 8;
/// Characters of a title and of an artist that are kept.
const MOST_NAME: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Previous,
    PlayPause,
    Next,
}

impl Control {
    fn method(self) -> &'static str {
        match self {
            Self::Previous => "Previous",
            Self::PlayPause => "PlayPause",
            Self::Next => "Next",
        }
    }
}

/// What the screen shows of the player that the buttons work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playing {
    pub playing: bool,
    /// Title and artist; empty unless the settings ask for them.
    pub title: String,
}

/// The player for the buttons, as (bus name, whether it plays): one that plays before one that pauses, and the one
/// already shown before another of its kind. Stopped ones are left out by the caller.
fn choose<'a>(players: &'a [(String, bool)], shown: Option<&str>) -> Option<&'a (String, bool)> {
    players.iter().min_by_key(|(name, playing)| (!playing, Some(name.as_str()) != shown, name.as_str()))
}

/// "Title – Artist", each cut short and free of control characters.
fn title_line(title: &str, artists: &[String]) -> String {
    let title = one_line(title, MOST_NAME);
    let artist = one_line(&artists.iter().take(4).map(|a| one_line(a, MOST_NAME)).collect::<Vec<_>>().join(", "), MOST_NAME);
    [title, artist].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" – ")
}

fn names(bus: &Connection) -> Option<Vec<String>> {
    let reply = bus.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "ListNames", &()).ok()?;
    let mut names: Vec<String> = reply.body().deserialize().ok()?;
    names.retain(|n| n.starts_with(PREFIX));
    names.sort();
    names.truncate(MOST_PLAYERS);
    Some(names)
}

fn properties(bus: &Connection, name: &str) -> Option<HashMap<String, OwnedValue>> {
    let reply = bus.call_method(Some(name), PATH, Some("org.freedesktop.DBus.Properties"), "GetAll", &(PLAYER,)).ok()?;
    reply.body().deserialize().ok()
}

fn text_of(value: Option<OwnedValue>) -> String {
    value.and_then(|v| String::try_from(v).ok()).unwrap_or_default()
}

/// The player for the buttons now and what may be said of it.
fn look(bus: &Connection, full: bool, shown: Option<&str>) -> Option<(String, Playing)> {
    let started = Instant::now();
    let mut players = Vec::new();
    let mut titles = HashMap::new();
    let mut found = names(bus)?;
    // the one shown is asked first, so that slow ones cannot push it out
    found.sort_by_key(|n| Some(n.as_str()) != shown);
    for name in found {
        if started.elapsed() > LOOK {
            break;
        }
        let Some(mut all) = properties(bus, &name) else { continue };
        let playing = match text_of(all.remove("PlaybackStatus")).as_str() {
            "Playing" => true,
            "Paused" => false,
            _ => continue,
        };
        if full {
            let mut about: HashMap<String, OwnedValue> = all.remove("Metadata").and_then(|v| HashMap::try_from(v).ok()).unwrap_or_default();
            let title = text_of(about.remove("xesam:title"));
            let artists: Vec<String> = about.remove("xesam:artist").and_then(|v| Vec::try_from(v).ok()).unwrap_or_default();
            titles.insert(name.clone(), title_line(&title, &artists));
        }
        players.push((name, playing));
    }
    let (name, playing) = choose(&players, shown)?;
    Some((name.clone(), Playing { playing: *playing, title: titles.remove(name).unwrap_or_default() }))
}

fn serve(bus: &Connection, full: bool, asked: &Receiver<Control>, changes: &Sender<Option<Playing>>) {
    let mut player: Option<String> = None;
    let mut said = None;
    loop {
        let next = look(bus, full, player.as_deref());
        let now = next.as_ref().map(|(_, playing)| playing.clone());
        player = next.map(|(name, _)| name);
        if now != said {
            if changes.send(now.clone()).is_err() {
                return;
            }
            said = now;
        }
        match asked.recv_timeout(EVERY) {
            Ok(control) => {
                if let Some(name) = player.as_deref() {
                    if let Err(e) = bus.call_method(Some(name), PATH, Some(PLAYER), control.method(), &()) {
                        eprintln!("zohara-lock: the player did not take {}: {e}", control.method());
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Starts the thread. Presses go into what is returned (`try_send`: never waiting), changes come out of `changes`.
pub fn watch(full: bool, changes: Sender<Option<Playing>>) -> SyncSender<Control> {
    let (press, asked) = sync_channel(4);
    let started = std::thread::Builder::new().name("media".into()).spawn(move || {
        match connection::Builder::session().and_then(|b| b.method_timeout(CALL).build()) {
            Ok(bus) => serve(&bus, full, &asked, &changes),
            Err(e) => eprintln!("zohara-lock: no media buttons: {e}"),
        }
    });
    if let Err(e) = started {
        eprintln!("zohara-lock: no media buttons: {e}");
    }
    press
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_playing_one_wins_and_the_shown_one_is_kept() {
        let p = |n: &str, on| (n.to_owned(), on);
        let players = [p("a", false), p("b", true), p("c", true)];
        assert_eq!(choose(&players, None).map(|p| p.0.as_str()), Some("b"));
        assert_eq!(choose(&players, Some("c")).map(|p| p.0.as_str()), Some("c"));
        assert_eq!(choose(&players, Some("a")).map(|p| p.0.as_str()), Some("b"));
        assert_eq!(choose(&[p("a", false), p("d", false)], Some("d")).map(|p| p.0.as_str()), Some("d"));
        assert_eq!(choose(&[], Some("a")), None);
    }

    #[test]
    fn a_hostile_title_is_cut_and_cleaned() {
        let long = "x".repeat(100_000);
        let line = title_line(&format!("a\nb\u{202e}{long}"), &vec![long.clone(); 50]);
        assert!(line.chars().count() <= 2 * MOST_NAME + 3);
        assert!(!line.chars().any(|c| c.is_control() || c == '\u{202e}'));
        assert_eq!(title_line("Song", &["A".into(), "B".into()]), "Song – A, B");
        assert_eq!(title_line("", &[]), "");
    }

    /// A stand-in player on a bus of its own.
    struct Fake {
        title: &'static str,
        slow: bool,
        told: std::sync::mpsc::Sender<&'static str>,
    }

    #[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
    impl Fake {
        fn previous(&self) {
            let _ = self.told.send("Previous");
        }
        fn play_pause(&self) {
            let _ = self.told.send("PlayPause");
        }
        fn next(&self) {
            let _ = self.told.send("Next");
        }
        #[zbus(property)]
        fn playback_status(&self) -> String {
            if self.slow {
                std::thread::sleep(Duration::from_secs(4));
            }
            "Playing".into()
        }
        #[zbus(property)]
        fn metadata(&self) -> HashMap<String, OwnedValue> {
            let value = |v: zbus::zvariant::Value<'_>| OwnedValue::try_from(v).expect("a value");
            HashMap::from([("xesam:title".to_owned(), value(self.title.into())), ("xesam:artist".to_owned(), value(vec!["Somebody"].into()))])
        }
    }

    struct Daemon(std::process::Child);
    impl Drop for Daemon {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn talks_to_a_player_and_does_not_wait_for_one_that_hangs() {
        use std::io::BufRead;
        let started = std::process::Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(std::process::Stdio::piped()).spawn();
        let Ok(child) = started else {
            eprintln!("skipped: no dbus-daemon here");
            return;
        };
        let mut daemon = Daemon(child);
        let mut address = String::new();
        std::io::BufReader::new(daemon.0.stdout.take().expect("its output")).read_line(&mut address).expect("an address");
        let bus = || connection::Builder::address(address.trim()).expect("an address");
        let (told, heard) = std::sync::mpsc::channel();
        let player = |name: &str, title, slow| {
            bus().name(format!("{PREFIX}{name}")).expect("a name").serve_at(PATH, Fake { title, slow, told: told.clone() }).expect("served").build().expect("connected")
        };
        // asked first, by its name
        let _slow = player("aaa", "never seen", true);
        let _good = player("good", "Song", false);

        let ours = bus().method_timeout(CALL).build().expect("connected");
        let at = Instant::now();
        let (name, playing) = look(&ours, true, None).expect("the good one");
        assert!(at.elapsed() < LOOK + CALL, "{:?}", at.elapsed());
        assert_eq!((name.as_str(), playing.title.as_str(), playing.playing), ("org.mpris.MediaPlayer2.good", "Song – Somebody", true));
        let (_, quiet) = look(&ours, false, Some(&name)).expect("still there");
        assert_eq!(quiet.title, "", "no title unless the settings ask for it");

        let (press, asked) = sync_channel(4);
        let (changes, _kept) = smithay_client_toolkit::reexports::calloop::channel::channel();
        let thread = std::thread::spawn(move || serve(&ours, false, &asked, &changes));
        for control in [Control::PlayPause, Control::Next, Control::Previous] {
            press.send(control).expect("taken");
            assert_eq!(heard.recv_timeout(Duration::from_secs(10)), Ok(control.method()));
        }
        drop(press);
        thread.join().expect("ends when the lock does");
    }
}
