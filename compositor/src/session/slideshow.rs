//! A wallpaper that changes by itself: the PNG and JPEG pictures of one folder, one after another or in no order, every
//! `[appearance] slideshow_every` seconds. The picture of the moment takes the place of `wallpaper` for every screen; a
//! screen with a picture of its own in `[wallpapers]`, and a picture chosen by hand, stay as they are.

use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use smithay::reexports::calloop::{
    RegistrationToken,
    timer::{TimeoutAction, Timer},
};

use crate::state::State;

/// Seconds between two pictures when the settings say none, and the least and most they may say.
pub const USUAL_EVERY: u32 = 1800;
pub const EVERY: std::ops::RangeInclusive<u32> = 5..=86_400;
/// Pictures of one folder that take turns; a folder with more is cut off here.
const MOST_PICTURES: usize = 2000;
/// Files of a folder that are looked at, pictures or not.
const MOST_LOOKED_AT: usize = 20_000;

/// What the settings ask for. No folder: no slideshow.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wish {
    pub folder: Option<PathBuf>,
    pub every: u32,
    pub shuffle: bool,
}

#[derive(Default)]
pub struct Slideshow {
    wish: Wish,
    /// The picture of the moment.
    current: Option<PathBuf>,
    timer: Option<RegistrationToken>,
}

impl Slideshow {
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref().and_then(Path::to_str)
    }
}

/// The pictures of a folder, in the order of their names. Only the names are looked at here: a file that is no picture
/// after all is refused when it is read, and the one before stays.
pub fn pictures(folder: &Path) -> Vec<PathBuf> {
    let Ok(dir) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut found: Vec<PathBuf> = dir
        .take(MOST_LOOKED_AT)
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let kind = p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
            matches!(kind.as_deref(), Some("png" | "jpg" | "jpeg")) && p.to_str().is_some_and(|t| !t.chars().any(char::is_control)) && p.is_file()
        })
        .collect();
    found.sort();
    found.truncate(MOST_PICTURES);
    found
}

/// The picture after `current`. `any` picks one when the order is shuffled, never the one shown when there is another.
pub fn next(files: &[PathBuf], current: Option<&Path>, shuffle: bool, any: u64) -> Option<PathBuf> {
    let at = current.and_then(|c| files.iter().position(|f| f == c));
    let count = files.len();
    if count == 0 {
        return None;
    }
    let pick = if shuffle {
        match at {
            Some(at) if count > 1 => (at + 1 + (any % (count as u64 - 1)) as usize) % count,
            Some(at) => at,
            None => (any % count as u64) as usize,
        }
    } else {
        match (at, current) {
            (Some(at), _) => (at + 1) % count,
            // the one shown is gone: the next by name
            (None, Some(gone)) => files.iter().position(|f| f.as_path() > gone).unwrap_or(0),
            (None, None) => 0,
        }
    };
    files.get(pick).cloned()
}

/// Not for secrets: only so that two starts do not give the same order.
fn any_number() -> u64 {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    nanos.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 24
}

impl State {
    /// Called every round: starts, changes or stops the slideshow when the settings do. True: what was chosen by hand
    /// is to be dropped, as the settings say something new about the wallpaper.
    pub fn sync_slideshow(&mut self) -> bool {
        let mut wish = self.config.slideshow.clone();
        // Plasma's slideshow goes on here until the settings say something about the wallpaper
        if wish.folder.is_none()
            && self.config.wallpapers.every.picture.is_none()
            && let Some(folder) = std::env::var_os("ZOHARA_WALLPAPER_SLIDES")
        {
            let every = std::env::var("ZOHARA_WALLPAPER_EVERY").ok().and_then(|e| e.parse().ok()).unwrap_or(USUAL_EVERY);
            wish.folder = Some(crate::picture::path_of(&folder.to_string_lossy()));
            wish.every = every.clamp(*EVERY.start(), *EVERY.end());
        }
        if self.wallpaper.slides.wish == wish {
            return false;
        }
        if let Some(token) = self.wallpaper.slides.timer.take() {
            self.handle.remove(token);
        }
        // a new folder starts at its beginning; another pace keeps the picture
        let folder_changed = self.wallpaper.slides.wish.folder != wish.folder;
        self.wallpaper.slides.wish = wish.clone();
        if folder_changed {
            self.wallpaper.slides.current = None;
        }
        if wish.folder.is_none() {
            return false;
        }
        if folder_changed {
            self.turn_slide();
        }
        let every = Duration::from_secs(u64::from(wish.every));
        let added = self.handle.insert_source(Timer::from_duration(every), move |_, _, state| {
            state.turn_slide();
            TimeoutAction::ToDuration(every)
        });
        match added {
            Ok(token) => self.wallpaper.slides.timer = Some(token),
            Err(e) => eprintln!("zohara-session: the wallpaper does not change by itself: {e}"),
        }
        folder_changed
    }

    /// Goes to the next picture of the folder, which is read afresh: pictures may have come or gone.
    fn turn_slide(&mut self) {
        let slides = &mut self.wallpaper.slides;
        let Some(folder) = slides.wish.folder.as_deref() else { return };
        let files = pictures(folder);
        slides.current = next(&files, slides.current.as_deref(), slides.wish.shuffle, any_number());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(|n| PathBuf::from(format!("/p/{n}"))).collect()
    }

    #[test]
    fn in_order_it_goes_round_and_over_a_picture_that_went_away() {
        let all = files(&["a.png", "b.png", "c.png"]);
        let after = |c: Option<&str>| next(&all, c.map(Path::new), false, 0).unwrap().display().to_string();
        assert_eq!(after(None), "/p/a.png");
        assert_eq!(after(Some("/p/a.png")), "/p/b.png");
        assert_eq!(after(Some("/p/c.png")), "/p/a.png");
        assert_eq!(after(Some("/p/bb.png")), "/p/c.png");
        assert_eq!(after(Some("/p/z.png")), "/p/a.png");
        assert_eq!(next(&[], None, false, 0), None);
    }

    #[test]
    fn shuffled_it_never_shows_the_same_twice_running() {
        let all = files(&["a.png", "b.png", "c.png"]);
        for any in 0..50 {
            let got = next(&all, Some(Path::new("/p/b.png")), true, any).unwrap();
            assert_ne!(got, PathBuf::from("/p/b.png"));
        }
        let one = files(&["only.png"]);
        assert_eq!(next(&one, Some(Path::new("/p/only.png")), true, 7), Some(one[0].clone()));
    }

    #[test]
    fn only_picture_files_of_the_folder_take_turns() {
        let dir = std::env::temp_dir().join(format!("zohara-slides-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub.png")).unwrap();
        for name in ["b.JPG", "a.png", "notes.txt", "c.jpeg", "none"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let names: Vec<String> = pictures(&dir).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["a.png", "b.JPG", "c.jpeg"]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(pictures(&dir).is_empty());
    }
}
