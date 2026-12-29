//! What the compositor asks for, as arguments.

use std::{ffi::OsString, path::PathBuf};

/// The longest side of a picture that is taken, in pixels.
pub const MOST_SIDE: u32 = 8192;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    /// The pictures that come in.
    pub width: u32,
    pub height: u32,
    /// 30 or 60.
    pub fps: u32,
    /// The recording (a file the compositor has made, empty). Not used for a replay.
    pub out: Option<PathBuf>,
    /// Where the first picture of a finished file goes, as a small PNG.
    pub thumb: Option<PathBuf>,
    /// The computer's sound, and the microphone.
    pub sound: bool,
    pub mic: bool,
    /// Whether the graphics card may encode when a trial says it can.
    pub hardware: bool,
    /// Recording stops when less than this is free where the file is, in MiB.
    pub min_free: u64,
    /// Instant replay: the last so many seconds are kept in this folder (in memory), and nothing is saved until asked.
    pub replay: Option<(u32, PathBuf)>,
}

impl Args {
    pub fn parse(words: impl Iterator<Item = OsString>) -> Result<Self, String> {
        let mut args = Args {
            width: 0,
            height: 0,
            fps: 30,
            out: None,
            thumb: None,
            sound: false,
            mic: false,
            hardware: true,
            min_free: 500,
            replay: None,
        };
        let (mut replay_seconds, mut replay_dir) = (None, None);
        let mut words = words.peekable();
        while let Some(word) = words.next() {
            let name = word.to_str().ok_or("an argument that is not text")?;
            let mut value = || words.next().ok_or_else(|| format!("{name} needs a value"));
            let number = |v: OsString| v.to_str().and_then(|v| v.parse::<u64>().ok()).ok_or_else(|| format!("{name} needs a number"));
            let small = |v: OsString, least: u64, most: u64| {
                let n = number(v)?;
                (least..=most).contains(&n).then_some(n as u32).ok_or_else(|| format!("{name} is {least} to {most}"))
            };
            match name {
                "--width" => args.width = small(value()?, 2, MOST_SIDE.into())?,
                "--height" => args.height = small(value()?, 2, MOST_SIDE.into())?,
                "--fps" => args.fps = small(value()?, 1, 60)?,
                "--out" => args.out = Some(value()?.into()),
                "--thumb" => args.thumb = Some(value()?.into()),
                "--sound" => args.sound = true,
                "--mic" => args.mic = true,
                "--software" => args.hardware = false,
                "--min-free" => args.min_free = number(value()?)?,
                "--replay" => replay_seconds = Some(small(value()?, 5, 300)?),
                "--replay-dir" => replay_dir = Some(PathBuf::from(value()?)),
                _ => return Err(format!("unknown argument {name}")),
            }
        }
        args.replay = match (replay_seconds, replay_dir) {
            (None, None) => None,
            (Some(seconds), Some(dir)) if dir.is_absolute() => Some((seconds, dir)),
            _ => return Err("--replay and --replay-dir (a whole path) go together".into()),
        };
        if args.width == 0 || args.height == 0 || !args.width.is_multiple_of(2) || !args.height.is_multiple_of(2) {
            return Err("--width and --height are needed, and even".into());
        }
        match (&args.out, &args.replay) {
            (Some(out), None) if out.is_absolute() => {}
            (None, Some(_)) => {}
            _ => return Err("--out (a whole path) or --replay, one of the two".into()),
        }
        Ok(args)
    }

    /// Bytes of one picture.
    pub fn frame_bytes(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(words: &str) -> Result<Args, String> {
        Args::parse(words.split_whitespace().map(OsString::from))
    }

    #[test]
    fn a_recording_and_a_replay_are_read() {
        let a = parse("--width 1280 --height 800 --fps 60 --out /v/a.mp4 --sound --mic --thumb /r/t.png --min-free 100").unwrap();
        assert_eq!((a.width, a.height, a.fps, a.sound, a.mic, a.hardware, a.min_free), (1280, 800, 60, true, true, true, 100));
        assert_eq!(a.frame_bytes(), 1280 * 800 * 4);
        let r = parse("--width 640 --height 480 --replay 30 --replay-dir /run/x --software").unwrap();
        assert_eq!(r.replay, Some((30, PathBuf::from("/run/x"))));
        assert!(!r.hardware && r.out.is_none() && !r.sound && r.fps == 30);
    }

    #[test]
    fn what_makes_no_picture_is_refused() {
        for bad in [
            "",
            "--width 1280 --height 800",
            "--width 1281 --height 800 --out /a.mp4",
            "--width 0 --height 800 --out /a.mp4",
            "--width 90000 --height 800 --out /a.mp4",
            "--width 1280 --height 800 --out a.mp4",
            "--width 1280 --height 800 --fps 0 --out /a.mp4",
            "--width 1280 --height 800 --fps 120 --out /a.mp4",
            "--width 1280 --height 800 --replay 30",
            "--width 1280 --height 800 --replay 3000 --replay-dir /r",
            "--width 1280 --height 800 --replay 30 --replay-dir /r --out /a.mp4",
            "--width 1280 --height 800 --out /a.mp4 --what",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
