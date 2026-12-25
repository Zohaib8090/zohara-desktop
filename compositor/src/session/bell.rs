//! A program's system bell (`xdg-system-bell-v1`): a short sound from the sound theme, or a flash of the title bar of
//! the window that rang, as `[sounds] bell` says. At most three rings in a second; the rest are dropped, not queued.
//! Nothing happens while the screen is locked.

use std::{
    collections::VecDeque,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use smithay::{
    desktop::Window,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland::xdg_system_bell::XdgSystemBellHandler,
};

use crate::{config::Bell, state::State};

/// Rings let through in one second.
const MOST_RINGS: usize = 3;
const WITHIN: Duration = Duration::from_secs(1);
/// How long a title bar stays flashed.
pub const FLASH: Duration = Duration::from_millis(300);
/// How long the ring round a dialog that has its own title bar stays (`pulse_dialog`), fading out.
pub const PULSE: Duration = Duration::from_millis(400);
/// The sound in the freedesktop sound theme, and where its file is.
const SOUND_NAME: &str = "bell-window-system";
const SOUND_FILE: &str = "/usr/share/sounds/freedesktop/stereo/bell-window-system.oga";

/// The rings let through lately, so that a program ringing in a loop makes a few sounds and no more.
#[derive(Debug, Default)]
pub struct Limit {
    recent: VecDeque<Instant>,
}

impl Limit {
    /// Whether a ring at `now` is let through.
    pub fn allow(&mut self, now: Instant) -> bool {
        while self.recent.front().is_some_and(|t| now.saturating_duration_since(*t) >= WITHIN) {
            self.recent.pop_front();
        }
        if self.recent.len() >= MOST_RINGS {
            return false;
        }
        self.recent.push_back(now);
        true
    }
}

/// The programs that may play the bell, best first. Each is started with fixed arguments: nothing a program sent is
/// put on the command line.
pub fn sound_programs() -> [(&'static str, Vec<&'static str>); 3] {
    [("canberra-gtk-play", vec!["--id", SOUND_NAME]), ("paplay", vec![SOUND_FILE]), ("pw-play", vec![SOUND_FILE])]
}

/// How strong a fade is `elapsed` into its `length`: full at the start, none from the end on.
pub fn fade_strength(elapsed: Duration, length: Duration) -> Option<f32> {
    if elapsed >= length || length.is_zero() {
        return None;
    }
    Some(1.0 - elapsed.as_secs_f32() / length.as_secs_f32())
}

/// The bell's state: the rings let through and the window whose title bar is flashed. Also the ring round a dialog
/// that draws its own title bar, with its own limit.
#[derive(Debug, Default)]
pub struct BellState {
    limit: Limit,
    flashing: Option<(Window, Instant)>,
    pulse_limit: Limit,
    pulse: Option<(Window, Instant)>,
}

impl BellState {
    /// Whether this window's title bar is flashed at `now`.
    pub fn flashing(&self, window: &Window, now: Instant) -> bool {
        self.flashing.as_ref().is_some_and(|(w, since)| w == window && now.saturating_duration_since(*since) < FLASH)
    }

    /// How strong the ring round this window is at `now`, if it is being drawn.
    pub fn pulsing(&self, window: &Window, now: Instant) -> Option<f32> {
        let (w, since) = self.pulse.as_ref()?;
        if w != window {
            return None;
        }
        fade_strength(now.saturating_duration_since(*since), PULSE)
    }
}

/// Starts the first program that is installed. Its child is kept, so it is reaped like any other.
fn play(children: &mut Vec<std::process::Child>) {
    for (program, args) in sound_programs() {
        let started = Command::new(program).args(&args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        match started {
            Ok(child) => {
                children.push(child);
                return;
            }
            // not installed: the next one is tried
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                eprintln!("zohara-session: could not play the bell: {e}");
                return;
            }
        }
    }
}

impl XdgSystemBellHandler for State {
    fn ring(&mut self, surface: Option<WlSurface>) {
        if self.lock.locked {
            return;
        }
        let now = Instant::now();
        match self.config.sounds.bell {
            Bell::Off => {}
            Bell::Sound => {
                if self.bell.limit.allow(now) {
                    play(&mut self.children);
                }
            }
            Bell::Flash => self.flash_for(surface, now),
        }
    }
}

impl State {
    /// Flashes the title bar of the window that rang, or of the window with the keyboard when the ring came from no
    /// window. A screen with nothing new is looked at again every few milliseconds, so the bar changes and goes back.
    fn flash_for(&mut self, surface: Option<WlSurface>, now: Instant) {
        let window = match surface {
            Some(s) => self.window_of(&crate::protocols::root_of(&s)),
            None => self.focused_window(),
        };
        if let Some(window) = window {
            self.bell.flashing = Some((window, now));
        }
    }

    /// Whether this window's title bar is flashed now.
    pub fn bell_flashing(&self, window: &Window) -> bool {
        self.bell.flashing(window, Instant::now())
    }

    /// Flashes a window's title bar for a moment, as a ring does (a modal dialog that is asked for by its parent).
    pub fn flash_title(&mut self, window: &Window) {
        self.bell.flashing = Some((window.clone(), Instant::now()));
    }

    /// Rings a modal dialog that draws its own title bar (a GTK one), which a flash cannot show: a short fading ring is
    /// drawn round it. Nothing with animations off, nothing while locked, and at most three in a second.
    pub fn pulse_dialog(&mut self, window: &Window) {
        if self.lock.locked || !self.animations_on() {
            return;
        }
        let now = Instant::now();
        if self.bell.pulse_limit.allow(now) {
            self.bell.pulse = Some((window.clone(), now));
        }
    }

    /// The strength of the ring round this window now, if one is drawn.
    pub fn pulse_of(&self, window: &Window) -> Option<f32> {
        self.bell.pulsing(window, Instant::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_most_three_rings_in_a_second_are_let_through() {
        let mut limit = Limit::default();
        let t0 = Instant::now();
        assert!(limit.allow(t0));
        assert!(limit.allow(t0 + Duration::from_millis(100)));
        assert!(limit.allow(t0 + Duration::from_millis(200)));
        assert!(!limit.allow(t0 + Duration::from_millis(300)));
        assert!(!limit.allow(t0 + Duration::from_millis(999)));
        // the first one is a second old now, so one more is let through
        assert!(limit.allow(t0 + Duration::from_secs(1)));
        assert!(!limit.allow(t0 + Duration::from_secs(1)));
    }

    #[test]
    fn a_fade_is_full_at_the_start_and_gone_at_the_end() {
        let length = Duration::from_millis(400);
        assert_eq!(fade_strength(Duration::ZERO, length), Some(1.0));
        assert_eq!(fade_strength(Duration::from_millis(200), length), Some(0.5));
        assert_eq!(fade_strength(Duration::from_millis(400), length), None);
        assert_eq!(fade_strength(Duration::from_millis(1), Duration::ZERO), None);
    }

    #[test]
    fn the_sound_is_a_fixed_name_or_file_never_from_the_program() {
        for (program, args) in sound_programs() {
            assert!(!program.contains('/') && !program.is_empty());
            for a in args {
                assert!(a.starts_with('/') || a.starts_with("--") || a == SOUND_NAME, "{a}");
            }
        }
        assert!(SOUND_FILE.starts_with('/'));
    }
}
