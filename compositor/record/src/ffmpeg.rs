//! The arguments ffmpeg is given, and the trials that say what this machine can do. Every name is an argument of its
//! own; nothing goes through a shell.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// The programs, by their whole paths: they are given the pictures and the sounds, and the PATH often starts with a
/// folder any program of the person can write to.
pub const FFMPEG: &str = "/usr/bin/ffmpeg";
const PACTL: &str = "/usr/bin/pactl";

/// What the sound server calls the computer's sound and the microphone in use.
pub const COMPUTER: &str = "@DEFAULT_MONITOR@";
pub const MICROPHONE: &str = "@DEFAULT_SOURCE@";
/// The name the sound server lists this program under (the privacy sign shows it for the microphone).
const CLIENT: &str = "Zohara screen recording";

/// A trial that takes longer than this is a no.
const TRIAL: Duration = Duration::from_secs(8);

/// The most pixels the processor is asked to encode: a larger picture is made smaller, so the desktop stays smooth.
pub const SOFTWARE_MOST: u64 = 1920 * 1200;
/// And at 60 pictures a second on a processor with fewer than 8 threads.
pub const SMALL: u64 = 1280 * 800;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Codec {
    Vaapi(PathBuf),
    Nvenc,
    Software,
}

impl Codec {
    pub fn name(&self) -> &'static str {
        match self {
            Codec::Vaapi(_) => "h264_vaapi",
            Codec::Nvenc => "h264_nvenc",
            Codec::Software => "libx264",
        }
    }
}

/// How the pictures are encoded: by what, how large and how often.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub codec: Codec,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

/// The size the processor encodes a picture of this size at: itself, or smaller in the same shape with even sides.
pub fn software_size(width: u32, height: u32) -> (u32, u32) {
    let pixels = u64::from(width) * u64::from(height);
    if pixels <= SOFTWARE_MOST {
        return (width, height);
    }
    let factor = (SOFTWARE_MOST as f64 / pixels as f64).sqrt();
    let even = |side: u32| ((f64::from(side) * factor) as u32 & !1).max(2);
    (even(width), even(height))
}

/// What the processor is asked for: size and rate.
pub fn software_plan(width: u32, height: u32, fps: u32, threads: usize) -> Plan {
    let (width, height) = software_size(width, height);
    let small = u64::from(width) * u64::from(height) <= SMALL;
    let fps = if fps > 30 && !small && threads < 8 { 30 } else { fps };
    Plan { codec: Codec::Software, width, height, fps }
}

/// Half the processor's threads, at least two: the rest is for the desktop and its programs.
pub fn encoder_threads(threads: usize) -> usize {
    (threads / 2).clamp(2, 8)
}

pub fn threads() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get())
}

/// What the graphics card could be asked: each render node with VA-API, then NVENC where the card is there.
pub fn candidates(dri: &Path, nvidia: bool) -> Vec<Codec> {
    let mut nodes: Vec<PathBuf> = std::fs::read_dir(dri)
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("renderD")))
        .collect();
    nodes.sort();
    let mut all: Vec<Codec> = nodes.into_iter().take(4).map(Codec::Vaapi).collect();
    if nvidia {
        all.push(Codec::Nvenc);
    }
    all
}

/// The pictures' own colours to the ones video has, and where the card wants it, up to the card.
fn video_filter(plan: &Plan, input: (u32, u32)) -> String {
    let size = if (plan.width, plan.height) == input { String::new() } else { format!("w={}:h={}:", plan.width, plan.height) };
    let pixels = if matches!(plan.codec, Codec::Vaapi(_)) { "format=nv12,hwupload" } else { "format=yuv420p" };
    format!("scale={size}out_color_matrix=bt709:out_range=tv,{pixels}")
}

/// What opens the card, before the inputs.
fn device(codec: &Codec) -> Vec<OsString> {
    let Codec::Vaapi(node) = codec else { return Vec::new() };
    let mut init = OsString::from("vaapi=va:");
    init.push(node);
    vec!["-init_hw_device".into(), init, "-filter_hw_device".into(), "va".into()]
}

fn codec_args(codec: &Codec, threads: usize) -> Vec<OsString> {
    let words: &[&str] = match codec {
        Codec::Vaapi(_) => &["-c:v", "h264_vaapi", "-qp", "23"],
        Codec::Nvenc => &["-c:v", "h264_nvenc", "-preset", "p4", "-rc", "vbr", "-cq", "23", "-b:v", "0"],
        Codec::Software => &["-c:v", "libx264", "-preset", "veryfast", "-crf", "23"],
    };
    let mut args: Vec<OsString> = words.iter().map(Into::into).collect();
    args.extend(["-maxrate", "20M", "-bufsize", "40M"].map(Into::into));
    if *codec == Codec::Software {
        args.extend(["-threads".into(), threads.to_string().into()]);
    }
    args
}

/// A few pictures of nothing through the whole way, thrown away. Whether the card can do it shows only so.
pub fn trial_args(plan: &Plan) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["-nostdin", "-hide_banner", "-loglevel", "error"].map(Into::into).to_vec();
    args.extend(device(&plan.codec));
    let source = format!("color=c=black:s={}x{}:r={}", plan.width, plan.height, plan.fps);
    args.extend(["-f", "lavfi", "-i"].map(Into::into));
    args.push(source.into());
    args.extend(["-frames:v".into(), "5".into(), "-vf".into(), video_filter(plan, (plan.width, plan.height)).into()]);
    args.extend(codec_args(&plan.codec, 2));
    args.extend(["-f", "null", "-"].map(Into::into));
    args
}

/// One sound input.
fn sound_input(args: &mut Vec<OsString>, source: &str, what: &str) {
    args.extend(["-f", "pulse", "-name", CLIENT, "-stream_name", what, "-i", source].map(Into::into));
}

/// Where the encoded pictures and sound go.
pub enum Output<'a> {
    /// A recording: one file that can be read while it grows.
    File(&'a Path),
    /// A replay: second long pieces in a folder, the oldest written over.
    Pieces { folder: &'a Path, keep: u32 },
}

/// The whole command: pictures on standard input, the sound from the sound server.
pub fn record_args(plan: &Plan, input: (u32, u32), input_fps: u32, sound: &[(&str, &str)], output: Output, threads: usize) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["-nostdin", "-hide_banner", "-loglevel", "error", "-nostats", "-y"].map(Into::into).to_vec();
    args.extend(device(&plan.codec));
    // a picture is stamped with the time it arrives: one that is late leaves a gap, which the one before fills
    args.extend(["-use_wallclock_as_timestamps", "1", "-f", "rawvideo", "-pixel_format", "bgra", "-video_size"].map(Into::into));
    args.push(format!("{}x{}", input.0, input.1).into());
    args.extend(["-framerate".into(), input_fps.to_string().into(), "-i".into(), "pipe:0".into()]);
    for (source, what) in sound {
        sound_input(&mut args, source, what);
    }
    match sound.len() {
        0 => args.extend(["-map", "0:v", "-an"].map(Into::into)),
        1 => args.extend(["-map", "0:v", "-map", "1:a", "-af", "aresample=async=1"].map(Into::into)),
        _ => args.extend(["-filter_complex", "[1:a][2:a]amix=inputs=2:normalize=0,alimiter=limit=0.95,aresample=async=1[a]", "-map", "0:v", "-map", "[a]"].map(Into::into)),
    }
    args.extend(["-vf".into(), video_filter(plan, input).into()]);
    args.extend(codec_args(&plan.codec, threads));
    // the replay is saved from what has been written: the processor's encoder keeps no pictures back to look ahead
    if plan.codec == Codec::Software && matches!(output, Output::Pieces { .. }) {
        args.extend(["-tune", "zerolatency"].map(Into::into));
    }
    let rate = plan.fps.to_string();
    args.extend(["-fps_mode".into(), "cfr".into(), "-r".into(), rate.clone().into()]);
    // a whole picture every second: that is where the file can be cut
    args.extend(["-g".into(), rate.into()]);
    args.extend(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709"].map(Into::into));
    if !sound.is_empty() {
        // `-shortest` ends the file when the pictures end (the sounds never do). By itself it holds up to ten seconds
        // of everything back, which a crash would lose and a replay would miss
        args.extend(["-c:a", "aac", "-b:a", "160k", "-ar", "48000", "-ac", "2", "-shortest", "-shortest_buf_duration", "0.5"].map(Into::into));
    }
    match output {
        Output::File(path) => {
            args.extend(["-movflags", "+frag_keyframe+empty_moov+default_base_moof", "-flush_packets", "1", "-f", "mp4"].map(Into::into));
            args.push(path.into());
        }
        Output::Pieces { folder, keep } => {
            args.extend(["-f", "segment", "-segment_time", "1", "-segment_format", "mpegts", "-segment_wrap"].map(Into::into));
            args.push(keep.to_string().into());
            args.push(folder.join("piece%03d.ts").into());
        }
    }
    args
}

/// The same streams again as an ordinary MP4 with its index at the front.
pub fn remux_args(from: &Path, to: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"].map(Into::into).to_vec();
    args.push(from.into());
    args.extend(["-map", "0", "-c", "copy", "-movflags", "+faststart", "-f", "mp4"].map(Into::into));
    args.push(to.into());
    args
}

/// The first picture of a file, small.
pub fn thumb_args(from: &Path, to: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"].map(Into::into).to_vec();
    args.push(from.into());
    args.extend(["-frames:v", "1", "-vf", "scale=576:360:force_original_aspect_ratio=decrease", "-f", "image2", "-c:v", "png", "-update", "1"].map(Into::into));
    args.push(to.into());
    args
}

/// Runs ffmpeg to its end, at most `limit`. True when it did what was asked.
pub fn run(args: &[OsString], limit: Duration) -> bool {
    let child = Command::new(FFMPEG).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = child else { return false };
    let until = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill().and_then(|()| child.wait().map(drop));
                return false;
            }
        }
    }
}

/// Whether the sound server has a microphone: with none, its default source is what a speaker plays (a monitor), and
/// recording that as "the microphone" would be the computer's sound twice. When it cannot be asked, the trial decides.
pub fn has_microphone() -> bool {
    let asked = Command::new(PACTL).arg("get-default-source").stdin(Stdio::null()).stderr(Stdio::null()).output();
    match asked {
        Ok(out) if out.status.success() => is_microphone(&String::from_utf8_lossy(&out.stdout)),
        _ => true,
    }
}

fn is_microphone(source: &str) -> bool {
    let source = source.trim();
    !source.is_empty() && source != "@DEFAULT_SOURCE@" && !source.ends_with(".monitor")
}

/// Whether this can be opened as sound.
pub fn sound_there(source: &str) -> bool {
    let mut args: Vec<OsString> = ["-nostdin", "-hide_banner", "-loglevel", "error"].map(Into::into).to_vec();
    sound_input(&mut args, source, "Trial");
    args.extend(["-t", "0.1", "-f", "null", "-"].map(Into::into));
    run(&args, TRIAL)
}

/// The graphics card when a trial shows it can encode this, else the processor, with its limits.
pub fn choose(width: u32, height: u32, fps: u32, hardware: bool) -> Plan {
    if hardware {
        let nvidia = Path::new("/dev/nvidiactl").exists();
        for codec in candidates(Path::new("/dev/dri"), nvidia) {
            let plan = Plan { codec, width, height, fps };
            if run(&trial_args(&plan), TRIAL) {
                return plan;
            }
        }
    }
    software_plan(width, height, fps, threads())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(args: &[OsString]) -> String {
        args.iter().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_large_picture_is_made_smaller_for_the_processor_and_keeps_even_sides() {
        assert_eq!(software_size(1920, 1080), (1920, 1080));
        assert_eq!(software_size(1280, 800), (1280, 800));
        let (w, h) = software_size(3840, 2160);
        assert!(w % 2 == 0 && h % 2 == 0 && u64::from(w) * u64::from(h) <= SOFTWARE_MOST, "{w}x{h}");
        assert!((f64::from(w) / f64::from(h) - 16.0 / 9.0).abs() < 0.01);
    }

    #[test]
    fn sixty_a_second_is_for_a_small_picture_or_a_strong_processor() {
        assert_eq!(software_plan(1280, 800, 60, 4).fps, 60);
        assert_eq!(software_plan(1920, 1080, 60, 4).fps, 30);
        assert_eq!(software_plan(1920, 1080, 60, 16).fps, 60);
        assert_eq!(software_plan(1920, 1080, 30, 2).fps, 30);
        assert_eq!((encoder_threads(2), encoder_threads(12), encoder_threads(64)), (2, 6, 8));
    }

    #[test]
    fn every_name_is_an_argument_of_its_own() {
        let plan = Plan { codec: Codec::Software, width: 1280, height: 800, fps: 30 };
        let out = Path::new("/v/a 'b\" $(x); -y.mp4");
        let args = record_args(&plan, (1280, 800), 30, &[(COMPUTER, "Computer sound")], Output::File(out), 4);
        assert_eq!(args.last().map(OsString::as_os_str), Some(out.as_os_str()));
        let text = words(&args);
        for part in ["-video_size 1280x800", "-i pipe:0", "-f pulse", "-i @DEFAULT_MONITOR@", "-map 1:a", "-c:v libx264", "-shortest -shortest_buf_duration 0.5", "+frag_keyframe+empty_moov", "-threads 4", "-g 30"] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert!(!text.contains("zerolatency"), "a recording is encoded at its best: {text}");
        assert!(text.contains("scale=out_color_matrix=bt709:out_range=tv,format=yuv420p"), "no new size: {text}");
    }

    #[test]
    fn no_sound_both_sounds_and_the_card() {
        let plan = Plan { codec: Codec::Vaapi("/dev/dri/renderD128".into()), width: 1920, height: 1080, fps: 60 };
        let none = words(&record_args(&plan, (1920, 1080), 60, &[], Output::File(Path::new("/a.mp4")), 4));
        assert!(none.contains("-an") && !none.contains("pulse") && !none.contains("-shortest"), "{none}");
        assert!(none.contains("-init_hw_device vaapi=va:/dev/dri/renderD128") && none.contains("format=nv12,hwupload"), "{none}");
        assert!(!none.contains("-threads"), "{none}");
        let both = [(COMPUTER, "Computer sound"), (MICROPHONE, "Microphone")];
        let two = words(&record_args(&plan, (1920, 1080), 60, &both, Output::File(Path::new("/a.mp4")), 4));
        assert!(two.contains("amix=inputs=2") && two.contains("-i @DEFAULT_SOURCE@"), "{two}");
    }

    #[test]
    fn a_replay_is_written_in_pieces_and_a_smaller_size_is_said_in_the_filter() {
        let plan = Plan { codec: Codec::Software, width: 1456, height: 910, fps: 30 };
        let text = words(&record_args(&plan, (2880, 1800), 60, &[], Output::Pieces { folder: Path::new("/run/r"), keep: 34 }, 4));
        assert!(text.contains("-segment_wrap 34 /run/r/piece%03d.ts") && text.contains("-tune zerolatency"), "{text}");
        assert!(text.contains("-framerate 60") && text.contains("-r 30") && text.contains("scale=w=1456:h=910:"), "{text}");
    }

    #[test]
    fn a_monitor_is_no_microphone() {
        assert!(is_microphone("alsa_input.pci-0000_00_1f.3.analog-stereo\n"));
        assert!(!is_microphone("alsa_output.pci-0000_00_1f.3.analog-stereo.monitor\n"));
        assert!(!is_microphone("\n") && !is_microphone("@DEFAULT_SOURCE@"));
    }

    #[test]
    fn the_cards_that_can_be_asked_are_the_render_nodes() {
        let dir = std::env::temp_dir().join(format!("zohara-dri-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["card0", "renderD129", "renderD128"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        assert_eq!(candidates(&dir, true), [Codec::Vaapi(dir.join("renderD128")), Codec::Vaapi(dir.join("renderD129")), Codec::Nvenc]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(candidates(&dir, false).is_empty());
    }
}
