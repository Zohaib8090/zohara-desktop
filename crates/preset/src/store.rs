//! Preset persistence, transactional apply, and undo journal.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use shell_adapter::DesktopSettings;
use shell_model::preset::{Preset, TilingMode, WindowButtonsSide};
use shell_model::{DesktopValues, RestoreToken};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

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

#[derive(Debug, Clone, Serialize, Deserialize)]
struct UndoEntry {
    previous_preset: Option<Preset>,
    settings_token: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct UndoJournal {
    #[serde(default)]
    entries: Vec<UndoEntry>,
}

/// Manages active preset (`desktop.toml`), saving custom presets, and transactional apply/undo.
pub struct PresetStore {
    config_dir: PathBuf,
    undo_stack: Vec<UndoEntry>,
}

impl PresetStore {
    pub fn new(config_dir: impl Into<PathBuf>) -> Self {
        let config_dir = config_dir.into();
        let undo_stack = load_journal(&journal_path(&config_dir)).unwrap_or_default();
        Self {
            config_dir,
            undo_stack,
        }
    }

    pub fn active_path(&self) -> PathBuf {
        self.config_dir.join("desktop.toml")
    }

    pub fn history_path(&self) -> PathBuf {
        journal_path(&self.config_dir)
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
        let mut next_stack = load_journal(&self.history_path())?;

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

        next_stack.push(UndoEntry {
            previous_preset: prev_preset.clone(),
            settings_token: Some(token.0.clone()),
        });
        if let Err(err) = save_journal(&self.history_path(), &next_stack) {
            let _ = self.restore_active_file(prev_preset.as_ref());
            let _ = settings.restore(&token);
            return Err(err);
        }
        self.undo_stack = next_stack;
        Ok(())
    }

    /// Undoes the last `apply`, restoring `DesktopSettings`, `desktop.toml`, and shell bars.
    /// Passes `None` to `apply_shell` when undoing the first apply so the shell removes its bars.
    /// Removes the undo entry from disk only after every step succeeds, rolling back on failure.
    pub fn undo<F>(
        &mut self,
        settings: &dyn DesktopSettings,
        apply_shell: F,
    ) -> Result<Option<Preset>, StoreError>
    where
        F: FnOnce(Option<&Preset>) -> Result<(), String>,
    {
        self.undo_stack = load_journal(&self.history_path())?;
        let entry = self
            .undo_stack
            .last()
            .cloned()
            .ok_or(StoreError::NothingToUndo)?;

        let current_preset = self.load_active()?;
        let current_wanted = current_preset.as_ref().map(desktop_values_from_preset);

        if let Some(ref tok) = entry.settings_token {
            settings
                .restore(&RestoreToken(tok.clone()))
                .map_err(|e| StoreError::ApplyFailed(e.to_string()))?;
        }

        if let Err(err) = self.restore_active_file(entry.previous_preset.as_ref()) {
            self.rollback_settings_restore(settings, current_wanted.as_ref());
            return Err(err);
        }

        if let Err(shell_err) = apply_shell(entry.previous_preset.as_ref()) {
            let _ = self.restore_active_file(current_preset.as_ref());
            self.rollback_settings_restore(settings, current_wanted.as_ref());
            return Err(StoreError::ApplyFailed(shell_err));
        }

        let mut next_stack = self.undo_stack.clone();
        next_stack.pop();
        if let Err(err) = save_journal(&self.history_path(), &next_stack) {
            let _ = self.restore_active_file(current_preset.as_ref());
            self.rollback_settings_restore(settings, current_wanted.as_ref());
            return Err(err);
        }

        self.undo_stack = next_stack;
        Ok(entry.previous_preset)
    }

    fn rollback_settings_restore(
        &mut self,
        settings: &dyn DesktopSettings,
        current_wanted: Option<&DesktopValues>,
    ) {
        if let Some(wanted) = current_wanted
            && let Ok(new_tok) = settings.apply(wanted)
            && let Some(top) = self.undo_stack.last_mut()
        {
            top.settings_token = Some(new_tok.0);
            let _ = save_journal(&self.history_path(), &self.undo_stack);
        }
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

fn journal_path(config_dir: &Path) -> PathBuf {
    config_dir.join("undo-history.toml")
}

fn load_journal(path: &Path) -> Result<Vec<UndoEntry>, StoreError> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(path).map_err(|e| StoreError::Io(e.to_string()))?;
    match toml::from_str::<UndoJournal>(&text) {
        Ok(journal) => Ok(journal.entries),
        Err(err) => {
            let bad_path = PathBuf::from(format!("{}.bad", path.display()));
            fs::rename(path, &bad_path).map_err(|e| StoreError::Io(e.to_string()))?;
            eprintln!(
                "preset: warning: damaged undo history moved to {}: {err}",
                bad_path.display()
            );
            Ok(Vec::new())
        }
    }
}

fn save_journal(path: &Path, entries: &[UndoEntry]) -> Result<(), StoreError> {
    if entries.is_empty() {
        if path.exists() {
            fs::remove_file(path).map_err(|e| StoreError::Io(e.to_string()))?;
        }
        return Ok(());
    }
    let journal = UndoJournal {
        entries: entries.to_vec(),
    };
    write_serialized_atomic(path, &journal)
}

fn write_toml_atomic(path: &Path, preset: &Preset) -> Result<(), StoreError> {
    write_serialized_atomic(path, preset)
}

fn write_serialized_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), StoreError> {
    let parent = path
        .parent()
        .ok_or_else(|| StoreError::Io("path has no parent".into()))?;
    fs::create_dir_all(parent).map_err(|e| StoreError::Io(e.to_string()))?;
    let text = toml::to_string_pretty(value).map_err(|e| StoreError::Io(e.to_string()))?;
    let base = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let pid = std::process::id();
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".{base}.zohara-tmp.{pid}.{seq}"));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|e| StoreError::Io(e.to_string()))?;
    if let Err(e) = file.write_all(text.as_bytes()) {
        let _ = fs::remove_file(&tmp);
        return Err(StoreError::Io(e.to_string()));
    }
    if let Err(e) = file.sync_all() {
        let _ = fs::remove_file(&tmp);
        return Err(StoreError::Io(e.to_string()));
    }
    drop(file);
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(StoreError::Io(e.to_string()));
    }
    if let Ok(dir) = File::open(parent) {
        let _ = dir.sync_all();
    }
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

    #[test]
    fn p2_undo_history_persists_on_disk_across_store_instances() {
        let dir = temp_dir("persist-undo");
        let cfg = dir.join("cfg");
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
        let p2 = sample_preset("second", "#ff5500", WindowButtonsSide::Left);

        {
            let mut store1 = PresetStore::new(&cfg);
            store1.apply(&p1, &settings, |_| Ok(())).unwrap();
            store1.apply(&p2, &settings, |_| Ok(())).unwrap();
        }

        // New PresetStore instance must load undo history from disk and undo p2 -> p1.
        let mut store2 = PresetStore::new(&cfg);
        let restored = store2.undo(&settings, |_| Ok(())).unwrap();
        assert_eq!(restored.as_ref(), Some(&p1));
        assert_eq!(store2.load_active().unwrap().as_ref(), Some(&p1));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn p2_undo_failure_rolls_back_and_keeps_entry() {
        let dir = temp_dir("undo-rollback");
        let cfg = dir.join("cfg");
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

        let mut store = PresetStore::new(&cfg);
        let p1 = sample_preset("first", "#4c8dff", WindowButtonsSide::Right);
        let p2 = sample_preset("second", "#ff5500", WindowButtonsSide::Left);
        store.apply(&p1, &settings, |_| Ok(())).unwrap();
        store.apply(&p2, &settings, |_| Ok(())).unwrap();
        let before_settings = settings.current();

        // Failing shell callback during undo must roll back desktop.toml & settings and keep entry.
        let err = store.undo(&settings, |_| Err("shell undo failed".into()));
        assert!(err.is_err());
        assert_eq!(store.load_active().unwrap().as_ref(), Some(&p2));
        assert_eq!(settings.current(), before_settings);

        // Retry undo must still succeed because entry was not removed on failure.
        let restored = store.undo(&settings, |_| Ok(())).unwrap();
        assert_eq!(restored.as_ref(), Some(&p1));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn p2_undo_first_apply_calls_shell_with_none_to_remove_bars() {
        let dir = temp_dir("undo-first-bars");
        let cfg = dir.join("cfg");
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

        let mut store = PresetStore::new(&cfg);
        let p1 = sample_preset("first", "#4c8dff", WindowButtonsSide::Right);
        store.apply(&p1, &settings, |_| Ok(())).unwrap();

        let mut shell_called_with: Option<Option<Preset>> = None;
        let restored = store
            .undo(&settings, |prev| {
                shell_called_with = Some(prev.cloned());
                Ok(())
            })
            .unwrap();

        assert_eq!(restored, None);
        assert_eq!(shell_called_with, Some(None));
        assert_eq!(store.load_active().unwrap(), None);
        assert!(!store.history_path().exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn p2_damaged_undo_history_is_moved_to_bad_and_carries_on() {
        let dir = temp_dir("damaged-history");
        let cfg = dir.join("cfg");
        fs::create_dir_all(&cfg).unwrap();
        let damaged = "not valid = [ toml !!!";
        fs::write(cfg.join("undo-history.toml"), damaged).unwrap();

        let settings = FakeDesktopSettings::new(
            vec![
                "windows.buttons".into(),
                "windows.corner_radius".into(),
                "look.accent".into(),
                "tiling.mode".into(),
            ],
            BTreeMap::new(),
        );
        let mut store = PresetStore::new(&cfg);

        // Undo sees empty history -> NothingToUndo, and damaged file was quarantined to .bad.
        let undo_err = store.undo(&settings, |_| Ok(())).unwrap_err();
        assert!(
            matches!(undo_err, StoreError::NothingToUndo),
            "expected NothingToUndo after quarantining damaged history, got {undo_err:?}"
        );
        assert!(!cfg.join("undo-history.toml").exists());
        assert_eq!(
            fs::read_to_string(cfg.join("undo-history.toml.bad")).unwrap(),
            damaged
        );

        // Apply must now succeed with fresh empty history, preserving .bad.
        let p1 = sample_preset("first", "#4c8dff", WindowButtonsSide::Right);
        store.apply(&p1, &settings, |_| Ok(())).unwrap();
        assert_eq!(
            fs::read_to_string(cfg.join("undo-history.toml.bad")).unwrap(),
            damaged
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
