//! Allow-listed Plasma `DesktopSettings` implementation.
//!
//! Reads values directly from the user's `$XDG_CONFIG_HOME` files (never
//! cascading system/inherited defaults), persists old values to disk before
//! modifying anything, and delegates writes to `kwriteconfig6`.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use shell_adapter::{AdapterError, AdapterResult, DesktopSettings};
use shell_model::{DesktopValues, RestoreToken};

const BACKUP_FILE_NAME: &str = "settings-backup.toml";
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy)]
struct PlasmaKey {
    logical: &'static str,
    file: &'static str,
    group: &'static str,
    key: &'static str,
}

const ALLOWLIST: &[PlasmaKey] = &[
    PlasmaKey {
        logical: "windows.buttons_left",
        file: "kwinrc",
        group: "org.kde.kdecoration2",
        key: "ButtonsOnLeft",
    },
    PlasmaKey {
        logical: "windows.buttons_right",
        file: "kwinrc",
        group: "org.kde.kdecoration2",
        key: "ButtonsOnRight",
    },
    PlasmaKey {
        logical: "windows.corner_radius",
        file: "kwinrc",
        group: "org.kde.kdecoration2",
        key: "CornerRadius",
    },
    PlasmaKey {
        logical: "wallpaper.image",
        file: "plasma-org.kde.plasma.desktop-appletsrc",
        group: "Wallpaper",
        key: "Image",
    },
    PlasmaKey {
        logical: "look.color_scheme",
        file: "kdeglobals",
        group: "General",
        key: "ColorScheme",
    },
    PlasmaKey {
        logical: "look.accent_color",
        file: "kdeglobals",
        group: "General",
        key: "AccentColor",
    },
    PlasmaKey {
        logical: "shortcuts.window_close",
        file: "kglobalshortcutsrc",
        group: "kwin",
        key: "Window Close",
    },
    PlasmaKey {
        logical: "tiling.padding",
        file: "kwinrc",
        group: "Tiling",
        key: "padding",
    },
    PlasmaKey {
        logical: "tiling.layout",
        file: "kwinrc",
        group: "Tiling",
        key: "layout",
    },
];

fn lookup(logical: &str) -> AdapterResult<PlasmaKey> {
    ALLOWLIST
        .iter()
        .find(|k| k.logical == logical)
        .copied()
        .ok_or_else(|| {
            AdapterError::InvalidArgument(format!("key '{logical}' is outside allow-list"))
        })
}

/// Read `k` strictly from the user's config file (`config_dir.join(k.file)`),
/// ignoring inherited `/etc/xdg` or `kdeglobals` defaults.
fn read_user_file_key(config_dir: &Path, k: PlasmaKey) -> AdapterResult<Option<String>> {
    let path = config_dir.join(k.file);
    let content = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(AdapterError::Disconnected(format!(
                "read {}: {e}",
                path.display()
            )));
        }
    };

    let mut in_group = false;
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') && line.len() >= 2 {
            let group_name = &line[1..line.len() - 1];
            in_group = group_name == k.group;
            continue;
        }
        if in_group && let Some((key_part, val_part)) = line.split_once('=') {
            // Strip optional KConfig locale/immutable marker like `Key[$i]` only if exact match fails?
            // Allow-listed keys are plain ASCII keys without locale suffixes.
            if key_part.trim() == k.key {
                return Ok(Some(val_part.trim_end_matches('\r').to_owned()));
            }
        }
    }
    Ok(None)
}

fn write_key(config_dir: &Path, k: PlasmaKey, value: Option<&str>) -> AdapterResult<()> {
    let file_path = config_dir.join(k.file);
    let mut cmd = Command::new("kwriteconfig6");
    cmd.arg("--file")
        .arg(&file_path)
        .args(["--group", k.group, "--key", k.key]);
    match value {
        Some(v) => {
            // a value that starts with a dash must not be read as an option
            cmd.args(["--", v]);
        }
        None => {
            cmd.arg("--delete");
        }
    }
    let out = cmd
        .output()
        .map_err(|e| AdapterError::Disconnected(format!("kwriteconfig6: {e}")))?;

    if !out.status.success() {
        return Err(AdapterError::Disconnected(format!(
            "kwriteconfig6 exited with {}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SavedKeyValue {
    logical: String,
    previous: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BackupEntry {
    token: String,
    keys: Vec<SavedKeyValue>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct BackupJournal {
    next_token: u64,
    #[serde(default)]
    entries: Vec<BackupEntry>,
}

/// Allow-listed `DesktopSettings` implementation for KDE Plasma 6.
pub struct PlasmaDesktopSettings {
    config_dir: PathBuf,
    state_dir: PathBuf,
    io_lock: Mutex<()>,
}

impl Default for PlasmaDesktopSettings {
    fn default() -> Self {
        Self::new()
    }
}

impl PlasmaDesktopSettings {
    pub fn new() -> Self {
        Self::with_dirs(xdg_config_home(), xdg_state_home().join("zohara"))
    }

    pub fn with_dirs(config_dir: impl Into<PathBuf>, state_dir: impl Into<PathBuf>) -> Self {
        Self {
            config_dir: config_dir.into(),
            state_dir: state_dir.into(),
            io_lock: Mutex::new(()),
        }
    }

    fn backup_path(&self) -> PathBuf {
        self.state_dir.join(BACKUP_FILE_NAME)
    }
}

impl DesktopSettings for PlasmaDesktopSettings {
    fn apply(&self, wanted: &DesktopValues) -> AdapterResult<RestoreToken> {
        // Validate every key against the allow-list before touching any file.
        let mut resolved = Vec::with_capacity(wanted.entries.len());
        for (logical, value) in &wanted.entries {
            resolved.push((lookup(logical)?, value.as_str()));
        }

        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AdapterError::Disconnected("settings mutex poisoned".into()))?;

        let mut prev = Vec::with_capacity(resolved.len());
        for (k, _) in &resolved {
            prev.push((*k, read_user_file_key(&self.config_dir, *k)?));
        }

        // Save old values to disk BEFORE modifying any Plasma config file.
        let backup_path = self.backup_path();
        let mut journal = load_journal(&backup_path)?;
        journal.next_token += 1;
        let token_str = format!("plasma-restore-{}", journal.next_token);
        let saved_keys = prev
            .iter()
            .map(|(k, v)| SavedKeyValue {
                logical: k.logical.to_owned(),
                previous: v.clone(),
            })
            .collect();
        journal.entries.push(BackupEntry {
            token: token_str.clone(),
            keys: saved_keys,
        });
        save_journal(&backup_path, &journal)?;

        // Write values, rolling back already-written keys and the disk backup if any write fails.
        for (idx, (k, value)) in resolved.iter().enumerate() {
            if let Err(err) = write_key(&self.config_dir, *k, Some(value)) {
                for (prev_k, prev_v) in prev[..idx].iter().rev() {
                    let _ = write_key(&self.config_dir, *prev_k, prev_v.as_deref());
                }
                journal.entries.pop();
                let _ = save_journal(&backup_path, &journal);
                return Err(err);
            }
        }

        Ok(RestoreToken(token_str))
    }

    fn restore(&self, token: &RestoreToken) -> AdapterResult<()> {
        let _guard = self
            .io_lock
            .lock()
            .map_err(|_| AdapterError::Disconnected("settings mutex poisoned".into()))?;

        let backup_path = self.backup_path();
        let mut journal = load_journal(&backup_path)?;
        let pos = journal
            .entries
            .iter()
            .rposition(|e| e.token == token.0)
            .ok_or_else(|| AdapterError::NotFound(format!("restore token {}", token.0)))?;

        let entry = journal.entries[pos].clone();
        for kv in entry.keys.iter().rev() {
            let k = lookup(&kv.logical)?;
            write_key(&self.config_dir, k, kv.previous.as_deref())?;
        }

        journal.entries.remove(pos);
        save_journal(&backup_path, &journal)?;
        Ok(())
    }
}

/// Restore all Plasma settings saved on disk using `$XDG_CONFIG_HOME` and `$XDG_STATE_HOME/zohara`.
/// Safe and idempotent when no backup exists.
pub fn restore_saved_settings() -> AdapterResult<()> {
    restore_saved_settings_in(&xdg_config_home(), &xdg_state_home().join("zohara"))
}

/// Restore all Plasma settings saved in `state_dir/settings-backup.toml` into `config_dir`.
pub fn restore_saved_settings_in(config_dir: &Path, state_dir: &Path) -> AdapterResult<()> {
    let backup_path = state_dir.join(BACKUP_FILE_NAME);
    let mut journal = load_journal(&backup_path)?;
    if journal.entries.is_empty() {
        return Ok(());
    }

    while let Some(entry) = journal.entries.last() {
        for kv in entry.keys.iter().rev() {
            let k = lookup(&kv.logical)?;
            write_key(config_dir, k, kv.previous.as_deref())?;
        }
        journal.entries.pop();
        save_journal(&backup_path, &journal)?;
    }
    Ok(())
}

fn load_journal(path: &Path) -> AdapterResult<BackupJournal> {
    match fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text)
            .map_err(|e| AdapterError::Disconnected(format!("parse backup journal: {e}"))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(BackupJournal::default()),
        Err(e) => Err(AdapterError::Disconnected(format!(
            "read backup journal: {e}"
        ))),
    }
}

fn save_journal(path: &Path, journal: &BackupJournal) -> AdapterResult<()> {
    if journal.entries.is_empty() {
        if path.exists() {
            fs::remove_file(path)
                .map_err(|e| AdapterError::Disconnected(format!("remove backup journal: {e}")))?;
        }
        return Ok(());
    }

    let parent = path
        .parent()
        .ok_or_else(|| AdapterError::Disconnected("backup path has no parent".into()))?;
    fs::create_dir_all(parent)
        .map_err(|e| AdapterError::Disconnected(format!("create state dir: {e}")))?;

    let text = toml::to_string_pretty(journal)
        .map_err(|e| AdapterError::Disconnected(format!("serialize backup journal: {e}")))?;

    let base = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("backup");
    let pid = std::process::id();
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".{base}.zohara-tmp.{pid}.{seq}"));

    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|e| AdapterError::Disconnected(format!("create backup tmp: {e}")))?;
    if let Err(e) = f.write_all(text.as_bytes()) {
        let _ = fs::remove_file(&tmp);
        return Err(AdapterError::Disconnected(format!("write backup tmp: {e}")));
    }
    drop(f);
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(AdapterError::Disconnected(format!(
            "rename backup tmp: {e}"
        )));
    }
    Ok(())
}

fn xdg_config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            home.join(".config")
        })
}

fn xdg_state_home() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            home.join(".local/state")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_rejects_unknown_key_without_touching_files() {
        let settings = PlasmaDesktopSettings::new();
        let err = settings
            .apply(&DesktopValues {
                entries: vec![("not.allowed".into(), "1".into())],
            })
            .unwrap_err();
        assert!(matches!(err, AdapterError::InvalidArgument(_)));
    }

    #[test]
    fn read_user_file_only_ignores_other_groups_and_defaults() {
        let dir = std::env::temp_dir().join(format!("zohara-a7-read-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        // Put CornerRadius in a different group; user's org.kde.kdecoration2 has no CornerRadius.
        fs::write(
            dir.join("kwinrc"),
            "[OtherGroup]\nCornerRadius=99\n[org.kde.kdecoration2]\nButtonsOnRight=IAX\n",
        )
        .unwrap();

        assert_eq!(
            read_user_file_key(&dir, lookup("windows.corner_radius").unwrap()).unwrap(),
            None
        );
        assert_eq!(
            read_user_file_key(&dir, lookup("windows.buttons_right").unwrap()).unwrap(),
            Some("IAX".to_owned())
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_persists_backup_to_disk_and_restore_puts_values_back() {
        let dir = std::env::temp_dir().join(format!("zohara-a7-disk-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cfg = dir.join("cfg");
        let state = dir.join("state");
        fs::create_dir_all(&cfg).unwrap();
        fs::write(
            cfg.join("kwinrc"),
            "[org.kde.kdecoration2]\nButtonsOnRight=IAX\n",
        )
        .unwrap();

        {
            let settings = PlasmaDesktopSettings::with_dirs(&cfg, &state);
            settings
                .apply(&DesktopValues {
                    entries: vec![
                        ("windows.buttons_right".into(), "X".into()),
                        ("windows.corner_radius".into(), "14".into()),
                    ],
                })
                .unwrap();
            assert_eq!(
                read_user_file_key(&cfg, lookup("windows.buttons_right").unwrap()).unwrap(),
                Some("X".to_owned())
            );
        }

        // Simulate a fresh zohara-shell-restore process putting old values back from disk.
        restore_saved_settings_in(&cfg, &state).unwrap();

        assert_eq!(
            read_user_file_key(&cfg, lookup("windows.buttons_right").unwrap()).unwrap(),
            Some("IAX".to_owned())
        );
        assert_eq!(
            read_user_file_key(&cfg, lookup("windows.corner_radius").unwrap()).unwrap(),
            None
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
