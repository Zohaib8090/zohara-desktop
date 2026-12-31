//! Which keyboard theme is in use. A theme is a Zohara extension without a program (repository `zohara-extensions`, `docs/KEYBOARD-THEMES.md`): a folder
//! with `extension.json` and the theme's file. The person chooses in Settings, which writes `extensions.json`; this only reads.
//!
//! Anything that is missing, damaged, too long or off gives no theme, and the keyboard has its normal look.

use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde_json::Value;
use shell_model::keyboard_theme::{self, KeyboardTheme};

/// Neither the choices nor an extension's own file is anywhere near this long.
const MOST_BYTES: u64 = 512 * 1024;
const INSTALLED: &str = "/usr/share/zohara/extensions";

/// Where the choices and the installed extensions are.
pub struct Places {
    choices: PathBuf,
    installed: PathBuf,
}

/// What tells that the choices were written again.
pub type Stamp = Option<(SystemTime, u64)>;

impl Places {
    /// None without a home folder.
    pub fn usual() -> Option<Self> {
        let absolute = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
        let config = absolute("XDG_CONFIG_HOME").or_else(|| absolute("HOME").map(|h| h.join(".config")))?;
        Some(Self::at(&config, Path::new(INSTALLED)))
    }

    pub fn at(config: &Path, installed: &Path) -> Self {
        Self { choices: config.join("zohara/extensions.json"), installed: installed.to_owned() }
    }

    pub fn stamp(&self) -> Stamp {
        let about = std::fs::metadata(&self.choices).ok()?;
        Some((about.modified().ok()?, about.len()))
    }

    /// The theme that is on, while the main switch is. Settings keeps one on at a time; with more, the first by name that is good.
    pub fn chosen(&self) -> Option<(String, KeyboardTheme)> {
        let choices: Value = serde_json::from_str(&read(&self.choices, MOST_BYTES).ok()?).ok()?;
        if choices["format"] != 1 || choices["enabled"] != true {
            return None;
        }
        let mut on: Vec<&String> =
            choices["extensions"].as_object()?.iter().filter(|(_, choice)| choice["on"] == true).map(|(id, _)| id).collect();
        on.sort();
        on.into_iter().find_map(|id| match self.theme_of(id) {
            Ok(theme) => theme.map(|theme| (id.clone(), theme)),
            Err(e) => {
                eprintln!("zohara-shell: the keyboard theme {id:?} is not used: {e}");
                None
            }
        })
    }

    /// The theme an installed extension brings; `None` for an extension that is something else, or is not there any more.
    fn theme_of(&self, id: &str) -> Result<Option<KeyboardTheme>, String> {
        if !is_name(id) {
            return Ok(None);
        }
        let folder = self.installed.join(id);
        let Ok(text) = read(&folder.join("extension.json"), MOST_BYTES) else { return Ok(None) };
        let about: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let Some(file) = about["keyboard-theme"].as_str() else { return Ok(None) };
        if about["format"] != 1 || about["id"] != *id {
            return Err("its extension.json is not for it".into());
        }
        if !is_name(file) {
            return Err(format!("{file:?} is not a file in its folder"));
        }
        let text = read(&folder.join(file), keyboard_theme::MOST_BYTES).map_err(|e| format!("{file}: {e}"))?;
        KeyboardTheme::parse(&text).map(Some).map_err(|e| format!("{file}: {e}"))
    }
}

/// Tells Settings which theme the keyboard has on (its id), or `normal`. That the file is there says that the shell that runs knows themes at all: after an
/// update the one from before runs until the person signs out.
pub fn tell(id: Option<&str>) {
    let Some(file) = crate::control::runtime_file("zohara-keyboard-theme") else { return };
    let new = file.with_extension("new");
    let written = std::fs::write(&new, format!("{}\n", id.unwrap_or("normal"))).and_then(|()| std::fs::rename(&new, &file));
    if let Err(e) = written {
        eprintln!("zohara-shell: Settings is not told which keyboard theme is on: {e}");
    }
}

/// A plain name of a file or folder: no path, nothing hidden.
fn is_name(name: &str) -> bool {
    name.len() <= 100
        && name.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// A regular file of at most `most` bytes. A pipe would keep the shell waiting.
fn read(path: &Path, most: u64) -> std::io::Result<String> {
    if !std::fs::metadata(path)?.is_file() {
        return Err(std::io::Error::other("not a file"));
    }
    let mut text = String::new();
    if File::open(path)?.take(most + 1).read_to_string(&mut text)? as u64 > most {
        return Err(std::io::Error::other("too long"));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const THEME: &str = r##"{"format":1,"dark":COLOURS,"light":COLOURS}"##;
    const COLOURS: &str = r##"{"board":"#000000","key":"#111111","letter":"#ffffff","special":"#202020","special-letter":"#ffffff",
        "pressed":"#ffffff","pressed-letter":"#000000","held":"#ffd400","held-letter":"#000000"}"##;

    struct World(PathBuf);

    impl World {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("zohara-osk-theme-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("config/zohara")).unwrap();
            Self(root)
        }

        fn places(&self) -> Places {
            Places::at(&self.0.join("config"), &self.0.join("installed"))
        }

        fn choose(&self, text: &str) -> Option<KeyboardTheme> {
            std::fs::write(self.0.join("config/zohara/extensions.json"), text).unwrap();
            self.places().chosen().map(|(_, theme)| theme)
        }

        /// Installs a theme whose keys have this gap, to tell them apart.
        fn install(&self, id: &str, gap: i32) {
            let folder = self.0.join("installed").join(id);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("extension.json"), format!(r#"{{"format":1,"id":"{id}","name":"A","keyboard-theme":"theme.json"}}"#)).unwrap();
            let theme = THEME.replace("COLOURS", COLOURS).replacen("\"dark\"", &format!("\"keys\":{{\"gap\":{gap}}},\"dark\""), 1);
            std::fs::write(folder.join("theme.json"), theme).unwrap();
        }
    }

    impl Drop for World {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const ON: &str = r#"{"format":1,"enabled":true,"extensions":{"org.example.a":{"on":true}}}"#;

    #[test]
    fn the_one_that_is_on_is_used_while_the_main_switch_is_on() {
        let w = World::new("on");
        assert_eq!(w.places().chosen(), None, "no file yet");
        assert_eq!(w.places().stamp(), None);
        w.install("org.example.a", 3);
        assert_eq!(w.choose(ON).map(|t| t.keys.gap), Some(3));
        assert_eq!(w.places().chosen().map(|(id, _)| id).as_deref(), Some("org.example.a"));
        assert!(w.places().stamp().is_some());
        assert_eq!(w.choose(&ON.replace("\"enabled\":true", "\"enabled\":false")), None);
        assert_eq!(w.choose(&ON.replace("\"on\":true", "\"on\":false")), None);
        assert_eq!(w.choose(&ON.replace("\"format\":1", "\"format\":2")), None);
        for damaged in ["", "{", "[]", "null", r#"{"format":1,"enabled":true}"#, r#"{"format":1,"enabled":true,"extensions":[1]}"#] {
            assert_eq!(w.choose(damaged), None, "{damaged}");
        }
    }

    #[test]
    fn a_bad_theme_is_passed_over() {
        let w = World::new("bad");
        w.install("org.example.a", 3);
        w.install("org.example.b", 5);
        let both = ON.replace("}}}", "},\"org.example.b\":{\"on\":true}}}");
        assert_eq!(w.choose(&both).map(|t| t.keys.gap), Some(3));
        let theme = w.0.join("installed/org.example.a/theme.json");
        for bad in ["", "{}", "{\"format\":1}", &"x".repeat(100_000)] {
            std::fs::write(&theme, bad).unwrap();
            assert_eq!(w.choose(ON), None, "the normal look");
            assert_eq!(w.choose(&both).map(|t| t.keys.gap), Some(5), "the next good one");
        }
        std::fs::remove_file(&theme).unwrap();
        assert_eq!(w.choose(ON), None);
        std::fs::create_dir(&theme).unwrap();
        assert_eq!(w.choose(ON), None);
    }

    #[test]
    fn nothing_outside_the_folder_is_read() {
        let w = World::new("outside");
        w.install("org.example.a", 3);
        std::fs::rename(w.0.join("installed/org.example.a"), w.0.join("elsewhere")).unwrap();
        std::fs::create_dir_all(w.0.join("installed")).unwrap();
        assert_eq!(w.choose(&ON.replace("org.example.a", "../elsewhere")), None);
        w.install("org.example.a", 3);
        let about = w.0.join("installed/org.example.a/extension.json");
        let good = std::fs::read_to_string(&about).unwrap();
        for (from, to) in [("\"theme.json\"", "\"../../elsewhere/theme.json\""), ("org.example.a", "org.example.b"), ("\"keyboard-theme\"", "\"run\"")] {
            std::fs::write(&about, good.replace(from, to)).unwrap();
            assert_eq!(w.choose(ON), None, "{to}");
        }
    }
}
