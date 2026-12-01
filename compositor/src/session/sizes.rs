//! The sizes of the parts the compositor draws itself, from the active preset (`~/.config/zohara/desktop.toml`, its
//! `[ui]` tables; the `ui-sizes` crate lists them). The shell reads the same file for its bars and menu. A change
//! applies within a second; a bad one is reported and the sizes in use stay.

use std::{path::PathBuf, time::SystemTime};

use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use ui_sizes::UiSizes;

use crate::state::State;

/// As large as a preset may be.
const MOST_BYTES: u64 = 512 * 1024;

/// What the compositor takes from the preset: the sizes, and how window frames look.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Look {
    pub sizes: UiSizes,
    /// Window buttons at the left of the title bar (`windows.buttons = "left"`).
    pub buttons_left: bool,
    /// The light look (`look.mode = "light"`).
    pub light: bool,
}

/// Watches the preset file.
pub struct Source {
    path: Option<PathBuf>,
    seen: Option<(SystemTime, u64)>,
}

impl Source {
    pub fn new() -> Self {
        let dir = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
        // "never looked" differs from "no file", so the first look always reports
        Self { path: dir.map(|d| d.join("zohara/desktop.toml")), seen: Some((SystemTime::UNIX_EPOCH, u64::MAX)) }
    }

    /// The look when the file changed since the last time: `Ok(None)` when nothing changed.
    pub fn changed(&mut self) -> Result<Option<Look>, String> {
        let Some(path) = &self.path else { return Ok(None) };
        let now = std::fs::metadata(path)
            .ok()
            .filter(std::fs::Metadata::is_file)
            .map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()));
        if now == self.seen {
            return Ok(None);
        }
        self.seen = now;
        let Some((_, length)) = now else {
            // removed, or never there: every part keeps its own size
            return Ok(Some(Look::default()));
        };
        if length > MOST_BYTES {
            return Err(format!("{} is too big to be a preset", path.display()));
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        from_text(&text).map(Some).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// Only a few entries are ours; the rest of the preset is the shell's business.
fn from_text(text: &str) -> Result<Look, String> {
    let mut preset: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
    let says = |preset: &toml::Table, table: &str, key: &str, value: &str| {
        preset.get(table).and_then(|t| t.get(key)).and_then(toml::Value::as_str) == Some(value)
    };
    let buttons_left = says(&preset, "windows", "buttons", "left");
    let light = says(&preset, "look", "mode", "light");
    let sizes: UiSizes = match preset.remove("ui") {
        Some(ui) => ui.try_into().map_err(|e: toml::de::Error| e.to_string())?,
        None => UiSizes::default(),
    };
    sizes.validate().map_err(|e| e.to_string())?;
    Ok(Look { sizes, buttons_left, light })
}

impl State {
    pub fn watch_sizes(&mut self) {
        self.read_sizes();
        let every = std::time::Duration::from_secs(1);
        let added = self.handle.insert_source(Timer::from_duration(every), move |_, _, state| {
            state.read_sizes();
            TimeoutAction::ToDuration(every)
        });
        if let Err(e) = added {
            eprintln!("zohara-session: changes to the sizes will not be noticed: {e}");
        }
    }

    fn read_sizes(&mut self) {
        match self.sizes_source.changed() {
            Ok(Some(look)) => {
                self.cursors.borrow_mut().set_size(look.sizes.cursor.size);
                // frames of another size leave windows another room
                if self.frames.set_look(&look) {
                    self.refit();
                }
            }
            Ok(None) => {}
            Err(e) => eprintln!("zohara-session: sizes not used, the old ones stay. {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_ui_tables_are_read_and_a_wrong_size_is_refused() {
        let text = "schema = 1\n[look]\nanything = true\n[ui.cursor]\nsize = 48\n";
        assert_eq!(from_text(text).unwrap().sizes.cursor.size, Some(48));
        assert_eq!(from_text("schema = 1\n").unwrap(), Look::default());
        let look = from_text("[look]\nmode = \"light\"\n[windows]\nbuttons = \"left\"\n[ui.titlebar]\nheight = 40\n").unwrap();
        assert!(look.light && look.buttons_left && look.sizes.titlebar.height == Some(40));
        assert!(from_text("[ui.cursor]\nsize = 4000\n").unwrap_err().contains("ui.cursor.size"));
        assert!(from_text("[ui.curser]\nsize = 24\n").is_err());
    }
}
