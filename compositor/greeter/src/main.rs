//! `zohara-greeter prepare` makes the folders (as root, at boot); `zohara-greeter plasma` keeps the sign-in wallpaper
//! the same as Plasma's while Plasma runs. What the folders are for: lib.rs.

mod plasma;

use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt, chown},
    path::Path,
    time::Duration,
};

/// The people of `/etc/passwd`: name, user and group number.
fn people(passwd: &str) -> impl Iterator<Item = (&str, u32, u32)> {
    passwd.lines().filter_map(|line| {
        let mut parts = line.split(':');
        let name = parts.next()?;
        let uid: u32 = parts.nth(1)?.parse().ok()?;
        let gid: u32 = parts.next()?.parse().ok()?;
        ((1000..60000).contains(&uid) && zohara_greeter::is_name(name)).then_some((name, uid, gid))
    })
}

/// A folder for each person, theirs alone to write. Only root can write where they are made, so none can be a link.
fn prepare(root: &Path, passwd: &str) -> std::io::Result<()> {
    fs::create_dir_all(root)?;
    fs::set_permissions(root, fs::Permissions::from_mode(0o755))?;
    for (name, uid, gid) in people(passwd) {
        let folder = root.join(name);
        match fs::create_dir(&folder) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
        if fs::symlink_metadata(&folder)?.uid() != uid {
            // a name used again by someone new does not keep the old picture
            let _ = fs::remove_file(folder.join("wallpaper"));
            let _ = fs::remove_file(folder.join("video"));
            chown(&folder, Some(uid), Some(gid))?;
        }
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("prepare") => {
            let done = fs::read_to_string("/etc/passwd").and_then(|passwd| prepare(Path::new(zohara_greeter::ROOT), &passwd));
            if let Err(e) = done {
                eprintln!("zohara-greeter: the folders of the sign-in wallpaper were not made: {e}");
                std::process::exit(1);
            }
        }
        Some("plasma") => {
            let Some(folder) = zohara_greeter::own_folder() else { return };
            let mut said = String::new();
            let mut last = None;
            loop {
                let (picture, video) = plasma::wallpaper();
                // also when the file behind the same name changed
                let stamped = |p: &Option<std::path::PathBuf>| p.as_ref().map(|p| (p.clone(), fs::metadata(p).and_then(|m| m.modified()).ok()));
                let now = (stamped(&picture), stamped(&video));
                if last.as_ref() != Some(&now) {
                    let done = zohara_greeter::publish(&folder, picture.as_deref()).and(zohara_greeter::publish_video(&folder, video.as_deref()));
                    if let Err(e) = done {
                        let e = format!("zohara-greeter: the wallpaper is not kept for the sign-in screen: {e}");
                        if e != said {
                            eprintln!("{e}");
                            said = e;
                        }
                    }
                    last = Some(now);
                }
                std::thread::sleep(Duration::from_secs(5));
            }
        }
        _ => {
            eprintln!("zohara-greeter prepare | plasma");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_people_get_folders() {
        let list = "root:x:0:0::/root:/bin/bash\nsddm:x:970:970::/:/bin/false\nali:x:1000:1000:Ali:/home/ali:/bin/bash\nnobody:x:65534:65534::/:/bin/false\nbad/name:x:1001:1001::/:/bin/sh\n";
        assert_eq!(people(list).collect::<Vec<_>>(), [("ali", 1000, 1000)]);
    }
}
