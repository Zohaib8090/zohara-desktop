//! The picture behind everything: `appearance.wallpaper` in the settings file, else `ZOHARA_WALLPAPER` (which the
//! login script takes from Plasma). A PNG or JPEG, or a Plasma wallpaper folder. It is read and sized in a thread of its
//! own, so a large picture never holds up the screen. A shell's own background surface covers it.

use std::path::{Path, PathBuf};

use smithay::{
    backend::{allocator::Fourcc, renderer::element::memory::MemoryRenderBuffer},
    reexports::calloop::channel::{self, Sender},
    utils::Transform,
};

use crate::{
    picture::{Picture, load, path_of, picture_file},
    state::State,
};

/// The picture sized for each screen; screens that take the same file share one reading of it.
fn make(path: &Path, sizes: &[(usize, usize)]) -> Result<Vec<ForScreen>, String> {
    let mut read: Option<(PathBuf, Picture)> = None;
    let mut made = Vec::new();
    for &(w, h) in sizes {
        let file = picture_file(path, (w, h));
        if read.as_ref().is_none_or(|(f, _)| *f != file) {
            let picture = load(&file)?;
            read = Some((file, picture));
        }
        if let Some((_, picture)) = &read {
            made.push(((w, h), picture.cover(w, h)));
        }
    }
    Ok(made)
}

/// What the thread sends back: the picture sized for each screen asked for.
pub struct Loaded {
    path: PathBuf,
    sizes: Vec<ForScreen>,
}

/// One screen size in pixels, and the picture for it.
type ForScreen = ((usize, usize), Vec<u8>);

#[derive(Default)]
pub struct Wallpaper {
    /// The picture wanted and the screen sizes it was asked for.
    asked: Option<(PathBuf, Vec<(usize, usize)>)>,
    /// Ready to draw, by screen size in pixels.
    pub ready: Vec<((i32, i32), MemoryRenderBuffer)>,
    answers: Option<Sender<Result<Loaded, String>>>,
}

impl State {
    pub fn watch_wallpaper(&mut self) {
        let (answers, heard) = channel::channel();
        let added = self.handle.insert_source(heard, |event: channel::Event<Result<Loaded, String>>, (), state| {
            let channel::Event::Msg(result) = event else { return };
            match result {
                Ok(loaded) => {
                    // a later choice may have overtaken this one
                    if state.wallpaper.asked.as_ref().is_some_and(|(p, _)| *p == loaded.path) {
                        state.wallpaper.ready = loaded
                            .sizes
                            .into_iter()
                            .map(|((w, h), pixels)| {
                                let size = (w as i32, h as i32);
                                (size, MemoryRenderBuffer::from_slice(&pixels, Fourcc::Argb8888, size, 1, Transform::Normal, None))
                            })
                            .collect();
                    }
                }
                // the picture in use stays
                Err(e) => eprintln!("zohara-session: wallpaper not used. {e}"),
            }
        });
        match added {
            Ok(_) => self.wallpaper.answers = Some(answers),
            Err(e) => eprintln!("zohara-session: no wallpaper: {e}"),
        }
    }

    /// The picture the person chose: the settings file's, else the one the login script names.
    pub fn chosen_wallpaper(&self) -> Option<String> {
        self.config
            .appearance
            .wallpaper
            .clone()
            .or_else(|| std::env::var("ZOHARA_WALLPAPER").ok())
            .filter(|w| !w.trim().is_empty())
    }

    /// Called every round: asks for the picture again when the choice or the screens changed.
    pub fn sync_wallpaper(&mut self) {
        let Some(chosen) = self.chosen_wallpaper() else {
            self.wallpaper.asked = None;
            self.wallpaper.ready.clear();
            return;
        };
        let path = path_of(chosen.trim());
        let mut sizes: Vec<(usize, usize)> = self
            .space
            .outputs()
            .filter_map(crate::render::screen_pixels)
            .filter_map(|p| Some((usize::try_from(p.w).ok()?, usize::try_from(p.h).ok()?)))
            .filter(|(w, h)| Picture::checked(*w, *h).is_ok())
            .collect();
        sizes.sort_unstable();
        sizes.dedup();
        if sizes.is_empty() || self.wallpaper.asked.as_ref() == Some(&(path.clone(), sizes.clone())) {
            return;
        }
        let Some(answers) = self.wallpaper.answers.clone() else { return };
        self.wallpaper.asked = Some((path.clone(), sizes.clone()));
        let started = std::thread::Builder::new().name("wallpaper".into()).spawn(move || {
            let result: Result<Loaded, String> = make(&path, &sizes).map(|made| Loaded { sizes: made, path });
            let _ = answers.send(result);
        });
        if let Err(e) = started {
            eprintln!("zohara-session: no wallpaper: {e}");
        }
    }
}
