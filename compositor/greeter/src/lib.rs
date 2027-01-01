//! The wallpaper of the sign-in screen: the one of the desktop used last, for each person.
//!
//! The sign-in screen runs as a user of its own and cannot read anyone's home folder, so each desktop leaves a copy of
//! its wallpaper in `/var/lib/zohara-greeter/<name>/wallpaper` (and `video` for a moving one): the Zohara compositor when it puts a picture up, and in
//! Plasma `zohara-greeter plasma`, which starts with the session. The folders are made at boot by
//! `zohara-greeter prepare` (as root), one for each person and writable only by them.

pub mod back;

use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

pub const ROOT: &str = "/var/lib/zohara-greeter";
/// A bigger file is not taken: the sign-in screen has to read it.
const MOST_BYTES: u64 = 40 * 1024 * 1024;
const MOST_VIDEO_BYTES: u64 = 1024 * 1024 * 1024;
/// A video is not copied if the disk would have less than this left.
const LEAVE_FREE: u64 = 2 * 1024 * 1024 * 1024;

/// Opens a plain file of at most `most` bytes, in a way a pipe cannot hold up.
fn open(file: &Path, most: u64) -> std::io::Result<(fs::File, fs::Metadata)> {
    let file = fs::OpenOptions::new().read(true).custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32).open(file)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > most {
        return Err(std::io::Error::other("not a file of a usable size"));
    }
    Ok((file, meta))
}

fn take_away(kept: &Path) -> std::io::Result<()> {
    match fs::remove_file(kept) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Writes `name` in `folder` from `from`: beside it first and moved over, so the sign-in screen never reads half a file.
fn keep(folder: &Path, name: &str, from: &mut impl Read, most: u64, stamp: Option<std::time::SystemTime>) -> std::io::Result<()> {
    let new = folder.join(format!(".{name}.{}", std::process::id()));
    let _ = fs::remove_file(&new);
    let mut out = fs::OpenOptions::new().write(true).create_new(true).mode(0o644).open(&new)?;
    let written = std::io::copy(&mut from.take(most), &mut out)
        .and_then(|_| out.set_permissions(fs::Permissions::from_mode(0o644)))
        .and_then(|()| stamp.map_or(Ok(()), |time| out.flush().and_then(|()| out.set_modified(time))))
        .and_then(|()| fs::rename(&new, folder.join(name)));
    if written.is_err() {
        let _ = fs::remove_file(&new);
    }
    written
}

/// Makes `video` the moving wallpaper of the sign-in screen kept in `folder`; None takes it away.
pub fn publish_video(folder: &Path, video: Option<&Path>) -> std::io::Result<()> {
    // what a copy that was cut short (signing out) left behind
    for entry in fs::read_dir(folder)?.flatten() {
        if entry.file_name().to_string_lossy().starts_with(".video.") {
            let _ = fs::remove_file(entry.path());
        }
    }
    let kept = folder.join("video");
    let Some(video) = video else { return take_away(&kept) };
    // a video that cannot be taken does not leave another one playing
    let (mut file, meta) = match open(video, MOST_VIDEO_BYTES) {
        Ok(opened) => opened,
        Err(e) => return take_away(&kept).and(Err(e)),
    };
    // the same size and time: the copy is already there (a video is too big to compare each time)
    let stamp = meta.modified()?;
    if fs::metadata(&kept).is_ok_and(|old| old.len() == meta.len() && old.modified().is_ok_and(|t| t == stamp)) {
        return Ok(());
    }
    take_away(&kept)?;
    let disk = rustix::fs::statvfs(folder)?;
    if disk.f_bavail.saturating_mul(disk.f_frsize) < meta.len().saturating_add(LEAVE_FREE) {
        return Err(std::io::Error::other("not enough room on the disk for the video"));
    }
    keep(folder, "video", &mut file, MOST_VIDEO_BYTES, Some(stamp))
}

/// A login name that is safe as the name of a folder.
pub fn is_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && !name.starts_with(['.', '-']) && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-$".contains(c))
}

/// The folder of the person this runs as, if it was made.
pub fn own_folder() -> Option<PathBuf> {
    let name = std::env::var("USER").or_else(|_| std::env::var("LOGNAME")).ok()?;
    let folder = Path::new(ROOT).join(Some(name).filter(|n| is_name(n))?);
    folder.is_dir().then_some(folder)
}

/// Makes `picture` the sign-in wallpaper kept in `folder`; None takes it away, so the usual background comes back.
pub fn publish(folder: &Path, picture: Option<&Path>) -> std::io::Result<()> {
    let kept = folder.join("wallpaper");
    let Some(picture) = picture else { return take_away(&kept) };
    let (mut file, _) = open(picture, MOST_BYTES)?;
    let mut bytes = Vec::new();
    Read::by_ref(&mut file).take(MOST_BYTES).read_to_end(&mut bytes)?;
    if fs::read(&kept).is_ok_and(|old| old == bytes) {
        return Ok(());
    }
    keep(folder, "wallpaper", &mut bytes.as_slice(), MOST_BYTES, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("zohara-greeter-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_picture_is_copied_replaced_and_taken_away() {
        let dir = folder("copy");
        let picture = dir.join("sea.jpg");
        fs::write(&picture, b"one").unwrap();
        publish(&dir, Some(&picture)).unwrap();
        assert_eq!(fs::read(dir.join("wallpaper")).unwrap(), b"one");
        assert_eq!(fs::metadata(dir.join("wallpaper")).unwrap().permissions().mode() & 0o777, 0o644);
        fs::write(&picture, b"two").unwrap();
        publish(&dir, Some(&picture)).unwrap();
        assert_eq!(fs::read(dir.join("wallpaper")).unwrap(), b"two");
        // what cannot be taken leaves the old one
        assert!(publish(&dir, Some(&dir)).is_err());
        assert!(publish(&dir, Some(Path::new("/dev/zero"))).is_err());
        assert_eq!(fs::read(dir.join("wallpaper")).unwrap(), b"two");
        publish(&dir, None).unwrap();
        publish(&dir, None).unwrap();
        assert!(!dir.join("wallpaper").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_video_is_copied_and_taken_away() {
        let dir = folder("video");
        let video = dir.join("sea.mp4");
        fs::write(&video, b"one").unwrap();
        fs::write(dir.join(".video.1"), b"half").unwrap();
        publish_video(&dir, Some(&video)).unwrap();
        assert_eq!(fs::read(dir.join("video")).unwrap(), b"one");
        assert_eq!(fs::metadata(dir.join("video")).unwrap().permissions().mode() & 0o777, 0o644);
        assert!(!dir.join(".video.1").exists());
        fs::write(&video, b"longer").unwrap();
        publish_video(&dir, Some(&video)).unwrap();
        assert_eq!(fs::read(dir.join("video")).unwrap(), b"longer");
        // what cannot be taken does not leave the old one playing
        assert!(publish_video(&dir, Some(&dir.join("gone.mp4"))).is_err());
        assert!(!dir.join("video").exists());
        publish_video(&dir, None).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_plain_names_make_folders() {
        assert!(is_name("zohaibbaig") && is_name("a.b-c_1") && is_name("pc$"));
        assert!(!is_name("") && !is_name("..") && !is_name("a/b") && !is_name("-x") && !is_name("a b"));
    }
}
