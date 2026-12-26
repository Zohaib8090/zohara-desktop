//! The keyboard's light goes out with the screens (or sooner, when set) and comes back on the first key.

use std::path::{Path, PathBuf};

use crate::state::State;

/// The light put out, to be put back: its folder and its raw level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Put {
    dir: PathBuf,
    level: u32,
}

/// Whether the light is to be out. `after` is `keyboard_light_off_after` (0: only with the screens), `hands_off` the time
/// since the last key, movement or touch: a video that keeps the screens on does not count.
pub fn wanted_off(screens_off: bool, hands_off: u64, after: u64) -> bool {
    screens_off || (after > 0 && hands_off >= after)
}

/// The first keyboard light, and whether it is the real one. `ZOHARA_LEDS_DIR` names a stand-in for tests.
fn light() -> Option<(PathBuf, bool)> {
    let stand_in = std::env::var_os("ZOHARA_LEDS_DIR");
    let real = stand_in.is_none();
    let root = stand_in.map_or_else(|| PathBuf::from("/sys/class/leds"), PathBuf::from);
    Some((light_in(&root)?, real))
}

fn light_in(root: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.contains("kbd_backlight") || n.contains("kbdlight")))
        .collect();
    found.sort();
    found.into_iter().next()
}

fn level(dir: &Path) -> Option<u32> {
    std::fs::read_to_string(dir.join("brightness")).ok()?.trim().parse().ok()
}

impl State {
    /// Called every second: the light out or back as `wanted_off` says.
    pub fn sync_kbd_light(&mut self) {
        if !self.on_real_screen() || !self.console_in_front() {
            return;
        }
        let after = self.config.power.keyboard_light_off_after;
        if !wanted_off(self.idle.screens_off, self.idle.last_hand.elapsed().as_secs(), after) {
            self.kbd_light_back();
            return;
        }
        if self.idle.kbd_put.is_some() {
            return;
        }
        let Some((dir, real)) = light() else { return };
        let Some(now) = level(&dir).filter(|l| *l > 0) else { return };
        self.set_kbd_light(&dir, real, 0);
        self.idle.kbd_put = Some(Put { dir, level: now });
    }

    /// Puts back a light this put out, unless someone else has changed it since.
    pub fn kbd_light_back(&mut self) {
        let Some(put) = self.idle.kbd_put.take() else { return };
        if level(&put.dir) == Some(0) {
            let real = std::env::var_os("ZOHARA_LEDS_DIR").is_none();
            self.set_kbd_light(&put.dir, real, put.level);
        }
    }

    /// The real light is written by `logind` for the person signed in, on a thread of its own.
    fn set_kbd_light(&self, dir: &Path, real: bool, to: u32) {
        if !real {
            if let Err(e) = std::fs::write(dir.join("brightness"), to.to_string()) {
                eprintln!("zohara-session: the keyboard light could not be set: {e}");
            }
            return;
        }
        let (Some(connection), Some(name)) = (self.sleep.connection(), dir.file_name().and_then(|n| n.to_str())) else { return };
        let name = name.to_owned();
        std::thread::spawn(move || {
            let asked = connection.call_method(
                Some("org.freedesktop.login1"),
                "/org/freedesktop/login1/session/auto",
                Some("org.freedesktop.login1.Session"),
                "SetBrightness",
                &("leds", name.as_str(), to),
            );
            if let Err(e) = asked {
                eprintln!("zohara-session: the keyboard light could not be set: {e}");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn out_with_the_screens_or_after_its_own_time() {
        assert!(wanted_off(true, 0, 0));
        assert!(!wanted_off(false, 100_000, 0), "0: only with the screens");
        assert!(!wanted_off(false, 4, 5));
        assert!(wanted_off(false, 5, 5));
        assert!(wanted_off(true, 0, 5));
    }

    #[test]
    fn only_a_keyboard_light_is_picked() {
        let root = std::env::temp_dir().join(format!("zohara-leds-{}", std::process::id()));
        for name in ["input3::capslock", "platform::mute", "tpacpi::kbd_backlight"] {
            std::fs::create_dir_all(root.join(name)).unwrap();
        }
        assert_eq!(light_in(&root), Some(root.join("tpacpi::kbd_backlight")));
        std::fs::write(root.join("tpacpi::kbd_backlight/brightness"), "2\n").unwrap();
        assert_eq!(level(&root.join("tpacpi::kbd_backlight")), Some(2));
        std::fs::write(root.join("tpacpi::kbd_backlight/brightness"), "junk").unwrap();
        assert_eq!(level(&root.join("tpacpi::kbd_backlight")), None);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(light_in(&root), None);
    }
}
