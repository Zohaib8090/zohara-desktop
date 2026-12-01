//! XDG `.desktop` application discovery and launching.
//! Stores plain copies of app metadata, never live file handles.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use shell_adapter::{AdapterError, AdapterResult, AppEntry, AppsService};
use shell_model::AppId;

#[derive(Debug, Clone)]
struct StoredApp {
    entry: AppEntry,
    exec: String,
    try_exec: Option<String>,
}

/// Discovers and launches `.desktop` applications from XDG application directories.
pub struct DesktopAppsService {
    dirs: Vec<PathBuf>,
    cache: Mutex<BTreeMap<AppId, StoredApp>>,
}

impl DesktopAppsService {
    /// Creates a service scanning the standard XDG `applications` directories.
    pub fn system() -> Self {
        Self::with_dirs(default_app_dirs())
    }

    /// Creates a service scanning explicit `applications` directories (earlier dirs win on id collision).
    pub fn with_dirs(dirs: Vec<PathBuf>) -> Self {
        let svc = Self {
            dirs,
            cache: Mutex::new(BTreeMap::new()),
        };
        svc.reload();
        svc
    }

    /// Re-scans all configured directories and replaces the in-memory plain copies.
    pub fn reload(&self) {
        let mut next: BTreeMap<AppId, StoredApp> = BTreeMap::new();
        // a file in an earlier folder decides, also when it says to hide the program
        let mut seen = std::collections::BTreeSet::new();
        for dir in &self.dirs {
            if !dir.is_dir() {
                continue;
            }
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for item in entries.flatten() {
                let path = item.path();
                if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let app_id = AppId::from(stem);
                if !seen.insert(app_id.clone()) {
                    continue;
                }
                if let Some(parsed) = parse_desktop_file(&path, app_id.clone()) {
                    next.insert(app_id, parsed);
                }
            }
        }
        if let Ok(mut guard) = self.cache.lock() {
            *guard = next;
        }
    }
}

impl AppsService for DesktopAppsService {
    fn list_apps(&self) -> Vec<AppEntry> {
        self.reload();
        let Ok(guard) = self.cache.lock() else {
            return Vec::new();
        };
        let mut apps: Vec<AppEntry> = guard.values().map(|s| s.entry.clone()).collect();
        apps.sort_by_key(|a| a.name.to_lowercase());
        apps
    }

    fn launch(&self, id: &AppId) -> AdapterResult<()> {
        self.reload();
        let stored = {
            let guard = self
                .cache
                .lock()
                .map_err(|_| AdapterError::Disconnected("apps cache poisoned".into()))?;
            guard
                .get(id)
                .cloned()
                .ok_or_else(|| AdapterError::NotFound(id.0.clone()))?
        };

        if let Some(ref try_exec) = stored.try_exec
            && !try_exec_exists(try_exec)
        {
            return Err(AdapterError::NotFound(format!(
                "TryExec binary not found: {try_exec}"
            )));
        }

        let tokens = split_exec(&stored.exec);
        let Some((program, args)) = tokens.split_first() else {
            return Err(AdapterError::InvalidArgument(format!(
                "empty Exec line for {}",
                id.0
            )));
        };

        Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| {
                AdapterError::InvalidArgument(format!("failed to launch {program}: {e}"))
            })?;

        Ok(())
    }
}

fn default_app_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(data_home) = env::var("XDG_DATA_HOME") {
        dirs.push(PathBuf::from(data_home).join("applications"));
    } else if let Ok(home) = env::var("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share/applications"));
    }
    let data_dirs =
        env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    for base in data_dirs.split(':').filter(|s| !s.is_empty()) {
        dirs.push(PathBuf::from(base).join("applications"));
    }
    dirs
}

fn parse_desktop_file(path: &Path, id: AppId) -> Option<StoredApp> {
    let content = fs::read_to_string(path).ok()?;
    let mut in_desktop_entry = false;
    let mut entry_type: Option<String> = None;
    let mut name: Option<String> = None;
    let mut icon: Option<String> = None;
    let mut exec: Option<String> = None;
    let mut try_exec: Option<String> = None;
    let mut categories: Vec<String> = Vec::new();
    let mut no_display = false;
    let mut hidden = false;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        match key {
            "Type" => entry_type = Some(val.to_owned()),
            "Name" => name = Some(val.to_owned()),
            "Icon" => icon = Some(val.to_owned()),
            "Exec" => exec = Some(val.to_owned()),
            "TryExec" => try_exec = Some(val.to_owned()),
            "Categories" => {
                categories = val
                    .split(';')
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
            "NoDisplay" => no_display = val.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = val.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }

    if no_display || hidden || entry_type.as_deref() != Some("Application") {
        return None;
    }

    Some(StoredApp {
        entry: AppEntry {
            id,
            name: name?,
            icon,
            categories,
        },
        exec: exec?,
        try_exec,
    })
}

fn split_exec(exec: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = exec.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '\\' if !in_single => {
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
            }
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            c if c.is_whitespace() && !in_single && !in_double => {
                if !cur.is_empty() {
                    if !is_field_code(&cur) {
                        tokens.push(cur.clone());
                    }
                    cur.clear();
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() && !is_field_code(&cur) {
        tokens.push(cur);
    }
    tokens
}

fn is_field_code(tok: &str) -> bool {
    matches!(
        tok,
        "%f" | "%F" | "%u" | "%U" | "%d" | "%D" | "%n" | "%N" | "%i" | "%c" | "%k" | "%v" | "%m"
    )
}

fn try_exec_exists(cmd: &str) -> bool {
    let path = Path::new(cmd);
    if path.is_absolute() {
        return path.is_file();
    }
    env::var_os("PATH")
        .map(|paths| env::split_paths(&paths).any(|dir| dir.join(cmd).is_file()))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    use std::time::Duration;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zohara-a6-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a6_discovers_rewrites_and_removes_desktop_files() {
        let dir = temp_dir("watch");
        let app_file = dir.join("org.zohara.demo.desktop");
        fs::write(
            &app_file,
            "[Desktop Entry]\nType=Application\nName=Demo One\nIcon=demo-icon\nExec=/bin/true\nCategories=Utility;\n",
        )
        .unwrap();

        let svc = DesktopAppsService::with_dirs(vec![dir.clone()]);
        let apps = svc.list_apps();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].name, "Demo One");
        assert_eq!(apps[0].icon.as_deref(), Some("demo-icon"));

        // Rewrite while running
        fs::write(
            &app_file,
            "[Desktop Entry]\nType=Application\nName=Demo Renamed\nExec=/bin/true\n",
        )
        .unwrap();
        let apps = svc.list_apps();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].name, "Demo Renamed");

        // Remove while running
        fs::remove_file(&app_file).unwrap();
        assert!(svc.list_apps().is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a6_launches_app_via_exec() {
        let dir = temp_dir("launch");
        let marker = dir.join("launched.txt");
        let app_file = dir.join("org.zohara.launcher.desktop");
        fs::write(
            &app_file,
            format!(
                "[Desktop Entry]\nType=Application\nName=Marker\nExec=/bin/sh -c \"touch '{}'\" %U\n",
                marker.display()
            ),
        )
        .unwrap();

        let svc = DesktopAppsService::with_dirs(vec![dir.clone()]);
        svc.launch(&AppId::from("org.zohara.launcher")).unwrap();

        for _ in 0..30 {
            if marker.exists() {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        assert!(
            marker.exists(),
            "launched Exec command did not create marker file"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
