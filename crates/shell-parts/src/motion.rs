//! Reduced motion for other programs. While the desktop's animations are off (`[appearance] animations`, the
//! Accessibility page), this sets the GNOME key `enable-animations` to false, which GTK reads for every program, the
//! shell included. It is put back only if this shell set it. The key is not touched when its schema is not installed.
//! It has no timer of its own: [`crate::text_size::watch`] looks for both.

use std::path::{Path, PathBuf};

use gtk4::gio;
use gtk4::prelude::*;
use shell_services::control;

const SCHEMA: &str = "org.gnome.desktop.interface";
const KEY: &str = "enable-animations";

/// What to do, given what the compositor says about animations (`None`: it says nothing), whether this shell has the
/// key switched off, and what the key holds: the value to write and whether it is this shell's afterwards, or `None`.
pub fn action(now: Option<bool>, ours: bool, key: bool) -> Option<(bool, bool)> {
    match now {
        Some(false) => key.then_some((false, true)),
        Some(true) | None => ours.then_some((true, false)),
    }
}

/// The key's settings, when its schema has it and it may be written. A missing schema is left alone: GIO would stop the
/// program for it.
fn settings() -> Option<gio::Settings> {
    let schema = gio::SettingsSchemaSource::default()?.lookup(SCHEMA, true)?;
    schema.has_key(KEY).then(|| gio::Settings::new(SCHEMA)).filter(|s| s.is_writable(KEY))
}

/// Where it is noted that a shell switched the key off, so that a later start of the shell can still put it back.
fn note_path() -> Option<PathBuf> {
    let absolute = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let dir = absolute("XDG_STATE_HOME").or_else(|| absolute("HOME").map(|h| h.join(".local/state")))?;
    Some(dir.join("zohara/motion.shell"))
}

/// Writes the note, or takes it away.
fn note(file: &Path, ours: bool) {
    let done = if ours {
        file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(file, "off\n"))
    } else {
        std::fs::remove_file(file)
    };
    if let Err(e) = done
        && e.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("shell: the animations setting is not noted: {e}");
    }
}

/// One look at the compositor's choice, to be called now and then.
pub fn ticker() -> impl FnMut() {
    let file = note_path();
    let mut ours = file.as_deref().is_some_and(Path::exists);
    let settings = settings();
    move || {
        let Some(settings) = &settings else { return };
        let Some((value, now_ours)) = action(control::access().map(|a| a.animations), ours, settings.boolean(KEY)) else { return };
        match settings.set_boolean(KEY, value) {
            Ok(()) => {
                ours = now_ours;
                if let Some(file) = &file {
                    note(file, now_ours);
                }
            }
            Err(e) => eprintln!("shell: animations are not switched for other programs: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_switched_off_with_the_animations_and_put_back_only_by_this_shell() {
        assert_eq!(action(Some(false), false, true), Some((false, true)), "off: set and noted");
        assert_eq!(action(Some(false), false, false), None, "off already, by someone else: not ours");
        assert_eq!(action(Some(false), true, false), None, "set once");
        assert_eq!(action(Some(false), true, true), Some((false, true)), "turned on behind our back while off");
        assert_eq!(action(Some(true), true, false), Some((true, false)), "on again: put back");
        assert_eq!(action(Some(true), false, false), None, "not ours to turn on");
        assert_eq!(action(None, true, false), Some((true, false)), "no compositor says so");
        assert_eq!(action(None, false, false), None);
    }

    #[test]
    fn the_note_is_written_and_taken_away() {
        let dir = std::env::temp_dir().join(format!("zohara-shell-motion-{}", std::process::id()));
        let file = dir.join("zohara/motion.shell");
        note(&file, true);
        assert!(file.exists());
        note(&file, false);
        assert!(!file.exists());
        note(&file, false);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
