//! The picture behind everything: `appearance.wallpaper` in the settings file or `[wallpapers]` for one screen, else
//! what was chosen by hand (`wallpaper_choice.rs` has the order), else `ZOHARA_WALLPAPER` (which the login script takes
//! from Plasma). A PNG or JPEG, or a Plasma wallpaper folder. It is read and sized in a thread of its own, so a large
//! picture never holds up the screen. A shell's own background surface covers it.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use smithay::{
    backend::{allocator::Fourcc, renderer::element::memory::MemoryRenderBuffer},
    output::Output,
    reexports::calloop::channel::{self, Sender, SyncSender},
    utils::{Rectangle, Transform},
};

use zohara_greeter::back::Shown;

use crate::{
    picture::{Picture, is_video, load, path_of, picture_file},
    slideshow::Slideshow,
    state::State,
    video_wallpaper::{Frame, LOW_FPS, Player, Power, USUAL_FPS, power_step},
    wallpaper_choice::{self as choice, Ask, Choices, Wanted},
    wallpaper_fit::{Fit, arrange},
    windows,
};

/// One picture to make: the same for every screen that wants the same at the same size.
#[derive(Debug, Clone, PartialEq)]
struct Job {
    screens: Vec<String>,
    /// In pixels.
    size: (usize, usize),
    wanted: Wanted,
}

/// The jobs for the screens, each with its name and pixels, and what it shows.
fn jobs(screens: Vec<(String, (usize, usize), Wanted)>) -> Vec<Job> {
    let mut jobs: Vec<Job> = Vec::new();
    for (name, size, wanted) in screens {
        match jobs.iter_mut().find(|j| j.size == size && j.wanted == wanted) {
            Some(job) => job.screens.push(name),
            None => jobs.push(Job { screens: vec![name], size, wanted }),
        }
    }
    jobs
}

/// What each screen shows, for the shell's wallpaper window: its connector, how the picture lies and the picture, a line
/// a screen with a tab between.
fn state_text(jobs: &[Job]) -> String {
    let plain = |t: &str| t.replace(char::is_control, " ");
    let line = |name: &String, job: &Job| format!("{}\t{}\t{}\n", plain(name), job.wanted.fit.word(), plain(&job.wanted.picture));
    jobs.iter().flat_map(|job| job.screens.iter().map(move |name| line(name, job))).collect()
}

/// The pixels for each job; jobs that take the same file one after the other share one reading of it.
fn make(jobs: &[Job]) -> Vec<Result<Vec<u8>, String>> {
    let mut read: Option<(PathBuf, Result<Picture, String>)> = None;
    jobs.iter()
        .map(|job| {
            let file = picture_file(&path_of(&job.wanted.picture), job.size);
            if read.as_ref().is_none_or(|(f, _)| *f != file) {
                let picture = load(&file);
                read = Some((file, picture));
            }
            match read.as_ref().map(|(_, picture)| picture) {
                Some(Ok(picture)) => Ok(arrange(picture, job.wanted.fit, job.wanted.colour, job.size)),
                Some(Err(e)) => Err(e.clone()),
                None => Err("no picture".into()),
            }
        })
        .collect()
}

/// What the thread sends back: the jobs it had, and the pixels of each.
pub struct Loaded {
    jobs: Vec<Job>,
    made: Vec<Result<Vec<u8>, String>>,
    /// For each job that is a video, the still picture of a very low battery.
    rests: Vec<Option<Vec<u8>>>,
}

/// What stands in for a video when the battery is very low: Zohara's picture for it, else the usual one.
const RESTING: [&str; 2] = ["/usr/share/wallpapers/ZoharaResting", "/usr/share/wallpapers/Next"];

fn resting(jobs: &[Job]) -> Vec<Option<Vec<u8>>> {
    jobs.iter()
        .map(|job| {
            if !is_video(&picture_file(&path_of(&job.wanted.picture), job.size)) {
                return None;
            }
            let file = RESTING.iter().map(Path::new).find(|p| p.exists())?;
            let picture = load(&picture_file(file, job.size)).ok()?;
            Some(arrange(&picture, Fit::Fill, job.wanted.colour, job.size))
        })
        .collect()
}

/// A picture ready to draw, for these screens.
pub struct Ready {
    screens: Vec<String>,
    /// In pixels.
    pub size: (i32, i32),
    pub picture: MemoryRenderBuffer,
    /// When the picture is a video: what it was made for, and what plays it.
    job: (Wanted, Option<Player>),
    rest: Option<MemoryRenderBuffer>,
}

#[derive(Default)]
pub struct Wallpaper {
    asked: Vec<Job>,
    ready: Vec<Ready>,
    answers: Option<Sender<Loaded>>,
    /// Chosen in the shell's wallpaper window, and the settings it was chosen over.
    hand: Option<Choices>,
    /// What was chosen by hand until a picture was asked for, while that picture is being read.
    before: Option<Option<Choices>>,
    settings: Choices,
    /// The pictures that take turns, if the settings ask for that.
    pub slides: Slideshow,
    /// What the shell was last told (`state_text`).
    said: Option<String>,
    frames: Option<SyncSender<Frame>>,
    /// What Plasma was last given (`zohara_greeter::back`).
    given: Option<Shown>,
    players: u64,
    /// The battery's level while it drains, and when that was looked at.
    battery: Option<(Instant, Option<u8>)>,
    /// What that level lets a video do.
    power: Power,
}

impl Wallpaper {
    /// Puts a video's frame into its wallpaper. True if it was still wanted.
    fn frame(&mut self, frame: &Frame) -> bool {
        let Some(ready) = self.ready.iter_mut().find(|r| r.job.1.as_ref().is_some_and(|p| p.id == frame.player)) else { return false };
        let whole = Rectangle::from_size(ready.size.into());
        let drawn = ready.picture.render().draw(|buffer| {
            if buffer.len() == frame.pixels.len() {
                buffer.copy_from_slice(&frame.pixels);
            }
            Ok::<_, std::convert::Infallible>(vec![whole])
        });
        drawn.is_ok()
    }

    /// The picture ready for a screen of this many pixels.
    pub fn on(&self, screen: &str, size: (i32, i32)) -> Option<&MemoryRenderBuffer> {
        self.ready.iter().find(|r| r.size == size && r.screens.iter().any(|s| s == screen)).map(|r| match &r.rest {
            Some(still) if self.power == Power::Rest => still,
            _ => &r.picture,
        })
    }

    /// Takes in what was made. The picture in use stays on the screens whose new one could not be read; those pictures
    /// are given back.
    fn take(&mut self, loaded: Loaded) -> Vec<String> {
        // a later choice may have overtaken this one
        if self.asked != loaded.jobs {
            return Vec::new();
        }
        let mut failed: Vec<String> = Vec::new();
        let mut unread: Vec<String> = Vec::new();
        let mut next = Vec::new();
        let mut rests = loaded.rests.into_iter();
        for (job, made) in loaded.jobs.into_iter().zip(loaded.made) {
            let rest = rests.next().flatten();
            match made {
                Ok(pixels) => {
                    let size = (job.size.0 as i32, job.size.1 as i32);
                    let picture = MemoryRenderBuffer::from_slice(&pixels, Fourcc::Argb8888, size, 1, Transform::Normal, None);
                    let rest = rest.map(|pixels| MemoryRenderBuffer::from_slice(&pixels, Fourcc::Argb8888, size, 1, Transform::Normal, None));
                    next.push(Ready { screens: job.screens, size, picture, job: (job.wanted, None), rest });
                }
                Err(e) => {
                    eprintln!("zohara-session: wallpaper not used. {e}");
                    failed.extend(job.screens);
                    unread.push(job.wanted.picture);
                }
            }
        }
        for mut old in self.ready.drain(..) {
            old.screens.retain(|s| failed.contains(s));
            if !old.screens.is_empty() {
                next.push(old);
            }
        }
        self.ready = next;
        if unread.is_empty() {
            self.before = None;
        }
        unread
    }
}

impl State {
    pub fn watch_wallpaper(&mut self) {
        self.wallpaper.settings = self.config.wallpapers.clone();
        // started before the choice by hand is read back, so that a slideshow that was there all along does not drop it
        self.sync_slideshow();
        self.wallpaper.hand = choice::path().and_then(|file| choice::recall(&file, &self.wallpaper.settings));
        let (answers, heard) = channel::channel();
        let added = self.handle.insert_source(heard, |event: channel::Event<Loaded>, (), state| {
            if let channel::Event::Msg(loaded) = event {
                let unread = state.wallpaper.take(loaded);
                for picture in &unread {
                    state.refuse_wallpaper(picture);
                }
                // the answer to the request has come, so there is nothing to take back any more
                if !unread.is_empty() {
                    state.wallpaper.before = None;
                }
            }
        });
        match added {
            Ok(_) => self.wallpaper.answers = Some(answers),
            Err(e) => eprintln!("zohara-session: no wallpaper: {e}"),
        }
        // one frame waits at most: a player is never ahead of the screen
        let (frames, coming) = channel::sync_channel(1);
        let added = self.handle.insert_source(coming, |event: channel::Event<Frame>, (), state| {
            if let channel::Event::Msg(frame) = event {
                state.wallpaper.frame(&frame);
            }
        });
        match added {
            Ok(_) => self.wallpaper.frames = Some(frames),
            Err(e) => eprintln!("zohara-session: video wallpapers stay still: {e}"),
        }
    }

    /// What Plasma is to be given for the first screen: only what was chosen here (a wallpaper that came from Plasma
    /// and was not changed is Plasma's already).
    fn for_plasma(&self, wanted: &Wanted, size: (usize, usize)) -> Option<Shown> {
        let settings = &self.config.wallpapers;
        let chosen = self.wallpaper.hand.as_ref().is_some_and(|h| h.every.picture.is_some() || h.every.fit.is_some() || !h.screens.is_empty())
            || settings.every.picture.is_some()
            || settings.every.fit.is_some()
            || self.config.slideshow.folder.is_some()
            || self.wallpaper.given.is_some();
        if !chosen {
            return None;
        }
        let fit = wanted.fit.word();
        // a slideshow is given as a whole, not one picture after another
        let by_hand = self.wallpaper.hand.as_ref().is_some_and(|h| h.every.picture.is_some());
        if let Some(folder) = self.config.slideshow.folder.clone().filter(|_| !by_hand) {
            return Some(Shown::Slides { folder, fit, every: self.config.slideshow.every });
        }
        let path = path_of(&wanted.picture);
        let file = if path.is_dir() { path } else { picture_file(&path, size) };
        Some(match is_video(&file) && !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("gif")) {
            true => Shown::Video { file, fit, speed: self.config.appearance.video_speed.unwrap_or(1.0) },
            // a GIF moves in Plasma's picture plugin
            false => Shown::Picture { file, fit },
        })
    }

    /// Starts a player for each video that has none, and stops those nobody can see from working.
    fn play_wallpapers(&mut self) {
        if self.wallpaper.ready.iter().all(|r| !is_video(&path_of(&r.job.0.picture))) {
            return;
        }
        let settings = &self.config.appearance;
        let fps = settings.video_fps.map_or(USUAL_FPS, u32::from);
        let speed = settings.video_speed.or_else(|| std::env::var("ZOHARA_WALLPAPER_SPEED").ok()?.parse().ok()).map_or(1.0, |s| s.clamp(0.25, 2.0));
        let (pause_covered, pause_on_battery) = (settings.video_pause_covered != Some(false), settings.video_pause_on_battery == Some(true));
        let (half, rest) = (settings.video_battery_half.unwrap_or(30), settings.video_battery_rest.unwrap_or(20));
        if self.wallpaper.battery.is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(5)) {
            let dir = crate::critical::supplies_dir();
            let level = crate::critical::read(&dir).filter(|r| !r.charger && r.draining).map(|r| r.percent);
            self.wallpaper.battery = Some((Instant::now(), level));
        }
        let level = self.wallpaper.battery.and_then(|(_, level)| level);
        let power = power_step(level, half, rest);
        if power == Power::Rest && self.wallpaper.power != Power::Rest {
            let words = format!("Battery at {}%. A still picture is shown until the charger is in.", level.unwrap_or_default());
            self.spawn(&format!("exec notify-send -a 'Zohara' -i battery-low 'Live wallpaper stopped' '{words}'"));
        }
        self.wallpaper.power = power;
        let fps = if power == Power::Half { fps.min(LOW_FPS) } else { fps };
        let still = power == Power::Rest || (pause_on_battery && level.is_some());
        // the overview shows the wallpaper behind whatever covers it on the desktop
        let overview = self.overview.is_some();
        let seen: Vec<String> = self
            .space
            .outputs()
            .filter(|o| !self.idle.screens_off && !self.power.off.contains(&o.name()) && !self.lock.locked)
            .filter(|o| {
                let covers = |w: &smithay::desktop::Window| matches!(windows::mode(w), windows::Mode::Fullscreen | windows::Mode::Maximized);
                overview || !pause_covered || !self.space.elements_for_output(o).any(covers)
            })
            .map(|o| o.name())
            .collect();
        let Some(frames) = self.wallpaper.frames.clone() else { return };
        let players = &mut self.wallpaper.players;
        for ready in &mut self.wallpaper.ready {
            let wanted = &ready.job.0;
            let file = picture_file(&path_of(&wanted.picture), (ready.size.0 as usize, ready.size.1 as usize));
            if !is_video(&file) {
                continue;
            }
            let shown = !still && ready.screens.iter().any(|s| seen.contains(s));
            // another frame rate is another start of ffmpeg
            if ready.job.1.as_ref().is_some_and(|p| p.most_fps != fps) {
                ready.job.1 = None;
            }
            if ready.job.1.is_none() && shown {
                *players += 1;
                let size = (ready.size.0 as usize, ready.size.1 as usize);
                match Player::new(*players, file, wanted.fit, wanted.colour, size, (fps, speed), frames.clone()) {
                    Ok(player) => ready.job.1 = Some(player),
                    Err(e) => eprintln!("zohara-session: the video wallpaper does not play: {e}"),
                }
            }
            if let Some(player) = &ready.job.1 {
                player.set_paused(!shown);
            }
        }
    }

    /// The picture for every screen: chosen by hand, else the settings file's, else the one the login script names. The
    /// lock screen has it too.
    pub fn chosen_wallpaper(&self) -> Option<String> {
        self.wallpaper_for(&[]).map(|w| w.picture)
    }

    fn wallpaper_for(&self, names: &[String]) -> Option<Wanted> {
        let mut wanted = self.wallpaper_said(names)?;
        // Plasma's picture, shown because nothing was said here, lies as it did there
        let settings = &self.config.wallpapers;
        let said_fit = self.wallpaper.hand.as_ref().is_some_and(|h| h.every.fit.is_some()) || settings.every.fit.is_some();
        if !said_fit
            && std::env::var("ZOHARA_WALLPAPER").is_ok_and(|usual| usual.trim() == wanted.picture)
            && let Some(fit) = std::env::var("ZOHARA_WALLPAPER_FIT").ok().and_then(|word| Fit::from_word(&word))
        {
            wanted.fit = fit;
        }
        Some(wanted)
    }

    fn wallpaper_said(&self, names: &[String]) -> Option<Wanted> {
        let usual = std::env::var("ZOHARA_WALLPAPER").ok();
        let hand = self.wallpaper.hand.as_ref();
        match self.wallpaper.slides.current() {
            // the slideshow's picture stands where the settings' one for every screen does
            Some(slide) => {
                let mut settings = self.config.wallpapers.clone();
                settings.every.picture = Some(slide.to_owned());
                choice::wanted(names, hand, &settings, usual.as_deref())
            }
            None => choice::wanted(names, hand, &self.config.wallpapers, usual.as_deref()),
        }
    }

    /// The names a screen may have in the settings: its connector, then its make, model and serial.
    fn wallpaper_names(&self, output: &Output) -> Vec<String> {
        #[cfg(feature = "drm")]
        let identity = self.screen_identity(output);
        #[cfg(not(feature = "drm"))]
        let identity = None;
        std::iter::once(output.name()).chain(identity).collect()
    }

    /// What the shell's wallpaper window asked for: held until the settings file says something new about wallpapers.
    pub fn choose_wallpaper(&mut self, ask: Ask) {
        match &ask {
            Ask::Set { picture: Some(_), .. } => self.wallpaper.before = Some(self.wallpaper.hand.clone()),
            Ask::Set { .. } => {}
            Ask::Reset => self.wallpaper.before = None,
        }
        self.wallpaper.hand = choice::after(self.wallpaper.hand.take(), &self.config.wallpapers, ask);
        self.keep_wallpaper();
    }

    /// A picture that cannot be read does not stay chosen by hand (`wallpaper_choice::without`).
    fn refuse_wallpaper(&mut self, picture: &str) {
        let Some((hand, keep)) = choice::without(self.wallpaper.hand.as_ref(), &mut self.wallpaper.before, picture) else { return };
        self.wallpaper.hand = hand;
        if keep {
            self.keep_wallpaper();
        }
    }

    fn keep_wallpaper(&self) {
        let kept = match choice::path() {
            Some(file) => choice::remember(&file, self.wallpaper.hand.as_ref(), &self.config.wallpapers),
            None => Err("no home folder".into()),
        };
        if let Err(e) = kept {
            eprintln!("zohara-session: the wallpaper is not kept for the next start: {e}");
        }
    }

    /// Called every round: asks for the pictures again when the choice or the screens changed.
    pub fn sync_wallpaper(&mut self) {
        self.play_wallpapers();
        // another folder to take pictures from is a new word of the settings about the wallpaper
        let new_folder = self.sync_slideshow();
        if new_folder || self.wallpaper.settings != self.config.wallpapers {
            self.wallpaper.settings = self.config.wallpapers.clone();
            self.wallpaper.before = None;
            if self.wallpaper.hand.take().is_some() {
                self.keep_wallpaper();
            }
        }
        let screens = self
            .space
            .outputs()
            .filter_map(|o| {
                let p = crate::render::screen_pixels(o)?;
                let size = (usize::try_from(p.w).ok()?, usize::try_from(p.h).ok()?);
                Picture::checked(size.0, size.1).ok()?;
                Some((o.name(), size, self.wallpaper_for(&self.wallpaper_names(o))?))
            })
            .collect();
        let jobs = jobs(screens);
        let said = state_text(&jobs);
        if self.wallpaper.said.as_ref() != Some(&said) {
            self.write_file("zohara-wallpaper", &said);
            self.wallpaper.said = Some(said);
            // with no picture here, Plasma's picture or video must not stay on the sign-in screen
            if jobs.is_empty()
                && self.space.outputs().next().is_some()
                && let Some(folder) = zohara_greeter::own_folder()
            {
                let _ = zohara_greeter::publish_video(&folder, None);
                let _ = zohara_greeter::publish(&folder, None);
            }
        }
        if self.wallpaper.asked == jobs {
            return;
        }
        // a screen that has no wallpaper any more
        self.wallpaper.ready.retain(|r| r.screens.iter().any(|s| jobs.iter().any(|j| j.screens.contains(s))));
        if jobs.is_empty() {
            self.wallpaper.asked = jobs;
            return;
        }
        let Some(answers) = self.wallpaper.answers.clone() else { return };
        self.wallpaper.asked = jobs.clone();
        // the sign-in screen shows the picture of the built-in screen, else of the first
        let at_sign_in = jobs.iter().find(|j| j.screens.iter().any(|s| s.starts_with("eDP") || s.starts_with("LVDS"))).or(jobs.first()).map(|j| (j.wanted.picture.clone(), j.size));
        let plasma = jobs.first().and_then(|j| self.for_plasma(&j.wanted, j.size)).filter(|shown| self.wallpaper.given.as_ref() != Some(shown));
        if plasma.is_some() {
            self.wallpaper.given = plasma.clone();
        }
        let started = std::thread::Builder::new().name("wallpaper".into()).spawn(move || {
            let made = make(&jobs);
            let rests = resting(&jobs);
            // only a picture that could be read is passed on
            let readable = made.first().is_some_and(Result::is_ok);
            let _ = answers.send(Loaded { jobs, made, rests });
            if let Some(shown) = plasma.filter(|_| readable)
                && let Err(e) = zohara_greeter::back::give_to_plasma(&shown)
            {
                eprintln!("zohara-session: Plasma does not get the wallpaper: {e}");
            }
            if let (Some((picture, size)), Some(folder)) = (at_sign_in, zohara_greeter::own_folder()) {
                let file = picture_file(&path_of(&picture), size);
                // a video goes as it is; the sign-in screen's own background shows until it plays
                let (still, video) = if is_video(&file) { (None, Some(&file)) } else { (Some(&file), None) };
                let done = zohara_greeter::publish_video(&folder, video.map(|v| v.as_path())).and(zohara_greeter::publish(&folder, still.map(|s| s.as_path())));
                if let Err(e) = done {
                    eprintln!("zohara-session: the wallpaper is not kept for the sign-in screen: {e}");
                }
            }
        });
        if let Err(e) = started {
            eprintln!("zohara-session: no wallpaper: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wallpaper_fit::Fit;

    fn wanted(picture: &str, fit: Fit) -> Wanted {
        Wanted { picture: picture.into(), fit, colour: [0; 3] }
    }

    fn screen(name: &str, size: (usize, usize), wanted: Wanted) -> (String, (usize, usize), Wanted) {
        (name.to_owned(), size, wanted)
    }

    #[test]
    fn screens_that_show_the_same_share_a_picture() {
        let same = || wanted("/a.png", Fit::Fill);
        let got = jobs(vec![
            screen("A", (10, 10), same()),
            screen("B", (10, 10), same()),
            screen("C", (20, 10), same()),
            screen("D", (10, 10), wanted("/a.png", Fit::Tile)),
        ]);
        let screens: Vec<Vec<String>> = got.iter().map(|j| j.screens.clone()).collect();
        assert_eq!(screens, [vec!["A", "B"], vec!["C"], vec!["D"]]);
        assert_eq!(state_text(&got), "A\tfill\t/a.png\nB\tfill\t/a.png\nC\tfill\t/a.png\nD\ttile\t/a.png\n");
    }

    #[test]
    fn a_picture_that_cannot_be_read_leaves_the_old_one_on_its_screen_only() {
        let job = |name: &str| Job { screens: vec![name.to_owned()], size: (2, 1), wanted: wanted(name, Fit::Fill) };
        let mut w = Wallpaper { asked: vec![job("A"), job("B")], ..Wallpaper::default() };
        w.take(Loaded { jobs: vec![job("A"), job("B")], made: vec![Ok(vec![1; 8]), Ok(vec![2; 8])], rests: Vec::new() });
        assert!(w.on("A", (2, 1)).is_some() && w.on("B", (2, 1)).is_some() && w.on("A", (3, 1)).is_none());
        w.take(Loaded { jobs: vec![job("A"), job("B")], made: vec![Ok(vec![3; 8]), Err("broken".into())], rests: Vec::new() });
        assert!(w.on("A", (2, 1)).is_some() && w.on("B", (2, 1)).is_some());
        assert_eq!(w.ready.len(), 2);
        // an answer that a later choice overtook is dropped
        w.asked = vec![job("C")];
        w.take(Loaded { jobs: vec![job("A")], made: vec![Ok(vec![4; 8])], rests: Vec::new() });
        assert_eq!(w.ready.len(), 2);
    }
}
