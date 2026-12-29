//! Instant replay: ffmpeg writes pieces a second long into a folder in memory, over and over; saving joins the newest of
//! them (one stream of pieces is a stream) and makes an MP4 of it.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use crate::ffmpeg;

/// How many pieces ffmpeg keeps, for `seconds` of replay: some more, so that one being written over is never a wanted one.
pub fn kept(seconds: u32) -> u32 {
    seconds + 4
}

/// The newest `seconds` pieces and the one being written, oldest first.
pub fn newest(mut pieces: Vec<(SystemTime, PathBuf)>, seconds: u32) -> Vec<PathBuf> {
    pieces.sort();
    let many = seconds as usize + 1;
    pieces.drain(..pieces.len().saturating_sub(many));
    pieces.into_iter().map(|(_, path)| path).collect()
}

fn pieces(folder: &Path) -> Vec<(SystemTime, PathBuf)> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let e = e.ok()?;
            let path = e.path();
            let name = path.file_name()?.to_str()?;
            let piece = name.starts_with("piece") && name.ends_with(".ts");
            let written = e.metadata().ok().filter(|m| m.len() > 0)?.modified().ok()?;
            piece.then_some((written, path))
        })
        .collect()
}

/// Removes what an earlier replay left.
pub fn clear(folder: &Path) {
    let all = fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok).map(|e| e.path());
    for path in all.filter(|p| p.extension().is_some_and(|e| e == "ts")) {
        let _ = fs::remove_file(path);
    }
}

/// Writes the last `seconds` as `out`.
pub fn save(folder: &Path, seconds: u32, out: &Path) -> Result<(), String> {
    let wanted = newest(pieces(folder), seconds);
    if wanted.is_empty() {
        return Err("Nothing has been recorded yet.".into());
    }
    let joined = folder.join("joined.ts");
    let made = join(&wanted, &joined).map_err(|e| format!("The replay could not be put together: {e}"));
    let made = made.and_then(|()| {
        let ok = ffmpeg::run(&ffmpeg::remux_args(&joined, out), Duration::from_secs(60));
        ok.then_some(()).ok_or_else(|| "The replay could not be written. Is the disk full?".to_owned())
    });
    let _ = fs::remove_file(&joined);
    made
}

fn join(pieces: &[PathBuf], into: &Path) -> io::Result<()> {
    let mut out = fs::File::create(into)?;
    for piece in pieces {
        // one that went between the look and now is left out
        if let Ok(bytes) = fs::read(piece) {
            out.write_all(&bytes)?;
        }
    }
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_pieces_are_joined_in_the_order_they_were_written() {
        let at = |s: u64, name: &str| (SystemTime::UNIX_EPOCH + Duration::from_secs(s), PathBuf::from(name));
        // the names start again at 0 when they are written over
        let all = vec![at(12, "piece000.ts"), at(10, "piece002.ts"), at(11, "piece003.ts"), at(13, "piece001.ts")];
        assert_eq!(newest(all.clone(), 2), ["piece003.ts", "piece000.ts", "piece001.ts"].map(PathBuf::from));
        assert_eq!(newest(all, 30).len(), 4);
        assert!(kept(30) > 31);
    }

    #[test]
    fn only_our_pieces_are_taken_and_cleared() {
        let dir = std::env::temp_dir().join(format!("zohara-replay-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for (name, text) in [("piece000.ts", "a"), ("piece001.ts", ""), ("other.ts", "c"), ("note", "d")] {
            fs::write(dir.join(name), text).unwrap();
        }
        assert_eq!(pieces(&dir).into_iter().map(|p| p.1).collect::<Vec<_>>(), [dir.join("piece000.ts")]);
        clear(&dir);
        assert!(dir.join("note").exists() && !dir.join("piece000.ts").exists() && !dir.join("other.ts").exists());
        assert!(save(&dir, 30, &dir.join("out.mp4")).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
