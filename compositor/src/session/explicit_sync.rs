//! Explicit sync (`linux-drm-syncobj-v1`): a program says with each picture when its drawing is finished (the acquire
//! point) and is told when we are done with the picture (the release point). NVIDIA's driver needs it: it does not tell
//! the other side by itself, so a picture could be shown half drawn or drawn over while it is read (flicker).
//!
//! * **Acquire.** A commit whose drawing is not finished is held (`hold_until_drawn`) until the card signals it. The
//!   wait is a file the event loop watches; nothing else waits. A surface that is destroyed lets its commits go. One
//!   program gets so many such files at once (`MOST_HELD`) and no more.
//! * **Release.** Smithay signals the point when the last holder of the picture lets it go, which is as soon as the
//!   program commits the next one. The card may still be reading the old picture then, so each frame on its way to a
//!   screen holds the pictures it reads (`being_read`) until it is shown: by then the reading is over.
//!
//! The points are kept on the main card (`offer_explicit_sync`). They are the kernel's, not one driver's, so a program
//! that draws on the second card can be waited for there too. It is offered only where the kernel can signal such a file,
//! and only with pictures from the graphics card. `ZOHARA_NO_EXPLICIT_SYNC=1` leaves it out, to compare or to rule it out.

use smithay::{
    backend::{
        drm::DrmDeviceFd,
        renderer::{
            sync::Fence,
            utils::{Buffer, with_renderer_surface_state},
        },
    },
    reexports::{
        calloop::RegistrationToken,
        wayland_server::{Resource, protocol::wl_surface::WlSurface},
    },
    wayland::{
        compositor::{Barrier, add_blocker, with_states},
        drm_syncobj::{DrmSyncobjCachedState, DrmSyncobjHandler, DrmSyncobjState, supports_syncobj_eventfd},
    },
};

use crate::{barriers::tree_of, state::State};

/// The most commits of one program watched at a time. Each watch is an open file of the compositor's, and a program whose
/// drawing never finishes must not use them all up. A working program has a few pictures a surface on their way.
const MOST_HELD: usize = 128;

/// A commit held until its picture is drawn. `S` is the surface, `T` what watches for the drawing.
struct Waiting<S, T> {
    surface: S,
    drawn: Barrier,
    watch: T,
}

/// The commits held now.
struct Held<S, T>(Vec<Waiting<S, T>>);

impl<S: PartialEq, T> Held<S, T> {
    /// Whether no more commits of the program that has the surfaces `its` says yes to are watched.
    fn full(&self, its: impl Fn(&S) -> bool) -> bool {
        self.0.iter().filter(|w| its(&w.surface)).count() >= MOST_HELD
    }

    /// The picture is drawn: its commit may go on.
    fn drawn(&mut self, drawn: &Barrier) {
        drawn.signal();
        self.0.retain(|w| &w.drawn != drawn);
    }

    /// The surface is gone: its commits may go on. Returns the watches that are no longer needed.
    fn gone(&mut self, surface: &S) -> Vec<T> {
        self.0
            .extract_if(.., |w| &w.surface == surface)
            .map(|w| {
                w.drawn.signal();
                w.watch
            })
            .collect()
    }
}

pub struct ExplicitSync {
    offered: Option<DrmSyncobjState>,
    held: Held<WlSurface, RegistrationToken>,
}

impl Default for ExplicitSync {
    fn default() -> Self {
        Self { offered: None, held: Held(Vec::new()) }
    }
}

/// On a surface that has used explicit sync: only the pictures of such are held while they are read.
struct Uses;

/// Whether the person switched it off (`ZOHARA_NO_EXPLICIT_SYNC=1`).
fn switched_off(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| v == "1")
}

impl DrmSyncobjHandler for State {
    fn drm_syncobj_state(&mut self) -> Option<&mut DrmSyncobjState> {
        self.explicit_sync.offered.as_mut()
    }
}

impl State {
    /// Offers explicit sync to programs, if the main card `card` can do it.
    pub fn offer_explicit_sync(&mut self, card: DrmDeviceFd) {
        if self.explicit_sync.offered.is_some() {
            return;
        }
        if switched_off(std::env::var_os("ZOHARA_NO_EXPLICIT_SYNC").as_deref()) {
            eprintln!("zohara-session: explicit sync: switched off");
        } else if supports_syncobj_eventfd(&card) {
            self.explicit_sync.offered = Some(DrmSyncobjState::new::<State>(&self.display_handle, card));
            eprintln!("zohara-session: explicit sync: offered");
        } else {
            eprintln!("zohara-session: explicit sync: this card cannot do it");
        }
    }

    /// A commit is being made: if its picture is still being drawn, the commit is held until it is.
    pub fn hold_until_drawn(&mut self, surface: &WlSurface) {
        if self.explicit_sync.offered.is_none() {
            return;
        }
        let point = with_states(surface, |s| {
            let point = s.cached_state.get::<DrmSyncobjCachedState>().pending().acquire_point.clone();
            if point.is_some() {
                s.data_map.insert_if_missing_threadsafe(|| Uses);
            }
            point
        });
        let Some(point) = point else { return };
        let Some(client) = surface.client() else { return };
        if point.is_signaled() {
            return;
        }
        // one more is not watched: it still waits behind the held ones of its surface
        if self.explicit_sync.held.full(|s| s.id().same_client_as(&surface.id())) {
            return;
        }
        // Smithay's own blocker cannot be let go by hand, so its watch signals one that can
        let watch = match point.generate_blocker() {
            Ok((_, watch)) => watch,
            Err(e) => {
                eprintln!("zohara-session: explicit sync: a picture may be shown before it is finished: {e}");
                return;
            }
        };
        let drawn = Barrier::new(false);
        let seen = drawn.clone();
        let added = self.handle.insert_source(watch, move |_, _, state| {
            state.explicit_sync.held.drawn(&seen);
            state.apply_cleared(vec![client.clone()]);
            Ok(())
        });
        match added {
            Ok(watch) => {
                add_blocker(surface, drawn.clone());
                self.explicit_sync.held.0.push(Waiting { surface: surface.clone(), drawn, watch });
            }
            Err(e) => eprintln!("zohara-session: explicit sync: a picture may be shown before it is finished: {e}"),
        }
    }

    /// A surface is destroyed. Its commits may be part of its parent's, which must not wait for ever.
    pub fn drawing_surface_destroyed(&mut self, surface: &WlSurface) {
        let watches = self.explicit_sync.held.gone(surface);
        if watches.is_empty() {
            return;
        }
        for watch in watches {
            self.handle.remove(watch);
        }
        if let Some(client) = surface.client() {
            // after the surface is gone, not in the middle of destroying it
            self.handle.insert_idle(move |state| state.apply_cleared(vec![client]));
        }
    }

    /// The pictures of programs with explicit sync that a frame drawn now may read: of every window, since the overview
    /// and the animations draw windows that are not on the screen, and of what else is on `output`.
    pub fn being_read(&self, output: &smithay::output::Output) -> Vec<Buffer> {
        if self.explicit_sync.offered.is_none() {
            return Vec::new();
        }
        let windows = self.all_windows().filter_map(|w| w.toplevel()).flat_map(|t| tree_of(t.wl_surface()));
        windows
            .chain(self.surfaces_on(output))
            .filter(|surface| with_states(surface, |s| s.data_map.get::<Uses>().is_some()))
            .filter_map(|surface| with_renderer_surface_state(&surface, |s| s.buffer().cloned()).flatten())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(all: &[(u32, &Barrier, char)]) -> Held<u32, char> {
        Held(all.iter().map(|(surface, drawn, watch)| Waiting { surface: *surface, drawn: (*drawn).clone(), watch: *watch }).collect())
    }

    #[test]
    fn a_finished_drawing_lets_only_its_own_commit_go() {
        let (first, second) = (Barrier::new(false), Barrier::new(false));
        let mut held = held(&[(1, &first, 'a'), (1, &second, 'b')]);
        held.drawn(&second);
        assert!(second.is_signaled() && !first.is_signaled());
        assert_eq!(held.0.iter().map(|w| w.watch).collect::<Vec<_>>(), ['a']);
    }

    #[test]
    fn a_destroyed_surface_lets_all_of_its_commits_go_and_no_others() {
        let (first, second, other) = (Barrier::new(false), Barrier::new(false), Barrier::new(false));
        let mut held = held(&[(1, &first, 'a'), (2, &other, 'b'), (1, &second, 'c')]);
        assert_eq!(held.gone(&1), ['a', 'c']);
        assert!(first.is_signaled() && second.is_signaled() && !other.is_signaled());
        assert!(held.gone(&1).is_empty());
        assert_eq!(held.0.len(), 1);
    }

    #[test]
    fn one_program_has_only_so_many_commits_watched() {
        // surfaces 1 and 2 are one program's, 3 is another's
        let one = |s: &u32| *s < 3;
        let drawn: Vec<Barrier> = (0..MOST_HELD).map(|_| Barrier::new(false)).collect();
        let mut held = held(&drawn.iter().enumerate().map(|(i, d)| (1 + (i % 2) as u32, d, 'a')).collect::<Vec<_>>());
        assert!(held.full(one), "over all of its surfaces");
        assert!(!held.full(|s| *s == 3), "another program is not held back by it");
        held.drawn(&drawn[0]);
        assert!(!held.full(one), "a finished drawing makes room");
    }

    #[test]
    fn only_a_one_switches_it_off() {
        assert!(switched_off(Some("1".as_ref())));
        assert!(!switched_off(Some("0".as_ref())) && !switched_off(Some("".as_ref())) && !switched_off(None));
    }
}
