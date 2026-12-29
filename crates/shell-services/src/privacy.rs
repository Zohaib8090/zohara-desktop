//! Who uses the microphone, the camera or the screen now, for the privacy signs. Called about once a second, off the
//! drawing thread, with time limits on every program it asks. What it reads is hostile text: the pure part
//! (`shell_model::privacy`) cleans it before anything shows it.
//!
//! - Microphone: the recording streams of PipeWire's `pactl` (monitors of outputs left out).
//! - Camera: the programs PipeWire feeds from a camera (`pw-link`), and the processes of this person holding a
//!   `/dev/video` device open (another person's processes are not readable without root, so they are not seen).
//! - Screen: the programs holding a picture session of the compositor, from `zohara-screen-readers`, and those that
//!   receive a shared screen or window (`pw-link`, while `zohara-sharing` says something is shared).

use std::{fs, time::Duration};

use shell_model::privacy::{
    Users, camera_users, is_video_device, microphone_users, monitor_numbers, parse_camera_links, parse_output_names,
    parse_screen_file, parse_short_outputs, parse_short_sources,
};

use crate::system::output_within;

/// How long a listing may take before it is given up: the signs are asked for every second.
const LIMIT: Duration = Duration::from_secs(2);

/// The programs recording sound. With no stream at all, `pactl` is asked only once.
pub fn microphone() -> Vec<String> {
    let ask = |args: &[&str]| output_within("pactl", args, LIMIT).unwrap_or_default();
    let streams = parse_short_outputs(&ask(&["list", "short", "source-outputs"]));
    if streams.is_empty() {
        return Vec::new();
    }
    let monitors = monitor_numbers(&parse_short_sources(&ask(&["list", "short", "sources"])));
    let by_stream = parse_output_names(&ask(&["list", "source-outputs"]));
    microphone_users(&streams, &monitors, &by_stream)
}

/// The programs using a camera, through PipeWire or with the device open themselves. Every process is looked at: a
/// cut list would let a program hide behind many others.
pub fn camera() -> Vec<String> {
    let linked = output_within("pw-link", &["-l"], LIMIT).map(|text| parse_camera_links(&text)).unwrap_or_default();
    let Ok(procs) = fs::read_dir("/proc") else { return linked };
    let pids = procs.flatten().filter_map(|entry| entry.file_name().to_str()?.parse::<i32>().ok());
    let holders: Vec<String> = pids.filter(|pid| holds_video(*pid)).map(|pid| comm(pid).unwrap_or_else(|| "Program".to_owned())).collect();
    camera_users(linked, holders)
}

/// The name a process has in `/proc` (its command, as the kernel keeps it).
fn comm(pid: i32) -> Option<String> {
    fs::read_to_string(format!("/proc/{pid}/comm")).ok().map(|text| text.trim_end().to_owned())
}

/// Whether a process has a video device open. A process that cannot be read is not one.
fn holds_video(pid: i32) -> bool {
    let Ok(fds) = fs::read_dir(format!("/proc/{pid}/fd")) else { return false };
    fds.flatten().any(|fd| fs::read_link(fd.path()).is_ok_and(|link| is_video_device(&link.to_string_lossy())))
}

/// The programs that receive what is shared. Empty while nobody has taken the stream yet.
pub fn receivers() -> Vec<String> {
    output_within("pw-link", &["-l"], LIMIT).map(|text| shell_model::share::receivers(&text)).unwrap_or_default()
}

/// The programs reading the screen, as the compositor last wrote them.
fn readers() -> Vec<String> {
    crate::control::screen_readers().map(|text| parse_screen_file(&text)).unwrap_or_default()
}

/// The programs reading the screen, and those a share goes to.
pub fn screen() -> Vec<String> {
    let mut found = readers();
    if crate::control::sharing().any() {
        let shared = receivers();
        if shared.is_empty() {
            found.push("Screen sharing".to_owned());
        }
        found.extend(shared);
    }
    shell_model::privacy::names(found)
}

/// Every sign at once.
pub fn users() -> Users {
    Users { microphone: microphone(), camera: camera(), screen: screen() }
}

/// The same without screen sharing, for the small sign over everything: a share has a sign of its own there.
pub fn users_but_sharing() -> Users {
    Users { microphone: microphone(), camera: camera(), screen: readers() }
}
