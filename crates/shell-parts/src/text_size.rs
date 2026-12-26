//! The text size for GTK programs. The compositor keeps the size of all text (`[appearance] text_scale`, or the slider in
//! quick settings) and writes it to a state file; this sets the GNOME key `text-scaling-factor` from it, which GTK reads
//! for every program, the shell included. It is set only when a person chose a size. When the choice goes, the key goes
//! back to 1, but only if this shell set it. The key is not touched when its schema is not installed.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use shell_services::control::{self, TextSize};

const SCHEMA: &str = "org.gnome.desktop.interface";
const KEY: &str = "text-scaling-factor";
/// How often the state file is read.
const EVERY: Duration = Duration::from_secs(1);

/// What to do with the key, given the state file and the size this shell last set (`None`: none): the size to set and
/// what this shell now holds, or `None` for nothing to do. A chosen size is set once; when the choice goes, the key goes
/// back to 1, but only if this shell had set it.
pub fn action(now: Option<TextSize>, last: Option<f64>) -> Option<(f64, Option<f64>)> {
    match now {
        Some(TextSize { factor, set: true }) if last != Some(factor) => Some((factor, Some(factor))),
        Some(TextSize { set: true, .. }) => None,
        _ => last.map(|_| (1.0, None)),
    }
}

/// Sets the key when the schema has it. A missing schema is left alone: GIO would stop the program for it.
fn write(value: f64) -> bool {
    let Some(source) = gio::SettingsSchemaSource::default() else { return false };
    let Some(schema) = source.lookup(SCHEMA, true) else { return false };
    if !schema.has_key(KEY) {
        return false;
    }
    let settings = gio::Settings::new(SCHEMA);
    match settings.set_double(KEY, value) {
        Ok(()) => true,
        Err(e) => {
            eprintln!("shell: the text size is not set for other programs: {e}");
            false
        }
    }
}

/// Where the size this shell set is noted, so that a later start of the shell can still put the key back.
fn note_path() -> Option<PathBuf> {
    let absolute = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let dir = absolute("XDG_STATE_HOME").or_else(|| absolute("HOME").map(|h| h.join(".local/state")))?;
    Some(dir.join("zohara/text-size.shell"))
}

/// The size noted as set by a shell, if the note reads as one.
fn noted(file: &Path) -> Option<f64> {
    let text = std::fs::read_to_string(file).ok()?;
    text.trim().parse().ok().filter(|f| (0.8..=2.0).contains(f))
}

/// Notes the size this shell holds; `None` takes the note away.
fn note(file: &Path, held: Option<f64>) {
    let done = match held {
        Some(value) => file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(file, format!("{value}\n"))),
        None => std::fs::remove_file(file),
    };
    if let Err(e) = done
        && e.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("shell: the text size set is not noted: {e}");
    }
}

/// Watches the compositor's state file, once a second, and sets the key when the size changes. The same timer looks for
/// reduced motion ([`crate::motion`]).
pub fn watch() {
    // the size a shell last set, if one did and has not put it back
    let file = note_path();
    let last: Cell<Option<f64>> = Cell::new(file.as_deref().and_then(noted));
    let mut motion = crate::motion::ticker();
    // the double-click time goes the same way, on the same beat
    let double_click = crate::double_click::Follow::new();
    glib::timeout_add_local(EVERY, move || {
        motion();
        double_click.round();
        if let Some((value, now_held)) = action(control::text_size(), last.get()) {
            if write(value) {
                last.set(now_held);
                if let Some(file) = &file {
                    note(file, now_held);
                }
            }
        }
        glib::ControlFlow::Continue
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_set_is_noted_for_the_next_start_and_taken_away() {
        let dir = std::env::temp_dir().join(format!("zohara-shell-text-{}", std::process::id()));
        let file = dir.join("zohara/text-size.shell");
        assert_eq!(noted(&file), None);
        note(&file, Some(1.25));
        assert_eq!(noted(&file), Some(1.25));
        note(&file, None);
        assert_eq!(noted(&file), None);
        std::fs::write(&file, "99\n").unwrap();
        assert_eq!(noted(&file), None, "not a size");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_key_follows_a_chosen_size_and_is_put_back_only_by_this_shell() {
        let set = |factor| Some(TextSize { factor, set: true });
        let usual = Some(TextSize { factor: 1.0, set: false });
        assert_eq!(action(set(1.25), None), Some((1.25, Some(1.25))), "a chosen size is set");
        assert_eq!(action(set(1.25), Some(1.25)), None, "set once, not again each second");
        assert_eq!(action(set(1.5), Some(1.25)), Some((1.5, Some(1.5))), "a new size is set");
        assert_eq!(action(usual, None), None, "nobody chose a size: the key is left alone");
        assert_eq!(action(usual, Some(1.25)), Some((1.0, None)), "the choice went: back to the usual");
        assert_eq!(action(None, None), None, "no compositor says so");
        assert_eq!(action(None, Some(1.25)), Some((1.0, None)));
    }
}
