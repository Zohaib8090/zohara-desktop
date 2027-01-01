//! The other way: a wallpaper chosen in Zohara's desktop is written into Plasma's settings, so that Plasma shows the same
//! one. Only the wallpaper's own keys of the first screen's desktop change, through `kwriteconfig6`, and only while
//! Plasma is not running (it writes the same file). The file as it was before the first change is kept beside it.

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const APPLETS: &str = "plasma-org.kde.plasma.desktop-appletsrc";
const LIVE: &str = "org.zohara.livewallpaper";

/// What Plasma is to show. `fit` is Zohara's word for it.
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    Picture { file: PathBuf, fit: &'static str },
    Video { file: PathBuf, fit: &'static str, speed: f64 },
    Slides { folder: PathBuf, fit: &'static str, every: u32 },
}

impl Shown {
    fn plugin(&self) -> &'static str {
        match self {
            Self::Picture { .. } => "org.kde.image",
            Self::Video { .. } => LIVE,
            Self::Slides { .. } => "org.kde.slideshow",
        }
    }

    /// The keys of the plugin's own group.
    fn keys(&self) -> Vec<(&'static str, String)> {
        // Plasma's numbers for its picture plugins, and the other ones of the live wallpaper
        let picture = |fit: &str| match fit {
            "stretch" => "0",
            "fit" => "1",
            "tile" => "3",
            "center" => "6",
            _ => "2",
        };
        match self {
            Self::Picture { file, fit } => vec![("Image", format!("file://{}", file.display())), ("FillMode", picture(fit).into())],
            Self::Video { file, fit, speed } => {
                let mode = match *fit {
                    "fit" => "1",
                    "stretch" => "2",
                    _ => "0",
                };
                vec![("VideoPath", file.display().to_string()), ("FillMode", mode.into()), ("Speed", speed.to_string())]
            }
            Self::Slides { folder, fit, every } => {
                vec![("SlidePaths", format!("{}/", folder.display().to_string().trim_end_matches('/'))), ("FillMode", picture(fit).into()), ("SlideInterval", every.to_string())]
            }
        }
    }
}

/// The numbers of the desktops of the first screen: those of the current activity, else all of them.
fn desktops(appletsrc: &str, current: &str) -> Vec<String> {
    let mut found: Vec<(String, bool, String)> = Vec::new();
    let mut at = None;
    for line in appletsrc.lines() {
        if line.starts_with('[') {
            at = line.strip_prefix("[Containments][").and_then(|l| l.strip_suffix(']')).filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()));
            if let Some(id) = at {
                found.push((id.to_owned(), false, String::new()));
            }
            continue;
        }
        let (Some(_), Some((key, value)), Some(desk)) = (at, line.split_once('='), found.last_mut()) else { continue };
        match key {
            "lastScreen" => desk.1 = value == "0",
            "activityId" => desk.2 = value.to_owned(),
            _ => {}
        }
    }
    let first: Vec<_> = found.iter().filter(|d| d.1).collect();
    let here: Vec<String> = first.iter().filter(|d| !current.is_empty() && d.2 == current).map(|d| d.0.clone()).collect();
    match here.is_empty() {
        true => first.iter().map(|d| d.0.clone()).collect(),
        false => here,
    }
}

fn plasma_runs() -> bool {
    let mine = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    let me = rustix::process::getuid().as_raw();
    use std::os::unix::fs::MetadataExt;
    mine.into_iter().any(|p| {
        p.metadata().is_ok_and(|m| m.uid() == me) && std::fs::read_to_string(p.path().join("comm")).is_ok_and(|c| c.trim() == "plasmashell")
    })
}

fn write(config: &Path, groups: &[&str], key: &str, value: &str) -> std::io::Result<()> {
    let mut command = Command::new("kwriteconfig6");
    command.arg("--file").arg(config.join(APPLETS));
    for group in groups {
        command.args(["--group", group]);
    }
    let done = command.args(["--key", key, "--", value]).stdin(Stdio::null()).status()?;
    done.success().then_some(()).ok_or_else(|| std::io::Error::other("kwriteconfig6 failed"))
}

/// Makes Plasma show `shown` too. Nothing happens where Plasma was never set up, or is running.
pub fn give_to_plasma(shown: &Shown) -> std::io::Result<()> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return Ok(()) };
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".config"));
    let Ok(appletsrc) = std::fs::read_to_string(config.join(APPLETS)) else { return Ok(()) };
    // the live wallpaper's plugin may not be installed: Plasma would show nothing
    if matches!(shown, Shown::Video { .. }) && !Path::new("/usr/share/plasma/wallpapers").join(LIVE).exists() {
        return Ok(());
    }
    if plasma_runs() {
        return Ok(());
    }
    let activities = std::fs::read_to_string(config.join("kactivitymanagerdrc")).unwrap_or_default();
    let current = activities.lines().find_map(|l| l.strip_prefix("currentActivity=")).unwrap_or_default();
    let kept = config.join(format!("{APPLETS}.before-zohara"));
    if !kept.exists() {
        std::fs::copy(config.join(APPLETS), kept)?;
    }
    for id in desktops(&appletsrc, current) {
        let desk = ["Containments", id.as_str()];
        for (key, value) in shown.keys() {
            write(&config, &[desk[0], desk[1], "Wallpaper", shown.plugin(), "General"], key, &value)?;
        }
        write(&config, &desk, "wallpaperplugin", shown.plugin())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_screens_desktops_of_the_current_activity() {
        let file = "[Containments][1]\nactivityId=old\nlastScreen=0\n[Containments][2]\nactivityId=now\nlastScreen=0\n\
            [Containments][2][Wallpaper][org.kde.image][General]\nImage=/a\n[Containments][3]\nactivityId=now\nlastScreen=1\n";
        assert_eq!(desktops(file, "now"), ["2"]);
        assert_eq!(desktops(file, ""), ["1", "2"]);
        assert_eq!(desktops("", "now"), Vec::<String>::new());
    }

    #[test]
    fn plasma_gets_its_own_numbers() {
        let video = Shown::Video { file: "/v/a.mp4".into(), fit: "stretch", speed: 1.5 };
        assert_eq!(video.plugin(), LIVE);
        assert_eq!(video.keys(), [("VideoPath", "/v/a.mp4".to_owned()), ("FillMode", "2".to_owned()), ("Speed", "1.5".to_owned())]);
        let slides = Shown::Slides { folder: "/w/".into(), fit: "fill", every: 60 };
        assert_eq!(slides.keys()[0].1, "/w/");
        assert_eq!(Shown::Picture { file: "/p.gif".into(), fit: "fill" }.keys()[1].1, "2");
    }
}
