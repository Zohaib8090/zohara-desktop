//! The wallpaper of the sign-in screen: the one of the desktop used last, for each person.
//!
//! The sign-in screen runs as a user of its own and cannot read anyone's home folder, so each desktop leaves a copy of
//! its wallpaper in `/var/lib/zohara-greeter/<name>/wallpaper`: the Zohara compositor when it puts a picture up, and in
//! Plasma `zohara-greeter plasma`, which starts with the session. The folders are made at boot by
//! `zohara-greeter prepare` (as root), one for each person and writable only by them.

use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

pub const ROOT: &str = "/var/lib/zohara-greeter";
/// A bigger file is not taken: the sign-in screen has to read it.
const MOST_BYTES: u64 = 40 * 1024 * 1024;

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
    let Some(picture) = picture else {
        return match fs::remove_file(&kept) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    };
    // opened so that a pipe cannot hold it up
    let mut file = fs::OpenOptions::new().read(true).custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32).open(picture)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > MOST_BYTES {
        return Err(std::io::Error::other("not a picture file of a usable size"));
    }
    let mut bytes = Vec::new();
    Read::by_ref(&mut file).take(MOST_BYTES).read_to_end(&mut bytes)?;
    if fs::read(&kept).is_ok_and(|old| old == bytes) {
        return Ok(());
    }
    // written beside it and moved over, so the sign-in screen never reads half a picture
    let new = folder.join(format!(".wallpaper.{}", std::process::id()));
    let _ = fs::remove_file(&new);
    let mut out = fs::OpenOptions::new().write(true).create_new(true).mode(0o644).open(&new)?;
    let written = out.write_all(&bytes).and_then(|()| out.set_permissions(fs::Permissions::from_mode(0o644))).and_then(|()| fs::rename(&new, &kept));
    if written.is_err() {
        let _ = fs::remove_file(&new);
    }
    written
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
    fn only_plain_names_make_folders() {
        assert!(is_name("zohaibbaig") && is_name("a.b-c_1") && is_name("pc$"));
        assert!(!is_name("") && !is_name("..") && !is_name("a/b") && !is_name("-x") && !is_name("a b"));
    }
}
