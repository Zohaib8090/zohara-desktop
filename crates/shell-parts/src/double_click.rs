//! The double-click time for GTK programs. The compositor writes `[mouse] double_click_ms` to a state file; this sets the
//! GNOME key `double-click` from it, as `text_size` does for the size of text. The key is reset only if this shell set it,
//! and is not touched when its schema is not installed. `text_size::watch` calls `round` once a second.

use std::cell::Cell;
use std::path::{Path, PathBuf};

use gtk4::gio;
use gtk4::prelude::*;
use shell_services::control;

const SCHEMA: &str = "org.gnome.desktop.peripherals.mouse";
const KEY: &str = "double-click";

/// What to do, given the chosen time and the one this shell last set: `Some(Some(ms))` sets the key, `Some(None)` resets
/// it, `None` leaves it alone.
fn action(now: Option<u32>, last: Option<u32>) -> Option<Option<u32>> {
    (now != last).then_some(now)
}

/// Sets or resets the key when the schema has it. A missing schema is left alone: GIO would stop the program for it.
fn write(value: Option<u32>) -> bool {
    let Some(source) = gio::SettingsSchemaSource::default() else { return false };
    let Some(schema) = source.lookup(SCHEMA, true) else { return false };
    if !schema.has_key(KEY) {
        return false;
    }
    let settings = gio::Settings::new(SCHEMA);
    let done = match value {
        Some(ms) => settings.set_int(KEY, i32::try_from(ms).unwrap_or(i32::MAX)),
        None => {
            settings.reset(KEY);
            Ok(())
        }
    };
    if let Err(e) = &done {
        eprintln!("shell: the double-click time is not set for other programs: {e}");
    }
    done.is_ok()
}

/// Where the time this shell set is noted, so that a later start of the shell can still put the key back.
fn note_path() -> Option<PathBuf> {
    let absolute = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let dir = absolute("XDG_STATE_HOME").or_else(|| absolute("HOME").map(|h| h.join(".local/state")))?;
    Some(dir.join("zohara/double-click.shell"))
}

fn noted(file: &Path) -> Option<u32> {
    std::fs::read_to_string(file).ok()?.trim().parse().ok().filter(|ms| (100..=2000).contains(ms))
}

fn note(file: &Path, held: Option<u32>) {
    let done = match held {
        Some(ms) => file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(file, format!("{ms}\n"))),
        None => std::fs::remove_file(file),
    };
    if let Err(e) = done
        && e.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("shell: the double-click time set is not noted: {e}");
    }
}

pub struct Follow {
    file: Option<PathBuf>,
    last: Cell<Option<u32>>,
}

impl Follow {
    pub fn new() -> Self {
        let file = note_path();
        let last = Cell::new(file.as_deref().and_then(noted));
        Self { file, last }
    }

    pub fn round(&self) {
        if let Some(wanted) = action(control::double_click(), self.last.get()) {
            if write(wanted) {
                self.last.set(wanted);
                if let Some(file) = &self.file {
                    note(file, wanted);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_set_once_and_reset_only_if_this_shell_set_it() {
        assert_eq!(action(Some(1200), None), Some(Some(1200)), "set");
        assert_eq!(action(Some(1200), Some(1200)), None, "unchanged");
        assert_eq!(action(Some(300), Some(1200)), Some(Some(300)));
        assert_eq!(action(None, Some(1200)), Some(None), "removed after set: reset");
        assert_eq!(action(None, None), None, "removed when never set: left alone");
    }

    #[test]
    fn the_time_set_is_noted_for_the_next_start() {
        let dir = std::env::temp_dir().join(format!("zohara-shell-double-{}", std::process::id()));
        let file = dir.join("zohara/double-click.shell");
        assert_eq!(noted(&file), None);
        note(&file, Some(700));
        assert_eq!(noted(&file), Some(700));
        note(&file, None);
        assert_eq!(noted(&file), None);
        std::fs::write(&file, "5\n").unwrap();
        assert_eq!(noted(&file), None, "not a time");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
