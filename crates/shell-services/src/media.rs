//! Now playing: the MPRIS players on the session bus, asked with `busctl --user`. The first one that plays or pauses is
//! the one the card shows. Seeking is offered only when the player says it can seek.

use crate::system::{output, unquote};

// A taskbar card gets the buttons of the player that is its own program (`buttons_for`).

const MOST_PLAYERS: usize = 8;
const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const ROOT: &str = "org.mpris.MediaPlayer2";
/// Programs that run many others: their name says nothing about which one a player belongs to.
const RUN_OTHERS: [&str; 10] = ["python", "python3", "node", "java", "electron", "sh", "bash", "flatpak", "bwrap", "xdg-dbus-proxy"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    /// The program's bus name, for the calls.
    pub player: String,
    pub title: String,
    /// The first artist; empty when the player names none.
    pub artist: String,
    pub playing: bool,
    pub can_seek: bool,
    /// Microseconds, as MPRIS counts them.
    pub position: i64,
    /// Microseconds; 0 when the player does not say.
    pub length: i64,
    /// The track's object path, which a seek names.
    pub track_id: String,
}

/// The `Control` calls of the card's buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    PlayPause,
    Play,
    Pause,
    Next,
    Previous,
    Stop,
}

impl Control {
    fn method(self) -> &'static str {
        match self {
            Self::PlayPause => "PlayPause",
            Self::Play => "Play",
            Self::Pause => "Pause",
            Self::Next => "Next",
            Self::Previous => "Previous",
            Self::Stop => "Stop",
        }
    }
}

/// The bus names of the MPRIS players in `busctl --user --no-legend list` text: the first word of each line.
fn parse_players(list: &str) -> Vec<String> {
    list.lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| name.starts_with(PREFIX))
        .map(str::to_owned)
        .collect()
}

/// The value of a `busctl get-property` answer, without its type letter: `s "Playing"` is `"Playing"`.
fn bus_value(text: &str) -> &str {
    text.trim()
        .split_once(' ')
        .map_or("", |(_, value)| value.trim())
}

/// What follows `"key"` in a metadata answer (`a{sv}`), starting at its type letter.
fn after_key<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let at = text.find(&format!("\"{key}\""))?;
    Some(&text[at + key.len() + 2..])
}

/// A string value in a metadata answer: `s "Title"` or `o "/path"`.
fn quoted(rest: &str) -> Option<String> {
    let (_, value) = rest.trim_start().split_once(' ')?;
    unquote(value.trim_start())
}

/// The first text of a list in a metadata answer: `as 2 "One" "Two"`.
fn first_of_list(rest: &str) -> Option<String> {
    let rest = rest.trim_start().strip_prefix("as ")?;
    let (count, texts) = rest.trim_start().split_once(' ')?;
    // after an empty list comes the next key, which is no artist
    if count == "0" {
        return None;
    }
    unquote(texts.trim_start())
}

/// An integer value in a metadata answer: `x 1234`.
fn number(rest: &str) -> Option<i64> {
    rest.split_whitespace().nth(1)?.parse().ok()
}

/// An object path as D-Bus allows it. A track id is the player's own text and goes to busctl as an argument.
fn is_object_path(path: &str) -> bool {
    path.starts_with('/')
        && path.len() <= 512
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '/')
}

/// Builds a track from the answers of one player: its status, whether it can seek, its position and its metadata.
/// None when it is stopped (nothing to show).
fn track_from(
    player: &str,
    status: &str,
    can_seek: &str,
    position: &str,
    metadata: &str,
) -> Option<Track> {
    let playing = match bus_value(status).trim_matches('"') {
        "Playing" => true,
        "Paused" => false,
        _ => return None,
    };
    Some(Track {
        player: player.to_owned(),
        title: after_key(metadata, "xesam:title")
            .and_then(quoted)
            .unwrap_or_default(),
        artist: after_key(metadata, "xesam:artist")
            .and_then(first_of_list)
            .unwrap_or_default(),
        playing,
        can_seek: bus_value(can_seek) == "true",
        position: bus_value(position).parse().unwrap_or(0),
        length: after_key(metadata, "mpris:length")
            .and_then(number)
            .unwrap_or(0),
        track_id: after_key(metadata, "mpris:trackid")
            .and_then(quoted)
            .filter(|path| is_object_path(path))
            .unwrap_or_else(|| "/org/mpris/MediaPlayer2/TrackList/NoTrack".to_owned()),
    })
}

fn property(player: &str, name: &str) -> Option<String> {
    output(
        "busctl",
        &[
            "--user",
            "--timeout=1",
            "get-property",
            player,
            PATH,
            PLAYER,
            name,
        ],
    )
}

fn read_track(player: &str) -> Option<Track> {
    let status = property(player, "PlaybackStatus")?;
    let can_seek = property(player, "CanSeek").unwrap_or_default();
    let position = property(player, "Position").unwrap_or_default();
    let metadata = property(player, "Metadata").unwrap_or_default();
    track_from(player, &status, &can_seek, &position, &metadata)
}

/// The file that keeps the player the last media key controlled.
const LAST: &str = "zohara-media-last";

/// The player a media key is for: one that plays, else the one the last key controlled if it is still there, else the
/// one with the track shown (`now_playing`), else the first there is (a stopped one still takes Play).
pub fn key_player() -> Option<String> {
    let track = now_playing();
    let list = output("busctl", &["--user", "--no-legend", "--no-pager", "list"])?;
    let playing = track.as_ref().filter(|t| t.playing).map(|t| t.player.as_str());
    let shown = track.as_ref().map(|t| t.player.as_str());
    choose(playing, remembered().as_deref(), shown, &parse_players(&list))
}

fn choose(playing: Option<&str>, remembered: Option<&str>, shown: Option<&str>, names: &[String]) -> Option<String> {
    let there = |name: &&str| names.iter().any(|n| n == name);
    playing
        .or(remembered.filter(there))
        .or(shown)
        .map(str::to_owned)
        .or_else(|| names.first().cloned())
}

/// Kept in the runtime directory and read only at the next key press.
pub fn remember(player: &str) {
    if let Some(path) = crate::control::runtime_file(LAST) {
        let _ = std::fs::write(path, player);
    }
}

fn remembered() -> Option<String> {
    use std::io::Read;
    let mut text = String::new();
    // a bus name is at most 255 characters
    std::fs::File::open(crate::control::runtime_file(LAST)?).ok()?.take(256).read_to_string(&mut text).ok()?;
    Some(text.trim().to_owned())
}

/// This player's track now; None when it is stopped or gone.
pub fn track_of(player: &str) -> Option<Track> {
    read_track(player)
}

/// The track to show: a playing player first, then a paused one. None when no player has one.
pub fn now_playing() -> Option<Track> {
    let list = output("busctl", &["--user", "--no-legend", "--no-pager", "list"])?;
    let mut tracks: Vec<Track> = parse_players(&list)
        .iter()
        // any program may take such a name, and as many as it likes
        .take(MOST_PLAYERS)
        .filter_map(|p| read_track(p))
        .collect();
    tracks.sort_by_key(|t| !t.playing);
    tracks.into_iter().next()
}

/// The buttons a player offers, for the card of its program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Buttons {
    pub player: String,
    pub previous: bool,
    /// `Pause` while it plays, else `Play`; `None` when the player does not offer it.
    pub play: Option<Control>,
    pub next: bool,
    playing: bool,
}

/// Whether a player is the program with this window id: by its `DesktopEntry`, or, only when it gives none, by the name of
/// its process. A dotted name matches a plain one by its last part (`org.videolan.vlc` and `vlc`), two dotted names only
/// in full.
fn belongs(app_id: &str, desktop_entry: &str, process: Option<&str>) -> bool {
    let plain = |s: &str| s.trim().trim_end_matches(".desktop").to_ascii_lowercase();
    let same = |a: &str, b: &str| {
        let last = |s: &str| s.rsplit('.').next().unwrap_or(s).to_owned();
        !a.is_empty() && !b.is_empty() && (a == b || (!a.contains('.') && last(b) == a) || (!b.contains('.') && last(a) == b))
    };
    let app = plain(app_id);
    let entry = plain(desktop_entry);
    if !entry.is_empty() {
        return same(&entry, &app);
    }
    process.map(plain).is_some_and(|p| !RUN_OTHERS.contains(&p.as_str()) && same(&p, &app))
}

/// The buttons from a player's answers. `None` when it offers none.
fn buttons_from(player: &str, status: &str, can: impl Fn(&str) -> bool) -> Option<Buttons> {
    let playing = bus_value(status).trim_matches('"') == "Playing";
    if !can("CanControl") {
        return None;
    }
    let play = match playing {
        true => can("CanPause").then_some(Control::Pause),
        false => can("CanPlay").then_some(Control::Play),
    };
    let buttons = Buttons { player: player.to_owned(), previous: can("CanGoPrevious"), play, next: can("CanGoNext"), playing };
    (buttons.previous || buttons.play.is_some() || buttons.next).then_some(buttons)
}

/// The name of the process that owns this bus name, as the bus says who that is.
fn process_of(player: &str) -> Option<String> {
    let answer = output(
        "busctl",
        &["--user", "--timeout=1", "--", "call", "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "GetConnectionUnixProcessID", "s", player],
    )?;
    let pid: u32 = bus_value(&answer).parse().ok()?;
    std::fs::read_to_string(format!("/proc/{pid}/comm")).ok().map(|name| name.trim().to_owned())
}

/// The buttons for the program with this window id: a playing player of it first. `None` when no player is its own.
pub fn buttons_for(app_id: &str) -> Option<Buttons> {
    let list = output("busctl", &["--user", "--no-legend", "--no-pager", "list"])?;
    let mut found: Vec<Buttons> = parse_players(&list)
        .iter()
        .take(MOST_PLAYERS)
        .filter_map(|player| {
            let entry = output("busctl", &["--user", "--timeout=1", "get-property", player, PATH, ROOT, "DesktopEntry"])
                .and_then(|answer| quoted(&answer))
                .unwrap_or_default();
            let process = if entry.is_empty() { process_of(player) } else { None };
            if !belongs(app_id, &entry, process.as_deref()) {
                return None;
            }
            let status = property(player, "PlaybackStatus")?;
            buttons_from(player, &status, |name| property(player, name).is_some_and(|v| bus_value(&v) == "true"))
        })
        .collect();
    found.sort_by_key(|b| !b.playing);
    found.into_iter().next()
}

/// Moves to `position` (microseconds) in the track. Only asked of a player that can seek.
pub fn seek(track: &Track, position: i64) -> bool {
    track.can_seek
        && output(
            "busctl",
            &[
                "--user",
                "--timeout=3",
                "--",
                "call",
                &track.player,
                PATH,
                PLAYER,
                "SetPosition",
                "ox",
                &track.track_id,
                &position.max(0).to_string(),
            ],
        )
        .is_some()
}

pub fn control(player: &str, what: Control) -> bool {
    output(
        "busctl",
        &[
            "--user",
            "--timeout=3",
            "--",
            "call",
            player,
            PATH,
            PLAYER,
            what.method(),
        ],
    )
    .is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_media_key_is_for_what_plays_then_what_was_last_controlled() {
        let names: Vec<String> = ["a", "b", "c"].map(|n| format!("{PREFIX}{n}")).to_vec();
        let name = |i: usize| Some(names[i].as_str());
        assert_eq!(choose(name(0), name(1), name(0), &names), Some(names[0].clone()), "playing beats remembered");
        assert_eq!(choose(None, name(1), name(0), &names), Some(names[1].clone()), "remembered beats the first paused");
        assert_eq!(choose(None, Some("org.mpris.MediaPlayer2.gone"), name(2), &names), Some(names[2].clone()), "a gone one is ignored");
        assert_eq!(choose(None, None, None, &names), Some(names[0].clone()));
        assert_eq!(choose(None, name(1), None, &[]), None);
    }

    const META: &str = r#"a{sv} 4 "mpris:trackid" o "/org/mpris/MediaPlayer2/track/7" "mpris:length" x 215000000 "xesam:title" s "Night Drive" "xesam:artist" as 1 "Someone""#;

    #[test]
    fn the_players_are_the_mpris_names_in_the_list() {
        let list = "org.freedesktop.DBus 1 x\norg.mpris.MediaPlayer2.vlc 42 vlc\n:1.9 50 y\norg.mpris.MediaPlayer2.spotify 77 s\n";
        assert_eq!(
            parse_players(list),
            vec![
                "org.mpris.MediaPlayer2.vlc",
                "org.mpris.MediaPlayer2.spotify"
            ]
        );
        assert!(parse_players("").is_empty());
    }

    #[test]
    fn a_playing_track_is_read_with_its_seek_and_its_length() {
        let track = track_from(
            "org.mpris.MediaPlayer2.vlc",
            "s \"Playing\"",
            "b true",
            "x 12000000",
            META,
        )
        .expect("playing");
        assert_eq!(track.title, "Night Drive");
        assert!(track.playing && track.can_seek);
        assert_eq!(track.position, 12_000_000);
        assert_eq!(track.length, 215_000_000);
        assert_eq!(track.track_id, "/org/mpris/MediaPlayer2/track/7");
    }

    #[test]
    fn a_player_belongs_to_its_program_by_entry_or_process() {
        assert!(belongs("vlc", "vlc", None));
        assert!(belongs("org.videolan.VLC", "vlc", None));
        assert!(belongs("spotify", "Spotify.desktop", None));
        assert!(belongs("python3", "python3", None), "its own entry says so");
        assert!(!belongs("org.example.player", "com.other.player", None), "two dotted names only in full");
        assert!(!belongs("firefox", "chromium", Some("firefox")), "a given entry is believed over the process");
        assert!(belongs("mpv", "", Some("mpv")));
        assert!(!belongs("python3", "", Some("python3")), "an interpreter is not a program's name");
        assert!(!belongs("mpv", "", None));
        assert!(!belongs("", "", Some("")));
    }

    #[test]
    fn only_the_offered_buttons_are_shown() {
        let all = buttons_from("p", "s \"Playing\"", |_| true).unwrap();
        assert_eq!((all.previous, all.play, all.next), (true, Some(Control::Pause), true));
        let paused = buttons_from("p", "s \"Paused\"", |n| n == "CanControl" || n == "CanPlay").unwrap();
        assert_eq!((paused.previous, paused.play, paused.next), (false, Some(Control::Play), false));
        assert_eq!(buttons_from("p", "s \"Playing\"", |n| n != "CanControl"), None);
        assert_eq!(buttons_from("p", "s \"Playing\"", |n| n == "CanControl"), None);
    }

    #[test]
    fn the_first_artist_is_read() {
        assert_eq!(first_of_list(" as 2 \"One \\\"X\\\"\" \"Two\"").as_deref(), Some("One \"X\""));
        assert_eq!(first_of_list(" as 0 \"mpris:length\" x 5").as_deref(), None);
        assert_eq!(first_of_list(" s \"One\""), None);
    }

    #[test]
    fn a_paused_track_without_seeking_has_no_seek_bar_to_drive() {
        let track = track_from("p", "s \"Paused\"", "b false", "x 5", META).expect("paused");
        assert!(!track.playing);
        assert!(!track.can_seek, "the player does not allow it");
    }

    #[test]
    fn a_stopped_player_has_nothing_to_show() {
        assert_eq!(
            track_from("p", "s \"Stopped\"", "b true", "x 0", META),
            None
        );
    }

    #[test]
    fn a_title_outside_ascii_and_with_quotes_is_read_whole() {
        let meta = r#"a{sv} 1 "xesam:title" s "The \"Best\" \303\251""#;
        let track = track_from("p", "s \"Playing\"", "b true", "x 0", meta).expect("playing");
        assert_eq!(track.title, "The \"Best\" é");
    }

    #[test]
    fn a_track_id_that_is_not_a_path_is_not_passed_on() {
        for bad in ["--host=elsewhere", "/a b", "", "/x;y"] {
            let meta = format!("a{{sv}} 1 \"mpris:trackid\" o \"{bad}\"");
            let track = track_from("p", "s \"Playing\"", "b true", "x 0", &meta).expect("playing");
            assert_eq!(track.track_id, "/org/mpris/MediaPlayer2/TrackList/NoTrack", "{bad}");
        }
    }

    #[test]
    fn missing_metadata_gives_plain_defaults() {
        let track = track_from("p", "s \"Playing\"", "b true", "x 0", "a{sv} 0").expect("playing");
        assert_eq!(track.title, "");
        assert_eq!(track.length, 0);
        assert_eq!(track.track_id, "/org/mpris/MediaPlayer2/TrackList/NoTrack");
    }
}
