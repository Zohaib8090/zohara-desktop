//! XDG `.desktop` application discovery and launching.
//! Stores plain copies of app metadata, never live file handles.

use std::collections::BTreeMap;
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use crate::gpu::{GpuChoice, GpuFiles, launch_env};
use shell_adapter::{AdapterError, AdapterResult, AppAction, AppEntry, AppsService, WindowHint};
use shell_model::AppId;

const TERMINAL_CANDIDATES: &[&str] = &["foot", "kitty", "alacritty", "konsole", "xterm"];

#[derive(Debug, Clone)]
struct StoredApp {
    entry: AppEntry,
    exec: String,
    try_exec: Option<String>,
    terminal: bool,
    /// The `[Desktop Action]` sections the entry lists, in its order.
    actions: Vec<StoredAction>,
    /// SingleMainWindow or X-GNOME-SingleWindow is true.
    single: bool,
    /// StartupWMClass, when the entry gives one.
    wm_class: Option<String>,
    /// When the entry came onto this computer, in seconds since 1970.
    added: i64,
}

/// One `[Desktop Action ...]` of an entry: its id, its name and its own command.
#[derive(Debug, Clone)]
struct StoredAction {
    id: String,
    name: String,
    exec: String,
}

/// Discovers and launches `.desktop` applications from XDG application directories.
pub struct DesktopAppsService {
    dirs: Vec<PathBuf>,
    cache: Mutex<BTreeMap<AppId, StoredApp>>,
    /// The graphics card each app prefers (apps not listed get no preference).
    gpu: Mutex<BTreeMap<AppId, GpuChoice>>,
    gpu_files: GpuFiles,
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
            gpu: Mutex::new(BTreeMap::new()),
            gpu_files: GpuFiles::default(),
        };
        svc.reload();
        svc
    }

    /// Looks for the vendors' EGL and Vulkan files in these folders instead of the system's (for tests).
    pub fn with_gpu_files(mut self, files: GpuFiles) -> Self {
        self.gpu_files = files;
        self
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

    fn launch_with_env(
        &self,
        id: &AppId,
        zohara_terminal: Option<&str>,
        path_env: Option<&OsStr>,
    ) -> AdapterResult<()> {
        self.launch_action_with_env(id, None, zohara_terminal, path_env)
    }

    /// Starts the program, or one of its actions when `action` names one.
    fn launch_action_with_env(
        &self,
        id: &AppId,
        action: Option<&str>,
        zohara_terminal: Option<&str>,
        path_env: Option<&OsStr>,
    ) -> AdapterResult<()> {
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
            && !command_exists_in_path(try_exec, path_env)
        {
            return Err(AdapterError::NotFound(format!(
                "TryExec binary not found: {try_exec}"
            )));
        }

        let exec = match action {
            None => stored.exec.clone(),
            Some(wanted) => stored
                .actions
                .iter()
                .find(|a| a.id == wanted)
                .map(|a| a.exec.clone())
                .ok_or_else(|| AdapterError::NotFound(format!("{} has no action {wanted}", id.0)))?,
        };
        let tokens = split_exec(&exec);
        let Some((program, args)) = tokens.split_first() else {
            return Err(AdapterError::InvalidArgument(format!(
                "empty Exec line for {}",
                id.0
            )));
        };

        let (launch_program, launch_args) = if stored.terminal {
            let terminal = find_terminal(zohara_terminal, path_env)?;
            terminal_command(&terminal, program, args)
        } else {
            (program.clone(), args.to_vec())
        };

        let mut cmd = Command::new(&launch_program);
        cmd.args(&launch_args);
        // what was kept from the shell but not from the person's programs
        crate::child_env::restore(&mut cmd);
        // the graphics card this app prefers, as variables the program's graphics libraries read
        let choice = self
            .gpu
            .lock()
            .ok()
            .and_then(|g| g.get(id).copied())
            .unwrap_or_default();
        for (name, value) in launch_env(choice, &self.gpu_files) {
            cmd.env(name, value);
        }
        if !stored.terminal {
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
        }

        let mut child = cmd.spawn().map_err(|e| {
            AdapterError::InvalidArgument(format!("failed to launch {launch_program}: {e}"))
        })?;

        std::thread::spawn(move || {
            let _ = child.wait();
        });

        Ok(())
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

    fn window_hint(&self, id: &AppId) -> Option<WindowHint> {
        // an entry installed since the shell began is not in the cache yet: read the entries once for it
        let missing = self.cache.lock().map_or(true, |guard| !guard.contains_key(id));
        if missing {
            self.reload();
        }
        let guard = self.cache.lock().ok()?;
        guard.get(id).map(|stored| WindowHint {
            single: stored.single,
            wm_class: stored.wm_class.clone(),
        })
    }

    fn launch(&self, id: &AppId) -> AdapterResult<()> {
        self.launch_with_env(
            id,
            env::var("ZOHARA_TERMINAL").ok().as_deref(),
            env::var_os("PATH").as_deref(),
        )
    }

    fn actions(&self, id: &AppId) -> Vec<AppAction> {
        let Ok(guard) = self.cache.lock() else {
            return Vec::new();
        };
        guard.get(id).map_or_else(Vec::new, |stored| {
            stored
                .actions
                .iter()
                .map(|a| AppAction {
                    id: a.id.clone(),
                    name: a.name.clone(),
                })
                .collect()
        })
    }

    fn launch_action(&self, id: &AppId, action: &str) -> AdapterResult<()> {
        self.launch_action_with_env(
            id,
            Some(action),
            env::var("ZOHARA_TERMINAL").ok().as_deref(),
            env::var_os("PATH").as_deref(),
        )
    }

    /// The programs added last come first.
    fn suggested(&self) -> Vec<AppId> {
        let Ok(guard) = self.cache.lock() else {
            return Vec::new();
        };
        newest_first(
            guard
                .values()
                .map(|s| (s.added, s.entry.name.clone(), s.entry.id.clone()))
                .collect(),
        )
    }

    fn set_gpu_preferences(&self, preferences: BTreeMap<String, String>) {
        // a name that is not one of the known choices is left out, so that the app starts as usual
        let next: BTreeMap<AppId, GpuChoice> = preferences
            .into_iter()
            .filter_map(|(app, name)| {
                GpuChoice::from_name(&name).map(|c| (AppId::from(app.as_str()), c))
            })
            .collect();
        if let Ok(mut guard) = self.gpu.lock() {
            *guard = next;
        }
    }
}

/// When a file was put here. The time a package gives its files is that of its making; the change time is that of the
/// install or the update.
fn added_at(path: &Path) -> i64 {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(path).map_or(0, |m| m.ctime())
}

/// The programs, the newest on this computer first; those that came together by name.
fn newest_first(mut apps: Vec<(i64, String, AppId)>) -> Vec<AppId> {
    apps.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));
    apps.into_iter().map(|(_, _, id)| id).collect()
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
    // the `[Desktop Action ...]` section being read, and what the entry says of its actions
    let mut action: Option<String> = None;
    let mut action_fields: BTreeMap<String, (Option<String>, Option<String>)> = BTreeMap::new();
    let mut action_order: Vec<String> = Vec::new();
    let mut entry_type: Option<String> = None;
    let mut name: Option<String> = None;
    let mut icon: Option<String> = None;
    let mut exec: Option<String> = None;
    let mut try_exec: Option<String> = None;
    let mut categories: Vec<String> = Vec::new();
    let mut no_display = false;
    let mut hidden = false;
    let mut terminal = false;
    let mut only_in: Option<String> = None;
    let mut not_in: Option<String> = None;
    let mut single = false;
    let mut wm_class: Option<String> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_desktop_entry = line == "[Desktop Entry]";
            action = line
                .strip_prefix("[Desktop Action ")
                .and_then(|rest| rest.strip_suffix(']'))
                .map(str::to_owned);
            if let Some(id) = &action {
                action_fields.entry(id.clone()).or_default();
            }
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        if let Some(id) = &action {
            let fields = action_fields.entry(id.clone()).or_default();
            match key {
                "Name" => fields.0 = Some(val.to_owned()),
                "Exec" => fields.1 = Some(val.to_owned()),
                _ => {}
            }
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        match key {
            "Actions" => {
                action_order = val
                    .split(';')
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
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
            "Terminal" => terminal = val.eq_ignore_ascii_case("true"),
            "OnlyShowIn" => only_in = Some(val.to_owned()),
            "NotShowIn" => not_in = Some(val.to_owned()),
            "SingleMainWindow" | "X-GNOME-SingleWindow" => {
                single |= val.eq_ignore_ascii_case("true");
            }
            "StartupWMClass" if !val.is_empty() => wm_class = Some(val.to_owned()),
            _ => {}
        }
    }

    if no_display || hidden || entry_type.as_deref() != Some("Application") {
        return None;
    }
    let desktops = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    if !shown_on(only_in.as_deref(), not_in.as_deref(), &desktops) {
        return None;
    }

    // an action without both a name and a command is left out, as one the entry does not really have
    let actions = action_order
        .iter()
        .filter_map(|id| {
            let (name, exec) = action_fields.get(id)?;
            Some(StoredAction {
                id: id.clone(),
                name: name.clone()?,
                exec: exec.clone()?,
            })
        })
        .collect();

    Some(StoredApp {
        entry: AppEntry {
            id,
            name: name?,
            icon,
            categories,
            wm_class: wm_class.clone(),
        },
        exec: exec?,
        try_exec,
        terminal,
        actions,
        single,
        wm_class,
        added: added_at(path),
    })
}

/// Whether an entry belongs on this desktop: another desktop's settings panels say so with `OnlyShowIn`.
/// `current` is `XDG_CURRENT_DESKTOP`, names split by `:`.
fn shown_on(only_in: Option<&str>, not_in: Option<&str>, current: &str) -> bool {
    let is_current = |list: &str| {
        list.split(';')
            .filter(|name| !name.is_empty())
            .any(|name| current.split(':').any(|c| c == name))
    };
    only_in.is_none_or(is_current) && !not_in.is_some_and(is_current)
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

pub fn command_exists_in_path(cmd: &str, path_env: Option<&OsStr>) -> bool {
    if cmd.is_empty() {
        return false;
    }
    let path = Path::new(cmd);
    if path.is_absolute() {
        return path.is_file();
    }
    path_env
        .map(|paths| env::split_paths(paths).any(|dir| dir.join(cmd).is_file()))
        .unwrap_or(false)
}

pub fn find_terminal(zohara_terminal: Option<&str>, path_env: Option<&OsStr>) -> AdapterResult<String> {
    if let Some(term) = zohara_terminal.map(str::trim).filter(|s| !s.is_empty()) {
        if command_exists_in_path(term, path_env) {
            return Ok(term.to_owned());
        }
        return Err(AdapterError::NotFound(format!(
            "configured terminal ZOHARA_TERMINAL not found: {term}"
        )));
    }

    for candidate in TERMINAL_CANDIDATES {
        if command_exists_in_path(candidate, path_env) {
            return Ok((*candidate).to_owned());
        }
    }

    Err(AdapterError::NotFound(format!(
        "no terminal emulator found on PATH (tried: {})",
        TERMINAL_CANDIDATES.join(", ")
    )))
}

fn terminal_command(terminal: &str, program: &str, args: &[String]) -> (String, Vec<String>) {
    let mut full_args = Vec::with_capacity(2 + args.len());
    full_args.push("-e".to_owned());
    full_args.push(program.to_owned());
    full_args.extend(args.iter().cloned());
    (terminal.to_owned(), full_args)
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
    fn d2_reads_the_single_window_and_class_keys() {
        let dir = temp_dir("d2-hint");
        let entry = |name: &str, extra: &str| {
            fs::write(
                dir.join(format!("{name}.desktop")),
                format!("[Desktop Entry]\nType=Application\nName={name}\nExec=/bin/true\n{extra}"),
            )
            .unwrap();
        };
        entry("one", "SingleMainWindow=true\nStartupWMClass=OneWin\n");
        entry("gnome", "X-GNOME-SingleWindow=TRUE\n");
        entry("plain", "SingleMainWindow=false\nStartupWMClass=\n");
        let svc = DesktopAppsService::with_dirs(vec![dir.clone()]);
        let hint = |id: &str| svc.window_hint(&AppId::from(id));
        assert_eq!(
            hint("one"),
            Some(WindowHint { single: true, wm_class: Some("OneWin".into()) })
        );
        assert_eq!(hint("gnome"), Some(WindowHint { single: true, wm_class: None }));
        assert_eq!(hint("plain"), Some(WindowHint { single: false, wm_class: None }));
        assert_eq!(hint("nothing"), None);
        let _ = fs::remove_dir_all(&dir);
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
        let _program = crate::system::PROGRAM_TESTS.lock().unwrap_or_else(|e| e.into_inner());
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

    /// Starts the app and returns what it wrote about `__NV_PRIME_RENDER_OFFLOAD`: its value, or nothing.
    fn offload_seen_by(svc: &DesktopAppsService, dir: &Path, id: &str) -> String {
        let _program = crate::system::PROGRAM_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let out = dir.join(format!("{id}.out"));
        let done = dir.join(format!("{id}.done"));
        // what an earlier start of the same app left must not be mistaken for this one
        let _ = fs::remove_file(&out);
        let _ = fs::remove_file(&done);
        fs::write(
            dir.join(format!("{id}.desktop")),
            format!(
                "[Desktop Entry]\nType=Application\nName=Env\nExec=/bin/sh -c \"printenv __NV_PRIME_RENDER_OFFLOAD > '{}'; touch '{}'\"\n",
                out.display(),
                done.display()
            ),
        )
        .unwrap();
        svc.launch(&AppId::from(id)).unwrap();
        for _ in 0..60 {
            if done.exists() {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        assert!(done.exists(), "{id} did not run");
        fs::read_to_string(&out)
            .unwrap_or_default()
            .trim()
            .to_owned()
    }

    #[test]
    fn an_app_gets_the_graphics_variables_of_its_choice_and_others_do_not() {
        let dir = temp_dir("gpuenv");
        let empty = dir.join("no-vendor-files");
        fs::create_dir_all(&empty).unwrap();
        let svc = DesktopAppsService::with_dirs(vec![dir.clone()]).with_gpu_files(GpuFiles {
            egl_vendor_dir: empty.clone(),
            vulkan_icd_dir: empty,
        });
        svc.set_gpu_preferences(BTreeMap::from([
            ("org.zohara.fast".to_owned(), "nvidia".to_owned()),
            ("org.zohara.cool".to_owned(), "intel".to_owned()),
            ("org.zohara.odd".to_owned(), "gpu0".to_owned()),
        ]));
        assert_eq!(offload_seen_by(&svc, &dir, "org.zohara.fast"), "1");
        assert_eq!(offload_seen_by(&svc, &dir, "org.zohara.cool"), "");
        // a name that is not a choice, and an app with none, start as usual
        assert_eq!(offload_seen_by(&svc, &dir, "org.zohara.odd"), "");
        assert_eq!(offload_seen_by(&svc, &dir, "org.zohara.other"), "");
        // new preferences replace the old ones
        svc.set_gpu_preferences(BTreeMap::new());
        assert_eq!(offload_seen_by(&svc, &dir, "org.zohara.fast"), "");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a6_hidden_or_nodisplay_shadows_lower_priority_dir() {
        let dir = temp_dir("shadow");
        let high = dir.join("high");
        let low = dir.join("low");
        fs::create_dir_all(&high).unwrap();
        fs::create_dir_all(&low).unwrap();

        // Lower-priority dir has two normal visible apps.
        fs::write(
            low.join("org.zohara.hiddenapp.desktop"),
            "[Desktop Entry]\nType=Application\nName=Hidden App\nExec=/bin/true\n",
        )
        .unwrap();
        fs::write(
            low.join("org.zohara.nodisplayapp.desktop"),
            "[Desktop Entry]\nType=Application\nName=NoDisplay App\nExec=/bin/true\n",
        )
        .unwrap();

        // Higher-priority dir hides one with Hidden=true and one with NoDisplay=true.
        fs::write(
            high.join("org.zohara.hiddenapp.desktop"),
            "[Desktop Entry]\nType=Application\nName=Hidden App\nExec=/bin/true\nHidden=true\n",
        )
        .unwrap();
        fs::write(
            high.join("org.zohara.nodisplayapp.desktop"),
            "[Desktop Entry]\nType=Application\nName=NoDisplay App\nExec=/bin/true\nNoDisplay=true\n",
        )
        .unwrap();

        let svc = DesktopAppsService::with_dirs(vec![high, low]);
        let apps = svc.list_apps();
        assert!(
            apps.is_empty(),
            "hidden/NoDisplay entries in higher-priority dir must shadow lower-priority dir, got: {apps:?}"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    fn child_process_counts(parent_pid: u32) -> (usize, usize) {
        let Ok(entries) = fs::read_dir("/proc") else {
            return (0, 0);
        };
        let mut alive = 0;
        let mut zombies = 0;
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                continue;
            };
            if !name.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let Ok(stat) = fs::read_to_string(entry.path().join("stat")) else {
                continue;
            };
            let Some(rparen) = stat.rfind(')') else {
                continue;
            };
            let rest = stat[rparen + 1..].trim_start();
            let mut fields = rest.split_whitespace();
            let Some(state) = fields.next() else {
                continue;
            };
            let Some(ppid_str) = fields.next() else {
                continue;
            };
            if ppid_str.parse::<u32>().ok() == Some(parent_pid) {
                if state == "Z" {
                    zombies += 1;
                } else {
                    alive += 1;
                }
            }
        }
        (alive, zombies)
    }

    #[test]
    fn reaps_launched_children_without_zombies() {
        let _program = crate::system::PROGRAM_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = temp_dir("reap");
        for i in 0..5 {
            fs::write(
                dir.join(format!("org.zohara.true{i}.desktop")),
                format!("[Desktop Entry]\nType=Application\nName=True {i}\nExec=true\n"),
            )
            .unwrap();
        }

        let svc = DesktopAppsService::with_dirs(vec![dir.clone()]);
        for i in 0..5 {
            svc.launch(&AppId::from(format!("org.zohara.true{i}")))
                .unwrap();
        }

        let parent_pid = std::process::id();
        let mut clean = false;
        for _ in 0..60 {
            let (alive, zombies) = child_process_counts(parent_pid);
            if alive == 0 && zombies == 0 {
                clean = true;
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }

        let (_, zombies) = child_process_counts(parent_pid);
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(zombies, 0, "found unreaped zombie child process(es)");
        assert!(clean, "launched children did not finish and reap within 3s");
    }

    #[test]
    fn the_actions_of_an_entry_are_read_in_its_order_and_only_complete_ones_are_kept() {
        let dir = temp_dir("actions");
        fs::write(
            dir.join("org.zohara.browser.desktop"),
            "[Desktop Entry]\nType=Application\nName=Browser\nExec=true\nActions=private;broken;new;\n\
             [Desktop Action new]\nName=New window\nExec=true --new\n\
             [Desktop Action private]\nName=New private window\nExec=true --private\n\
             [Desktop Action broken]\nName=No command\n",
        )
        .unwrap();
        let svc = DesktopAppsService::with_dirs(vec![dir.clone()]);
        let id = AppId::from("org.zohara.browser");
        let got: Vec<(String, String)> = svc.actions(&id).into_iter().map(|a| (a.id, a.name)).collect();
        let want = vec![
            ("private".to_owned(), "New private window".to_owned()),
            ("new".to_owned(), "New window".to_owned()),
        ];
        assert_eq!(got, want);
        assert!(svc.actions(&AppId::from("missing")).is_empty());
        // refused before anything is started
        assert!(matches!(svc.launch_action(&id, "broken"), Err(AdapterError::NotFound(_))));
        assert!(matches!(svc.launch_action(&id, "nope"), Err(AdapterError::NotFound(_))));
    }

    #[test]
    fn the_programs_added_last_are_suggested_first() {
        let app = |at: i64, name: &str| (at, name.to_owned(), AppId::from(name.to_lowercase().as_str()));
        let got = newest_first(vec![app(5, "Zed"), app(9, "New"), app(5, "apple"), app(1, "Old")]);
        assert_eq!(got, ["new", "apple", "zed", "old"].map(AppId::from));

        let dir = temp_dir("suggested");
        fs::write(dir.join("one.desktop"), "[Desktop Entry]\nType=Application\nName=One\nExec=true\n").unwrap();
        fs::write(dir.join("hidden.desktop"), "[Desktop Entry]\nType=Application\nName=No\nExec=true\nNoDisplay=true\n")
            .unwrap();
        assert_eq!(DesktopAppsService::with_dirs(vec![dir.clone()]).suggested(), [AppId::from("one")]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn terminal_command_builds_dash_e_invocation() {
        let (prog, args) = terminal_command("foot", "htop", &[]);
        assert_eq!(prog, "foot");
        assert_eq!(args, vec!["-e", "htop"]);

        let (prog, args) =
            terminal_command("/usr/bin/kitty", "vim", &["notes.md".into(), "+10".into()]);
        assert_eq!(prog, "/usr/bin/kitty");
        assert_eq!(args, vec!["-e", "vim", "notes.md", "+10"]);
    }

    #[test]
    fn parses_terminal_key() {
        let dir = temp_dir("terminal_parse");

        let true_file = dir.join("term_true.desktop");
        fs::write(
            &true_file,
            "[Desktop Entry]\nType=Application\nName=Htop\nExec=htop\nTerminal=true\n",
        )
        .unwrap();
        let parsed_true = parse_desktop_file(&true_file, AppId::from("term_true")).unwrap();
        assert!(parsed_true.terminal);

        let false_file = dir.join("term_false.desktop");
        fs::write(
            &false_file,
            "[Desktop Entry]\nType=Application\nName=False\nExec=true\nTerminal=false\n",
        )
        .unwrap();
        let parsed_false = parse_desktop_file(&false_file, AppId::from("term_false")).unwrap();
        assert!(!parsed_false.terminal);

        let missing_file = dir.join("term_missing.desktop");
        fs::write(
            &missing_file,
            "[Desktop Entry]\nType=Application\nName=Missing\nExec=true\n",
        )
        .unwrap();
        let parsed_missing =
            parse_desktop_file(&missing_file, AppId::from("term_missing")).unwrap();
        assert!(!parsed_missing.terminal);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn terminal_launch_without_terminal_returns_not_found() {
        let empty_path = temp_dir("empty_path");
        let apps_dir = temp_dir("term_missing_apps");

        assert!(matches!(
            find_terminal(None, Some(empty_path.as_os_str())),
            Err(AdapterError::NotFound(_))
        ));

        fs::write(
            apps_dir.join("org.zohara.htop.desktop"),
            "[Desktop Entry]\nType=Application\nName=Htop\nExec=htop\nTerminal=true\n",
        )
        .unwrap();
        let svc = DesktopAppsService::with_dirs(vec![apps_dir.clone()]);
        let err = svc
            .launch_with_env(
                &AppId::from("org.zohara.htop"),
                None,
                Some(empty_path.as_os_str()),
            )
            .unwrap_err();
        assert!(matches!(err, AdapterError::NotFound(_)));

        // Verify PATH candidate order and ZOHARA_TERMINAL override without mutating process env.
        fs::write(empty_path.join("xterm"), "").unwrap();
        fs::write(empty_path.join("alacritty"), "").unwrap();
        assert_eq!(
            find_terminal(None, Some(empty_path.as_os_str())).unwrap(),
            "alacritty"
        );

        let custom_term = apps_dir.join("my-term");
        fs::write(&custom_term, "").unwrap();
        assert_eq!(
            find_terminal(
                Some(custom_term.to_str().unwrap()),
                Some(empty_path.as_os_str())
            )
            .unwrap(),
            custom_term.to_str().unwrap()
        );

        let _ = fs::remove_dir_all(&empty_path);
        let _ = fs::remove_dir_all(&apps_dir);
    }

    #[test]
    fn another_desktops_entries_are_left_out() {
        assert!(shown_on(None, None, "Zohara"));
        assert!(!shown_on(Some("X-Cinnamon;"), None, "Zohara"));
        assert!(!shown_on(Some("XFCE;KDE;"), None, "Zohara"));
        assert!(shown_on(Some("KDE;Zohara;"), None, "Zohara"));
        assert!(!shown_on(None, Some("Zohara;"), "Zohara"));
        assert!(shown_on(None, Some("KDE;"), "Zohara"));
        assert!(shown_on(Some("GNOME;"), None, "ubuntu:GNOME"));
    }
}
