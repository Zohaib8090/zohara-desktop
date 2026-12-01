//! Preset persistence, transactional apply, and undo journal.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use shell_adapter::DesktopSettings;
use shell_model::preset::{Preset, TilingMode, WindowButtonsSide};
use shell_model::{DesktopValues, RestoreToken};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    Validation(String),
    Io(String),
    ApplyFailed(String),
    NothingToUndo,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Validation(msg) => write!(f, "validation error: {msg}"),
            Self::Io(msg) => write!(f, "i/o error: {msg}"),
            Self::ApplyFailed(msg) => write!(f, "apply failed: {msg}"),
            Self::NothingToUndo => write!(f, "nothing to undo"),
        }
    }
}

impl std::error::Error for StoreError {}

#[derive(Debug, Clone)]
struct UndoEntry {
    previous_preset: Option<Preset>,
    settings_token: Option<RestoreToken>,
}

/// Manages active preset (`desktop.toml`), saving custom presets, and transactional apply/undo.
pub struct PresetStore {
    config_dir: PathBuf,
    undo_stack: Vec<UndoEntry>,
}

impl PresetStore {
    pub fn new(config_dir: impl Into<PathBuf>) -> Self {
        Self {
            config_dir: config_dir.into(),
            undo_stack: Vec::new(),
        }
    }

    pub fn active_path(&self) -> PathBuf {
        self.config_dir.join("desktop.toml")
    }

    /// Loads and validates the currently active preset from `desktop.toml`, if present.
    pub fn load_active(&self) -> Result<Option<Preset>, StoreError> {
        let path = self.active_path();
        if !path.exists() {
            return Ok(None);
        }
        let text = fs::read_to_string(&path).map_err(|e| StoreError::Io(e.to_string()))?;
        let preset = crate::parse(&text).map_err(|e| StoreError::Validation(e.0))?;
        Ok(Some(preset))
    }

    /// Validates and saves a preset to `<target_dir>/<id>/preset.toml`.
    pub fn save_preset(&self, preset: &Preset, target_dir: &Path) -> Result<PathBuf, StoreError> {
        crate::validate(preset).map_err(|e| StoreError::Validation(e.0))?;
        let preset_dir = target_dir.join(&preset.meta.id);
        fs::create_dir_all(&preset_dir).map_err(|e| StoreError::Io(e.to_string()))?;
        let out_path = preset_dir.join("preset.toml");
        write_toml_atomic(&out_path, preset)?;
        Ok(out_path)
    }

    /// Transactionally applies `next` to `DesktopSettings`, `desktop.toml`, and the shell callback.
    /// If any step fails, previous settings and `desktop.toml` are restored.
    pub fn apply<F>(
        &mut self,
        next: &Preset,
        settings: &dyn DesktopSettings,
        apply_shell: F,
    ) -> Result<(), StoreError>
    where
        F: FnOnce(&Preset) -> Result<(), String>,
    {
        crate::validate(next).map_err(|e| StoreError::Validation(e.0))?;

        let prev_preset = self.load_active()?;
        let wanted = desktop_values_from_preset(next);
        let token = settings
            .apply(&wanted)
            .map_err(|e| StoreError::ApplyFailed(e.to_string()))?;

        if let Err(err) = write_toml_atomic(&self.active_path(), next) {
            let _ = settings.restore(&token);
            return Err(err);
        }

        if let Err(shell_err) = apply_shell(next) {
            let _ = self.restore_active_file(prev_preset.as_ref());
            let _ = settings.restore(&token);
            return Err(StoreError::ApplyFailed(shell_err));
        }

        self.undo_stack.push(UndoEntry {
            previous_preset: prev_preset,
            settings_token: Some(token),
        });
        Ok(())
    }

    /// Undoes the last `apply`, restoring both `DesktopSettings` and `desktop.toml`.
    pub fn undo<F>(
        &mut self,
        settings: &dyn DesktopSettings,
        apply_shell: F,
    ) -> Result<Option<Preset>, StoreError>
    where
        F: FnOnce(&Preset) -> Result<(), String>,
    {
        let entry = self.undo_stack.pop().ok_or(StoreError::NothingToUndo)?;

        if let Some(ref token) = entry.settings_token {
            settings
                .restore(token)
                .map_err(|e| StoreError::ApplyFailed(e.to_string()))?;
        }

        self.restore_active_file(entry.previous_preset.as_ref())?;
        if let Some(ref prev) = entry.previous_preset {
            apply_shell(prev).map_err(StoreError::ApplyFailed)?;
        }

        Ok(entry.previous_preset)
    }

    fn restore_active_file(&self, prev: Option<&Preset>) -> Result<(), StoreError> {
        let path = self.active_path();
        match prev {
            Some(p) => write_toml_atomic(&path, p),
            None => {
                if path.exists() {
                    fs::remove_file(&path).map_err(|e| StoreError::Io(e.to_string()))?;
                }
                Ok(())
            }
        }
    }
}

fn write_toml_atomic(path: &Path, preset: &Preset) -> Result<(), StoreError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| StoreError::Io(e.to_string()))?;
    }
    let text = toml::to_string_pretty(preset).map_err(|e| StoreError::Io(e.to_string()))?;
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, text).map_err(|e| StoreError::Io(e.to_string()))?;
    fs::rename(&tmp, path).map_err(|e| StoreError::Io(e.to_string()))?;
    Ok(())
}

fn desktop_values_from_preset(preset: &Preset) -> DesktopValues {
    let buttons = match preset.windows.buttons {
        WindowButtonsSide::Left => "left",
        WindowButtonsSide::Right => "right",
    };
    let tiling = match preset.windows.tiling {
        TilingMode::Off => "off",
        TilingMode::Tiling => "tiling",
    };
    DesktopValues {
        entries: vec![
            ("windows.buttons".into(), buttons.into()),
            (
                "windows.corner_radius".into(),
                preset.windows.corner_radius.to_string(),
            ),
            ("look.accent".into(), preset.look.accent.clone()),
            ("tiling.mode".into(), tiling.into()),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shell_adapter::fakes::FakeDesktopSettings;
    use std::collections::BTreeMap;

    fn sample_preset(id: &str, accent: &str, buttons: WindowButtonsSide) -> Preset {
        let mut p = crate::parse(
            r##"
schema = 1
[meta]
id = "base"
name = "Base"
author = "Zohara"
description = "Base preset"

[look]
mode = "dark"
accent = "#4c8dff"
icons = "Fluent-dark"
motion = 1.0
[look.font]
family = "Inter"
size = 10
[look.glass]
opacity = 0.58
blur = true
radius = 14

[windows]
buttons = "right"
button_style = "round"
corner_radius = 10
open_animation = "scale"
minimize_animation = "squash"
tiling = "off"
gap = 8

[launcher]
style = "grid-with-folders"
width = 720
recommended = true
"##,
        )
        .unwrap();
        p.meta.id = id.into();
        p.look.accent = accent.into();
        p.windows.buttons = buttons;
        p
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zohara-p2-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn p2_save_apply_and_undo_restores_identical_model() {
        let dir = temp_dir("apply-undo");
        let mut store = PresetStore::new(dir.join("cfg"));

        let mut initial_map = BTreeMap::new();
        initial_map.insert("windows.buttons".into(), "right".into());
        initial_map.insert("windows.corner_radius".into(), "10".into());
        initial_map.insert("look.accent".into(), "#4c8dff".into());
        initial_map.insert("tiling.mode".into(), "off".into());

        let settings = FakeDesktopSettings::new(
            vec![
                "windows.buttons".into(),
                "windows.corner_radius".into(),
                "look.accent".into(),
                "tiling.mode".into(),
            ],
            initial_map,
        );

        let p1 = sample_preset("first", "#4c8dff", WindowButtonsSide::Right);
        let saved_path = store.save_preset(&p1, &dir.join("saved")).unwrap();
        assert!(saved_path.exists());

        store.apply(&p1, &settings, |_| Ok(())).unwrap();
        assert_eq!(store.load_active().unwrap().as_ref(), Some(&p1));

        let p2 = sample_preset("second", "#ff5500", WindowButtonsSide::Left);
        store.apply(&p2, &settings, |_| Ok(())).unwrap();
        assert_eq!(store.load_active().unwrap().as_ref(), Some(&p2));
        assert_eq!(settings.current().get("windows.buttons").unwrap(), "left");

        let restored = store.undo(&settings, |_| Ok(())).unwrap();
        assert_eq!(restored.as_ref(), Some(&p1));
        assert_eq!(store.load_active().unwrap().as_ref(), Some(&p1));
        assert_eq!(settings.current().get("windows.buttons").unwrap(), "right");
        assert_eq!(settings.current().get("look.accent").unwrap(), "#4c8dff");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn p2_halfway_failure_restores_original_state() {
        let dir = temp_dir("halfway-fail");
        let mut store = PresetStore::new(dir.join("cfg"));

        let mut initial_map = BTreeMap::new();
        initial_map.insert("windows.buttons".into(), "right".into());
        initial_map.insert("windows.corner_radius".into(), "10".into());
        initial_map.insert("look.accent".into(), "#4c8dff".into());
        initial_map.insert("tiling.mode".into(), "off".into());

        let settings = FakeDesktopSettings::new(
            vec![
                "windows.buttons".into(),
                "windows.corner_radius".into(),
                "look.accent".into(),
                "tiling.mode".into(),
            ],
            initial_map,
        );

        let p1 = sample_preset("first", "#4c8dff", WindowButtonsSide::Right);
        store.apply(&p1, &settings, |_| Ok(())).unwrap();
        let before_settings = settings.current();

        // Simulate failure halfway through applying p2 (shell reload fails after DesktopSettings + file write)
        let p2 = sample_preset("broken", "#ff0000", WindowButtonsSide::Left);
        let res = store.apply(&p2, &settings, |_| {
            Err("simulated shell reload failure".into())
        });
        assert!(res.is_err());

        // Both active preset and DesktopSettings must be restored to p1
        assert_eq!(store.load_active().unwrap().as_ref(), Some(&p1));
        assert_eq!(settings.current(), before_settings);

        let _ = fs::remove_dir_all(&dir);
    }
}
