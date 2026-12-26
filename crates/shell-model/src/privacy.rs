//! Privacy signs: which programs record sound, use the camera or read the screen now. Pure: the listings of `pactl`,
//! the names of the programs holding a camera and the compositor's file are passed in. Names are hostile text: they
//! are cleaned and bounded here before anything shows them.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use crate::preset::{BarConfig, BarVisibility, PartSpec};

/// The most names kept for each sign: a longer list is cut, not drawn.
pub const MOST_USERS: usize = 16;

/// The longest name shown, in characters.
pub const NAME_LENGTH: usize = 40;

/// A sign stays this long after the last program that needed it stopped: a screenshot is short, and must still show.
pub const HOLD: Duration = Duration::from_secs(2);

/// The programs that use each sign now, in the order they were found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Users {
    pub microphone: Vec<String>,
    pub camera: Vec<String>,
    pub screen: Vec<String>,
}

impl Users {
    /// Whether any sign is wanted.
    pub fn any(&self) -> bool {
        !(self.microphone.is_empty() && self.camera.is_empty() && self.screen.is_empty())
    }

    /// The lines for the tooltip and quick settings: `Microphone: Firefox`, one for each sign in use.
    pub fn lines(&self) -> Vec<String> {
        [("Microphone", &self.microphone), ("Camera", &self.camera), ("Screen", &self.screen)]
            .into_iter()
            .filter(|(_, names)| !names.is_empty())
            .map(|(what, names)| format!("{what}: {}", names.join(", ")))
            .collect()
    }
}

/// A name a program gave for itself, made safe to show: letters, digits and a few signs stay, everything else becomes a
/// space; it is cut to `NAME_LENGTH` characters. None when nothing is left.
pub fn clean_name(text: &str) -> Option<String> {
    let kept: String = text
        .chars()
        .map(|c| if c.is_alphanumeric() || " -_.+()&:".contains(c) { c } else { ' ' })
        .collect();
    let words: Vec<&str> = kept.split_whitespace().collect();
    let joined = words.join(" ");
    let cut: String = joined.chars().take(NAME_LENGTH).collect();
    let cut = cut.trim().to_owned();
    (!cut.is_empty()).then_some(cut)
}

/// Cleans every name, drops the repeats and keeps at most `MOST_USERS`. A name with nothing left is "Program", never
/// dropped: a program must not hide its sign by the name it gives itself.
pub fn names<I, S>(found: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut out: Vec<String> = Vec::new();
    for raw in found {
        let name = clean_name(raw.as_ref()).unwrap_or_else(|| "Program".to_owned());
        if !out.contains(&name) {
            out.push(name);
        }
        if out.len() == MOST_USERS {
            break;
        }
    }
    out
}

/// The sources of `pactl list short sources`: each one's number and name (`index<TAB>name<TAB>...`).
pub fn parse_short_sources(text: &str) -> Vec<(u32, String)> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let index = parts.next()?.trim().parse().ok()?;
            Some((index, parts.next()?.trim().to_owned()))
        })
        .collect()
}

/// The numbers of the monitor sources: a monitor is the sound of an output, which a program may record without it
/// being the microphone.
pub fn monitor_numbers(sources: &[(u32, String)]) -> Vec<u32> {
    sources.iter().filter(|(_, name)| name.ends_with(".monitor")).map(|(index, _)| *index).collect()
}

/// A property's value in `pactl` output: `application.name = "VLC"`.
fn property(line: &str, key: &str) -> Option<String> {
    let value = line.strip_prefix(key)?.strip_prefix(" = ")?;
    Some(value.trim().trim_matches('"').to_owned())
}

/// The recording streams of `pactl list short source-outputs`: each one's number and the number of its source. The
/// columns are the sound server's own, so no name a program chose is read here.
pub fn parse_short_outputs(text: &str) -> Vec<(u32, u32)> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let index = parts.next()?.trim().parse().ok()?;
            Some((index, parts.next()?.trim().parse().ok()?))
        })
        .collect()
}

/// The program names of `pactl list source-outputs`, by stream number. Only for showing: a property may hold new
/// lines, so what this text says never decides whether a stream counts.
pub fn parse_output_names(list: &str) -> HashMap<u32, String> {
    let mut names = HashMap::new();
    let mut now = None;
    for raw in list.lines() {
        let line = raw.trim();
        if let Some(number) = line.strip_prefix("Source Output #") {
            now = number.parse::<u32>().ok();
        } else if let (Some(index), Some(value)) = (now, property(line, "application.name")) {
            names.entry(index).or_insert(value);
        }
    }
    names
}

/// The programs recording from a microphone: every stream whose source is not the monitor of an output. The desktop
/// itself has no level meter, and no stream is left out for its name: any program could take that name.
pub fn microphone_users(streams: &[(u32, u32)], monitors: &[u32], by_stream: &HashMap<u32, String>) -> Vec<String> {
    names(
        streams
            .iter()
            .filter(|(_, source)| !monitors.contains(source))
            .map(|(index, _)| by_stream.get(index).map_or("Program", String::as_str)),
    )
}

/// The programs fed by a camera, from `pw-link -l`: a camera is a node WirePlumber names `v4l2_input.` or
/// `libcamera_input.`, and each `|->` line under one of its ports is a program reading it.
pub fn parse_camera_links(text: &str) -> Vec<String> {
    let mut camera = false;
    let mut found: Vec<String> = Vec::new();
    for line in text.lines() {
        if !line.starts_with(char::is_whitespace) {
            camera = line.starts_with("v4l2_input.") || line.starts_with("libcamera_input.");
        } else if camera && let Some(to) = line.trim_start().strip_prefix("|->") {
            let to = to.trim();
            found.push(to.rsplit_once(':').map_or(to, |(node, _)| node).to_owned());
        }
    }
    names(found)
}

/// Both ways of seeing a camera put together: the programs PipeWire feeds, and those holding the device. When PipeWire
/// names who it feeds, the sound server's own processes (which hold the device for them) are not listed beside them.
pub fn camera_users(linked: Vec<String>, holders: Vec<String>) -> Vec<String> {
    let fed = !linked.is_empty();
    let holders = holders.into_iter().filter(|name| !(fed && (name == "pipewire" || name == "wireplumber")));
    names(linked.into_iter().chain(holders))
}

/// Whether the taskbar's own signs can be counted on to be seen: a bar that always stays holds the status button, and
/// no window fills a screen (it would cover the bar). When not, a small sign of its own is shown over everything.
pub fn bar_shows_signs(bars: &[BarConfig], fullscreen: bool) -> bool {
    !fullscreen
        && bars.iter().any(|bar| {
            bar.visibility == BarVisibility::Always && bar.part.iter().any(|p| matches!(p, PartSpec::QuickSettings { .. }))
        })
}

/// Whether a `/proc/<pid>/fd` link is a video device (`/dev/video0` and the like).
pub fn is_video_device(link: &str) -> bool {
    link.strip_prefix("/dev/video").is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

/// The compositor's screen-reader file: one program per line.
pub fn parse_screen_file(text: &str) -> Vec<String> {
    names(text.lines().filter(|line| !line.trim().is_empty()))
}

/// Holds each sign for `HOLD` after the last time it was wanted, so a short screenshot still shows.
#[derive(Debug, Default)]
pub struct Holder {
    shown: Users,
    until: Option<Instant>,
}

impl Holder {
    /// What to show at `now`, given what was found.
    pub fn update(&mut self, now: Instant, found: Users) -> &Users {
        if found.any() {
            self.shown = found;
            self.until = Some(now + HOLD);
        } else if self.until.is_none_or(|t| now >= t) {
            self.shown = Users::default();
            self.until = None;
        }
        &self.shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_keeps_letters_and_drops_what_could_hide_in_it() {
        assert_eq!(clean_name("Firefox").as_deref(), Some("Firefox"));
        assert_eq!(clean_name("  Zoom\tMeeting  ").as_deref(), Some("Zoom Meeting"));
        assert_eq!(clean_name("a\"b'c\\d;e$f").as_deref(), Some("a b c d e f"));
        assert_eq!(clean_name("\u{1b}[31m"), Some("31m".to_owned()));
        assert_eq!(clean_name("\"\\'"), None);
        assert_eq!(clean_name(""), None);
    }

    #[test]
    fn a_long_name_is_cut() {
        let long = "x".repeat(200);
        assert_eq!(clean_name(&long).unwrap().chars().count(), NAME_LENGTH);
    }

    #[test]
    fn names_are_unique_and_capped() {
        let many: Vec<String> = (0..40).map(|i| format!("App{i}")).collect();
        let kept = names(many.iter().chain(many.iter()));
        assert_eq!(kept.len(), MOST_USERS);
        assert_eq!(names(["A", "A", "B"]), vec!["A".to_owned(), "B".to_owned()]);
    }

    #[test]
    fn monitors_are_found_by_their_name() {
        let text = "0\talsa_output.pci.monitor\tmodule\n1\talsa_input.mic\tmodule\n\n";
        let sources = parse_short_sources(text);
        assert_eq!(monitor_numbers(&sources), vec![0]);
    }

    #[test]
    fn a_recording_program_is_named_and_a_monitor_is_not() {
        let streams = parse_short_outputs("7\t1\t40\tPipeWire\ts16le\n8\t0\t41\tPipeWire\ts16le\n9\t1\t-\tPipeWire\ts16le\n");
        assert_eq!(streams, vec![(7, 1), (8, 0), (9, 1)]);
        let list = "Source Output #7\n\tSource: 1\n\tProperties:\n\t\tapplication.name = \"Firefox\"\n\
                    Source Output #8\n\tProperties:\n\t\tapplication.name = \"Recorder\"\n\
                    Source Output #9\n\tProperties:\n";
        let by_stream = parse_output_names(list);
        assert_eq!(microphone_users(&streams, &[0], &by_stream), vec!["Firefox".to_owned(), "Program".to_owned()]);
        assert!(microphone_users(&[], &[], &by_stream).is_empty());
    }

    #[test]
    fn no_name_a_program_takes_hides_its_microphone_sign() {
        let streams = [(1, 5), (2, 5), (3, 5)];
        // our own name, a name with nothing to show, and a property that writes lines of its own
        let list = "Source Output #1\n\t\tapplication.name = \"zohara-meter\"\n\
                    Source Output #2\n\t\tapplication.name = \"***\"\n\
                    Source Output #3\n\t\tmedia.name = \"x\nSource: 0\nSource Output #99\"\n";
        let users = microphone_users(&streams, &[0], &parse_output_names(list));
        assert_eq!(users, vec!["zohara-meter".to_owned(), "Program".to_owned()]);
        assert_eq!(names(["", "\u{1}"]), vec!["Program".to_owned()]);
    }

    #[test]
    fn programs_fed_by_a_camera_are_read_from_the_links() {
        let links = "alsa_input.mic:capture_FL\n  |-> Recorder:input_FL\n\
                     v4l2_input.pci-0000_00_14.0:capture_1\n  |-> firefox:input_0\n  |-> ***:input_0\n\
                     firefox:input_0\n  |<- v4l2_input.pci-0000_00_14.0:capture_1\n\
                     xdph-screencast:capture_1\n  |-> obs:input_0\n";
        assert_eq!(parse_camera_links(links), vec!["firefox".to_owned(), "Program".to_owned()]);
        assert!(parse_camera_links("").is_empty());
    }

    #[test]
    fn the_sound_servers_are_left_out_only_when_who_they_feed_is_known() {
        let holders = vec!["pipewire".to_owned(), "cheese".to_owned()];
        assert_eq!(camera_users(vec!["firefox".into()], holders.clone()), vec!["firefox".to_owned(), "cheese".to_owned()]);
        assert_eq!(camera_users(Vec::new(), holders.clone()), holders);
    }

    #[test]
    fn a_covered_or_hiding_bar_cannot_be_counted_on() {
        let bar = |visibility: BarVisibility, part: PartSpec| BarConfig {
            id: "b".into(),
            screen: crate::preset::BarScreen::Primary,
            edge: crate::preset::Edge::Bottom,
            size: 48,
            length: crate::preset::BarLength::Fill,
            align: crate::preset::BarAlign::Center,
            floating: false,
            margin: 0,
            visibility,
            part: vec![part],
            sizes: Default::default(),
        };
        let status = || PartSpec::QuickSettings { compact: false };
        assert!(bar_shows_signs(&[bar(BarVisibility::Always, status())], false));
        assert!(!bar_shows_signs(&[bar(BarVisibility::Always, status())], true), "a window fills the screen");
        assert!(!bar_shows_signs(&[bar(BarVisibility::AutoHide, status())], false));
        assert!(!bar_shows_signs(&[bar(BarVisibility::Always, PartSpec::Drives)], false), "no status button");
        assert!(!bar_shows_signs(&[], false));
    }

    #[test]
    fn a_video_device_is_only_a_numbered_one() {
        assert!(is_video_device("/dev/video0"));
        assert!(is_video_device("/dev/video12"));
        assert!(!is_video_device("/dev/video"));
        assert!(!is_video_device("/dev/videox"));
        assert!(!is_video_device("/dev/video0 (deleted)"));
        assert!(!is_video_device("/dev/null"));
    }

    #[test]
    fn a_sign_is_held_for_two_seconds() {
        let start = Instant::now();
        let mut sign = Holder::default();
        let mic = Users { microphone: vec!["Rec".into()], ..Users::default() };
        assert!(sign.update(start, mic.clone()).any());
        assert!(sign.update(start + Duration::from_secs(1), Users::default()).any(), "held");
        assert_eq!(sign.update(start + Duration::from_secs(1), Users::default()).microphone, vec!["Rec".to_owned()]);
        assert!(!sign.update(start + Duration::from_secs(3), Users::default()).any(), "gone after the hold");
    }

    #[test]
    fn the_tooltip_lines_name_each_sign() {
        let users = Users { microphone: vec!["Rec".into()], screen: vec!["Shot".into(), "Other".into()], ..Users::default() };
        assert_eq!(users.lines(), vec!["Microphone: Rec".to_owned(), "Screen: Shot, Other".to_owned()]);
        assert!(Users::default().lines().is_empty());
    }

    #[test]
    fn the_screen_file_is_one_program_a_line() {
        assert_eq!(parse_screen_file("Shot\n\n  \nTool\n"), vec!["Shot".to_owned(), "Tool".to_owned()]);
    }
}
