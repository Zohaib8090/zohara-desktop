//! Counts the programs started from the shell (start menu, taskbar, keys), so that "Recommended" shows what the person
//! really uses. The counts stay on this computer, in the state folder, and nothing is counted while the preset turns
//! "Recommended" off.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use shell_adapter::{AdapterResult, AppAction, AppEntry, AppsService, WindowHint};
use shell_model::{AppId, used::Used};

use crate::state_file;

/// Another service, with its starts counted.
pub struct CountedApps {
    apps: Box<dyn AppsService>,
    /// `None`: counted only as long as the shell runs.
    path: Option<PathBuf>,
    used: Mutex<Used>,
    on: AtomicBool,
}

/// The person's own counts: `~/.local/state/zohara/used-programs.txt`.
pub fn file() -> Option<PathBuf> {
    state_file::path("used-programs.txt")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl CountedApps {
    pub fn new(apps: Box<dyn AppsService>, path: Option<PathBuf>) -> Self {
        let (path, used) = match path.as_deref().map(state_file::read) {
            Some(Ok(text)) => (path, Used::parse(&text)),
            Some(Err(e)) => {
                eprintln!("shell-services: the programs used are not kept: {e}");
                (None, Used::default())
            }
            None => (None, Used::default()),
        };
        Self {
            apps,
            path,
            used: Mutex::new(used),
            on: AtomicBool::new(true),
        }
    }

    /// Whether starts are counted from now on.
    pub fn set_counting(&self, on: bool) {
        self.on.store(on, Ordering::Relaxed);
    }

    fn count(&self, id: &AppId) {
        if !self.on.load(Ordering::Relaxed) {
            return;
        }
        let Ok(mut used) = self.used.lock() else {
            return;
        };
        used.note(&id.0, now());
        if let Some(path) = &self.path
            && let Err(e) = state_file::write(path, &used.to_text())
        {
            eprintln!("shell-services: the programs used are not kept: {e}");
        }
    }
}

impl AppsService for CountedApps {
    fn list_apps(&self) -> Vec<AppEntry> {
        self.apps.list_apps()
    }

    fn launch(&self, id: &AppId) -> AdapterResult<()> {
        self.apps.launch(id)?;
        self.count(id);
        Ok(())
    }

    fn window_hint(&self, id: &AppId) -> Option<WindowHint> {
        self.apps.window_hint(id)
    }

    fn actions(&self, id: &AppId) -> Vec<AppAction> {
        self.apps.actions(id)
    }

    fn launch_action(&self, id: &AppId, action: &str) -> AdapterResult<()> {
        self.apps.launch_action(id, action)?;
        self.count(id);
        Ok(())
    }

    fn set_gpu_preferences(&self, preferences: BTreeMap<String, String>) {
        self.apps.set_gpu_preferences(preferences);
    }

    /// The programs used most and lately, then what the service itself suggests.
    fn suggested(&self) -> Vec<AppId> {
        let mut found: Vec<AppId> = self
            .used
            .lock()
            .map(|used| used.ranked(now()).into_iter().map(AppId::from).collect())
            .unwrap_or_default();
        for id in self.apps.suggested() {
            if !found.contains(&id) {
                found.push(id);
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shell_adapter::AdapterError;

    struct Some3;

    impl AppsService for Some3 {
        fn list_apps(&self) -> Vec<AppEntry> {
            Vec::new()
        }

        fn launch(&self, id: &AppId) -> AdapterResult<()> {
            if id.0 == "broken" {
                return Err(AdapterError::NotFound(id.0.clone()));
            }
            Ok(())
        }

        fn launch_action(&self, id: &AppId, _action: &str) -> AdapterResult<()> {
            self.launch(id)
        }

        fn suggested(&self) -> Vec<AppId> {
            ["newest", "mail", "older"].map(AppId::from).to_vec()
        }
    }

    fn suggested(apps: &CountedApps) -> Vec<String> {
        apps.suggested().into_iter().map(|a| a.0).collect()
    }

    fn file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zohara-used-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("used-programs.txt")
    }

    #[test]
    fn used_programs_come_first_and_are_remembered() {
        let path = file("kept");
        let apps = CountedApps::new(Box::new(Some3), Some(path.clone()));
        assert_eq!(suggested(&apps), ["newest", "mail", "older"], "nothing used yet");
        apps.launch(&AppId::from("term")).unwrap();
        apps.launch(&AppId::from("mail")).unwrap();
        apps.launch_action(&AppId::from("mail"), "compose").unwrap();
        assert_eq!(suggested(&apps), ["mail", "term", "newest", "older"]);
        let again = CountedApps::new(Box::new(Some3), Some(path));
        assert_eq!(suggested(&again), ["mail", "term", "newest", "older"]);
    }

    #[test]
    fn a_failed_start_and_starts_while_it_is_off_are_not_counted() {
        let path = file("off");
        let apps = CountedApps::new(Box::new(Some3), Some(path.clone()));
        assert!(apps.launch(&AppId::from("broken")).is_err());
        apps.set_counting(false);
        apps.launch(&AppId::from("term")).unwrap();
        assert_eq!(suggested(&apps), ["newest", "mail", "older"]);
        assert!(!path.exists());
    }
}
