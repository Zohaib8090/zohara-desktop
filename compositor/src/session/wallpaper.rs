//! The picture behind everything: `appearance.wallpaper` in the settings file or `[wallpapers]` for one screen, else
//! what was chosen by hand (`wallpaper_choice.rs` has the order), else `ZOHARA_WALLPAPER` (which the login script takes
//! from Plasma). A PNG or JPEG, or a Plasma wallpaper folder. It is read and sized in a thread of its own, so a large
//! picture never holds up the screen. A shell's own background surface covers it.

use std::path::PathBuf;

use smithay::{
    backend::{allocator::Fourcc, renderer::element::memory::MemoryRenderBuffer},
    output::Output,
    reexports::calloop::channel::{self, Sender},
    utils::Transform,
};

use crate::{
    picture::{Picture, load, path_of, picture_file},
    slideshow::Slideshow,
    state::State,
    wallpaper_choice::{self as choice, Ask, Choices, Wanted},
    wallpaper_fit::arrange,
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
}

/// A picture ready to draw, for these screens.
pub struct Ready {
    screens: Vec<String>,
    /// In pixels.
    pub size: (i32, i32),
    pub picture: MemoryRenderBuffer,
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
}

impl Wallpaper {
    /// The picture ready for a screen of this many pixels.
    pub fn on(&self, screen: &str, size: (i32, i32)) -> Option<&MemoryRenderBuffer> {
        self.ready.iter().find(|r| r.size == size && r.screens.iter().any(|s| s == screen)).map(|r| &r.picture)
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
        for (job, made) in loaded.jobs.into_iter().zip(loaded.made) {
            match made {
                Ok(pixels) => {
                    let size = (job.size.0 as i32, job.size.1 as i32);
                    let picture = MemoryRenderBuffer::from_slice(&pixels, Fourcc::Argb8888, size, 1, Transform::Normal, None);
                    next.push(Ready { screens: job.screens, size, picture });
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
    }

    /// The picture for every screen: chosen by hand, else the settings file's, else the one the login script names. The
    /// lock screen has it too.
    pub fn chosen_wallpaper(&self) -> Option<String> {
        self.wallpaper_for(&[]).map(|w| w.picture)
    }

    fn wallpaper_for(&self, names: &[String]) -> Option<Wanted> {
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
            // Plasma's video is not what this desktop shows, also when it has no picture of its own
            if self.space.outputs().next().is_some()
                && let Some(folder) = zohara_greeter::own_folder()
            {
                let _ = zohara_greeter::publish_video(&folder, None);
                if jobs.is_empty() {
                    let _ = zohara_greeter::publish(&folder, None);
                }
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
        let started = std::thread::Builder::new().name("wallpaper".into()).spawn(move || {
            let made = make(&jobs);
            let _ = answers.send(Loaded { jobs, made });
            if let (Some((picture, size)), Some(folder)) = (at_sign_in, zohara_greeter::own_folder())
                && let Err(e) = zohara_greeter::publish(&folder, Some(&picture_file(&path_of(&picture), size)))
            {
                eprintln!("zohara-session: the wallpaper is not kept for the sign-in screen: {e}");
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
        w.take(Loaded { jobs: vec![job("A"), job("B")], made: vec![Ok(vec![1; 8]), Ok(vec![2; 8])] });
        assert!(w.on("A", (2, 1)).is_some() && w.on("B", (2, 1)).is_some() && w.on("A", (3, 1)).is_none());
        w.take(Loaded { jobs: vec![job("A"), job("B")], made: vec![Ok(vec![3; 8]), Err("broken".into())] });
        assert!(w.on("A", (2, 1)).is_some() && w.on("B", (2, 1)).is_some());
        assert_eq!(w.ready.len(), 2);
        // an answer that a later choice overtook is dropped
        w.asked = vec![job("C")];
        w.take(Loaded { jobs: vec![job("A")], made: vec![Ok(vec![4; 8])] });
        assert_eq!(w.ready.len(), 2);
    }
}
