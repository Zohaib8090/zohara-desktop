//! What Plasma shows on its first screen, read from its own settings (as zohara-session-start does): a picture, or the
//! video of Zohara's live wallpaper. A desktop that shows something else (a slideshow) counts as Plasma's usual picture.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

const USUAL: &str = "/usr/share/wallpapers/Next";
const LIVE: &str = "org.zohara.livewallpaper";

#[derive(Debug, PartialEq)]
enum Chosen {
    Picture(String),
    Video(String),
}

#[derive(Default)]
struct Desk<'a> {
    screen: &'a str,
    plugin: &'a str,
    activity: &'a str,
    image: &'a str,
    video: &'a str,
}

/// The `Image=` or `VideoPath=` of the first screen's desktop in the current activity.
fn chosen(appletsrc: &str, current: &str) -> Option<Chosen> {
    let mut desks: BTreeMap<&str, Desk> = BTreeMap::new();
    let mut at: Option<(&str, bool)> = None;
    for line in appletsrc.lines() {
        if line.starts_with('[') {
            at = line.strip_prefix("[Containments][").and_then(|rest| {
                let (id, rest) = rest.split_once(']')?;
                match rest {
                    "" => Some((id, false)),
                    "[Wallpaper][org.kde.image][General]" | "[Wallpaper][org.zohara.livewallpaper][General]" => Some((id, true)),
                    _ => None,
                }
            });
            continue;
        }
        let (Some((id, image)), Some((key, value))) = (at, line.split_once('=')) else { continue };
        let desk = desks.entry(id).or_default();
        match (image, key) {
            (false, "lastScreen") => desk.screen = value,
            (false, "wallpaperplugin") => desk.plugin = value,
            (false, "activityId") => desk.activity = value,
            (true, "Image") => desk.image = value,
            (true, "VideoPath") => desk.video = value,
            _ => {}
        }
    }
    // the current activity's desktop if there is one, else any of the first screen
    let first: Vec<&Desk> = desks.values().filter(|d| d.screen == "0").collect();
    let desk = first.iter().find(|d| current.is_empty() || d.activity == current).or_else(|| first.first())?;
    match desk.plugin {
        "org.kde.image" if !desk.image.is_empty() => Some(Chosen::Picture(desk.image.to_owned())),
        LIVE if !desk.video.is_empty() => Some(Chosen::Video(desk.video.to_owned())),
        _ => None,
    }
}

/// `file:` addresses as paths, with `%20` and the like taken back.
fn path_of(value: &str) -> PathBuf {
    let Some(rest) = value.strip_prefix("file://") else { return PathBuf::from(value) };
    let mut out = Vec::new();
    let mut bytes = rest.bytes();
    while let Some(b) = bytes.next() {
        if b != b'%' {
            out.push(b);
            continue;
        }
        let digits: Vec<u8> = bytes.by_ref().take(2).collect();
        match std::str::from_utf8(&digits).ok().and_then(|d| u8::from_str_radix(d, 16).ok()) {
            Some(decoded) => out.push(decoded),
            None => {
                out.push(b'%');
                out.extend(digits);
            }
        }
    }
    use std::os::unix::ffi::OsStringExt;
    PathBuf::from(std::ffi::OsString::from_vec(out))
}

/// The file of a wallpaper folder: its largest picture by the size in the name.
fn file_of(path: PathBuf) -> Option<PathBuf> {
    if !path.is_dir() {
        return path.is_file().then_some(path);
    }
    let area = |p: &Path| -> u64 {
        let size = p.file_stem().and_then(|s| s.to_str()).and_then(|s| s.split_once('x'));
        size.and_then(|(w, h)| Some(w.parse::<u64>().ok()?.saturating_mul(h.parse().ok()?))).unwrap_or(0)
    };
    // a tall one is for phones
    let wide = |p: &Path| p.file_stem().and_then(|s| s.to_str()).and_then(|s| s.split_once('x')).is_none_or(|(w, h)| w.parse::<u32>().ok() >= h.parse::<u32>().ok());
    std::fs::read_dir(path.join("contents/images")).ok()?.flatten().map(|e| e.path()).max_by_key(|p| (wide(p), area(p)))
}

/// The picture and the video to keep for the sign-in screen. With a video, the picture is the usual one, which shows
/// until the video plays (and if it cannot).
pub fn wallpaper() -> (Option<PathBuf>, Option<PathBuf>) {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return (None, None) };
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".config"));
    let read = |name: &str| std::fs::read_to_string(config.join(name)).unwrap_or_default();
    let activities = read("kactivitymanagerdrc");
    let current = activities.lines().find_map(|l| l.strip_prefix("currentActivity=")).unwrap_or_default();
    let usual = || file_of(PathBuf::from(USUAL));
    match chosen(&read("plasma-org.kde.plasma.desktop-appletsrc"), current) {
        Some(Chosen::Picture(value)) => (file_of(path_of(&value)).or_else(usual), None),
        Some(Chosen::Video(value)) => (usual(), Some(path_of(&value))),
        None => (usual(), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "[Containments][1]\nlastScreen=1\nwallpaperplugin=org.kde.image\n[Containments][1][Wallpaper][org.kde.image][General]\nImage=/other.jpg\n\
        [Containments][2]\nactivityId=old\nlastScreen=0\nwallpaperplugin=org.kde.image\n[Containments][2][Wallpaper][org.kde.image][General]\nImage=file:///old.jpg\n\
        [Containments][3]\nactivityId=now\nlastScreen=0\nwallpaperplugin=org.kde.image\n[Containments][3][Wallpaper][org.kde.image][General]\nImage=file:///a%20b.jpg\n";

    #[test]
    fn the_first_screen_of_the_current_activity() {
        assert_eq!(chosen(FILE, "now"), Some(Chosen::Picture("file:///a%20b.jpg".into())));
        assert_eq!(chosen(FILE, "old"), Some(Chosen::Picture("file:///old.jpg".into())));
        assert_eq!(chosen(&FILE.replace("lastScreen=0\nwallpaperplugin=org.kde.image", "lastScreen=0\nwallpaperplugin=org.kde.slideshow"), "now"), None);
        assert_eq!(chosen("", ""), None);
        let live = "[Containments][1]\nlastScreen=0\nwallpaperplugin=org.zohara.livewallpaper\n[Containments][1][Wallpaper][org.zohara.livewallpaper][General]\nVideoPath=/v/a b.mp4\n";
        assert_eq!(chosen(live, ""), Some(Chosen::Video("/v/a b.mp4".into())));
        // a video chosen before, with a picture shown now, is not played
        assert_eq!(chosen(&live.replace("wallpaperplugin=org.zohara.livewallpaper", "wallpaperplugin=org.kde.image"), ""), None);
        assert_eq!(path_of("file:///a%20b.jpg"), Path::new("/a b.jpg"));
        assert_eq!(path_of("file:///100%.jpg"), Path::new("/100%.jpg"));
    }
}
