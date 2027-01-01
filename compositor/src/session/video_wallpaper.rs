//! A video as the wallpaper. `ffmpeg` decodes it in a process of its own (on the graphics card where it can), already cut
//! to the screen's pixels; a thread takes a frame at a time at the video's own pace and hands it to the compositor, which
//! copies it into the wallpaper's buffer. A paused player takes no frames, so ffmpeg waits in its full pipe and uses no
//! processor. Sound is never played.

use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use smithay::reexports::calloop::channel::SyncSender;

use crate::wallpaper_fit::Fit;

/// The frames a second when the settings say nothing.
pub const USUAL_FPS: u32 = 60;

/// What the battery lets a video wallpaper do.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Power {
    /// On the charger, without a battery, or with enough in it.
    #[default]
    Full,
    /// Low: half the frames.
    Half,
    /// Very low: no video, a still picture in its place.
    Rest,
}

/// The step for a battery at `percent` (None: on the charger, or no battery). A threshold of 0 is never reached.
pub fn power_step(percent: Option<u8>, half: u8, rest: u8) -> Power {
    match percent {
        Some(p) if rest > 0 && p <= rest => Power::Rest,
        Some(p) if half > 0 && p <= half => Power::Half,
        _ => Power::Full,
    }
}

/// The frames a second of a low battery.
pub const LOW_FPS: u32 = 30;

/// One frame for the picture of this number: blue, green, red, opaque.
pub struct Frame {
    pub player: u64,
    pub pixels: Vec<u8>,
}

/// What ffmpeg does to each frame so that it lies on a screen of `w` by `h` pixels as a picture would.
fn filter((fps, speed): (f64, f64), fit: Fit, [r, g, b]: [u8; 3], (w, h): (usize, usize)) -> String {
    let ground = format!("0x{r:02x}{g:02x}{b:02x}");
    let lie = match fit {
        Fit::Fill => format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}"),
        Fit::Fit => format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color={ground}"),
        Fit::Stretch => format!("scale={w}:{h}"),
        // a video is not tiled: as in the middle
        Fit::Center | Fit::Tile => format!("crop='min(iw,{w})':'min(ih,{h})',pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color={ground}"),
    };
    // frames are dropped first, so that no work is done on one that is not shown
    let faster = if (speed - 1.0).abs() > 0.001 { format!("setpts=PTS/{speed:.3},") } else { String::new() };
    format!("{faster}fps={fps:.3},{lie},setsar=1")
}

/// `30000/1001` as ffprobe writes a rate.
fn rate(text: &str) -> Option<f64> {
    let (a, b) = text.trim().split_once('/')?;
    let rate = a.parse::<f64>().ok()? / b.parse::<f64>().ok()?;
    (rate.is_finite() && rate > 0.0).then_some(rate)
}

/// The video's own frames a second at the speed it is played, never more than `most`.
fn pace(file: &Path, speed: f64, most: u32) -> f64 {
    let asked = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=avg_frame_rate", "-of", "csv=p=0", "--"])
        .arg(file)
        .stdin(Stdio::null())
        .output();
    let own = asked.ok().and_then(|out| rate(String::from_utf8_lossy(&out.stdout).lines().next()?));
    own.map_or(f64::from(most), |own| (own * speed).min(f64::from(most)))
}

fn start(file: &Path, filter: &str) -> std::io::Result<(Child, ChildStdout)> {
    let mut child = Command::new("ffmpeg")
        .args(["-nostdin", "-loglevel", "error", "-hwaccel", "auto", "-stream_loop", "-1", "-i"])
        .arg(file)
        .args(["-map", "0:v:0", "-an", "-sn", "-vf", filter, "-pix_fmt", "bgra", "-f", "rawvideo", "pipe:1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let out = child.stdout.take().ok_or_else(|| std::io::Error::other("no pipe"))?;
    Ok((child, out))
}

/// A video that is playing for one wallpaper. Dropping it ends it.
pub struct Player {
    pub id: u64,
    /// The most frames a second it was started with.
    pub most_fps: u32,
    paused: Arc<AtomicBool>,
    gone: Arc<AtomicBool>,
}

impl Player {
    pub fn new(id: u64, file: PathBuf, fit: Fit, ground: [u8; 3], size: (usize, usize), (most_fps, speed): (u32, f64), frames: SyncSender<Frame>) -> std::io::Result<Self> {
        let (paused, gone) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (its_paused, its_gone) = (Arc::clone(&paused), Arc::clone(&gone));
        std::thread::Builder::new().name("video-wallpaper".into()).spawn(move || {
            let fps = pace(&file, speed, most_fps);
            let (mut child, mut out) = match start(&file, &filter((fps, speed), fit, ground, size)) {
                Ok(started) => started,
                Err(e) => return eprintln!("zohara-session: the video wallpaper does not play. ffmpeg: {e}"),
            };
            let step = Duration::from_secs_f64(1.0 / fps);
            let mut due = Instant::now();
            while !its_gone.load(Ordering::Relaxed) {
                if its_paused.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(100));
                    due = Instant::now();
                    continue;
                }
                let mut pixels = vec![0; size.0 * size.1 * 4];
                if out.read_exact(&mut pixels).is_err() {
                    break;
                }
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
                // after a stall the lost frames are not rushed through
                due = (due + step).max(Instant::now().checked_sub(step).unwrap_or(due));
                if frames.send(Frame { player: id, pixels }).is_err() {
                    break;
                }
            }
            let _ = child.kill();
            let _ = child.wait();
        })?;
        Ok(Self { id, most_fps, paused, gone })
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.gone.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frames_are_cut_to_the_screen() {
        let f = |fit| filter((30.0, 1.0), fit, [16, 32, 48], (1920, 1080));
        assert_eq!(f(Fit::Fill), "fps=30.000,scale=1920:1080:force_original_aspect_ratio=increase,crop=1920:1080,setsar=1");
        assert!(f(Fit::Fit).contains("pad=1920:1080:(ow-iw)/2:(oh-ih)/2:color=0x102030"));
        assert_eq!(f(Fit::Tile), f(Fit::Center));
        assert!(filter((60.0, 2.0), Fit::Fill, [0; 3], (640, 480)).starts_with("setpts=PTS/2.000,fps=60.000,"));
    }

    #[test]
    fn a_low_battery_halves_and_then_rests() {
        assert_eq!(power_step(None, 30, 20), Power::Full);
        assert_eq!(power_step(Some(31), 30, 20), Power::Full);
        assert_eq!(power_step(Some(30), 30, 20), Power::Half);
        assert_eq!(power_step(Some(20), 30, 20), Power::Rest);
        assert_eq!(power_step(Some(5), 0, 0), Power::Full);
    }

    #[test]
    fn a_rate_is_read_as_ffprobe_writes_it() {
        assert_eq!(rate("30/1\n"), Some(30.0));
        assert!((rate("30000/1001").unwrap() - 29.97).abs() < 0.01);
        assert_eq!(rate("0/0"), None);
        assert_eq!(rate(""), None);
    }
}
