//! Allow-listed Plasma `DesktopSettings` implementation backed by `kreadconfig6`/`kwriteconfig6`.

use std::collections::HashMap;
use std::process::Command;
use std::sync::Mutex;

use shell_adapter::{AdapterError, AdapterResult, DesktopSettings};
use shell_model::{DesktopValues, RestoreToken};

const UNSET_SENTINEL: &str = "__ZOHARA_UNSET__";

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

fn read_key(k: PlasmaKey) -> AdapterResult<Option<String>> {
    let out = Command::new("kreadconfig6")
        .args([
            "--file",
            k.file,
            "--group",
            k.group,
            "--key",
            k.key,
            "--default",
            UNSET_SENTINEL,
        ])
        .output()
        .map_err(|e| AdapterError::Disconnected(format!("kreadconfig6: {e}")))?;

    if !out.status.success() {
        return Err(AdapterError::Disconnected(format!(
            "kreadconfig6 exited with {}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        )));
    }

    let raw = String::from_utf8_lossy(&out.stdout);
    let trimmed = raw.trim_end_matches(&['\r', '\n'][..]);
    if trimmed == UNSET_SENTINEL {
        Ok(None)
    } else {
        Ok(Some(trimmed.to_owned()))
    }
}

fn write_key(k: PlasmaKey, value: Option<&str>) -> AdapterResult<()> {
    let mut cmd = Command::new("kwriteconfig6");
    cmd.args(["--file", k.file, "--group", k.group, "--key", k.key]);
    match value {
        Some(v) => {
            cmd.arg(v);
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

#[derive(Default)]
struct State {
    next_token: u64,
    snapshots: HashMap<RestoreToken, Vec<(PlasmaKey, Option<String>)>>,
}

/// Allow-listed `DesktopSettings` implementation for KDE Plasma 6.
#[derive(Default)]
pub struct PlasmaDesktopSettings {
    state: Mutex<State>,
}

impl PlasmaDesktopSettings {
    pub fn new() -> Self {
        Self::default()
    }
}

impl DesktopSettings for PlasmaDesktopSettings {
    fn apply(&self, wanted: &DesktopValues) -> AdapterResult<RestoreToken> {
        // Validate every key against the allow-list before touching any file.
        let mut resolved = Vec::with_capacity(wanted.entries.len());
        for (logical, value) in &wanted.entries {
            resolved.push((lookup(logical)?, value.as_str()));
        }

        let mut prev = Vec::with_capacity(resolved.len());
        for (k, _) in &resolved {
            prev.push((*k, read_key(*k)?));
        }

        // Write values, rolling back already-written keys if any write fails.
        for (idx, (k, value)) in resolved.iter().enumerate() {
            if let Err(err) = write_key(*k, Some(value)) {
                for (prev_k, prev_v) in prev[..idx].iter().rev() {
                    let _ = write_key(*prev_k, prev_v.as_deref());
                }
                return Err(err);
            }
        }

        let mut guard = self
            .state
            .lock()
            .map_err(|_| AdapterError::Disconnected("settings mutex poisoned".into()))?;
        guard.next_token += 1;
        let token = RestoreToken(format!("plasma-restore-{}", guard.next_token));
        guard.snapshots.insert(token.clone(), prev);
        Ok(token)
    }

    fn restore(&self, token: &RestoreToken) -> AdapterResult<()> {
        let prev = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| AdapterError::Disconnected("settings mutex poisoned".into()))?;
            guard
                .snapshots
                .remove(token)
                .ok_or_else(|| AdapterError::NotFound(format!("restore token {}", token.0)))?
        };

        for (k, v) in prev.into_iter().rev() {
            write_key(k, v.as_deref())?;
        }
        Ok(())
    }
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
}
