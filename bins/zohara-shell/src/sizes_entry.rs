//! The way from the shell to the window of sizes: an entry in the start menu, which starts this program again with
//! `--settings`.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use shell_adapter::{AdapterResult, AppAction, AppEntry, AppsService, WindowHint};
use shell_model::AppId;

const ID: &str = "org.zohara.DesktopSizes";

/// Opens the window of sizes.
pub type Opener = Arc<dyn Fn() + Send + Sync>;

/// The arguments this program is started with for the window.
fn arguments(config_dir: &Path, event_log: Option<&Path>) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["--settings".into(), "--config-dir".into()];
    args.push(config_dir.into());
    if let Some(log) = event_log {
        args.push("--event-log".into());
        args.push(log.into());
    }
    args
}

pub fn opener(config_dir: &Path, event_log: Option<&Path>) -> Opener {
    let args = arguments(config_dir, event_log);
    Arc::new(move || {
        let started = std::env::current_exe().and_then(|exe| Command::new(exe).args(&args).spawn());
        match started {
            // waited for, so that nothing is left behind when it is closed
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
            }
            Err(e) => eprintln!("zohara-shell: desktop sizes not started: {e}"),
        }
    })
}

/// The installed programs, and the window of sizes among them.
pub struct WithSizes {
    apps: Box<dyn AppsService>,
    open: Opener,
}

impl WithSizes {
    pub fn new(apps: Box<dyn AppsService>, open: Opener) -> Self {
        Self { apps, open }
    }
}

impl AppsService for WithSizes {
    fn list_apps(&self) -> Vec<AppEntry> {
        let mut apps = self.apps.list_apps();
        apps.push(AppEntry {
            id: AppId::from(ID),
            name: "Desktop sizes".to_owned(),
            icon: Some("preferences-desktop".to_owned()),
            categories: vec!["Settings".to_owned()],
        });
        apps.sort_by_key(|a| a.name.to_lowercase());
        apps
    }

    fn launch(&self, id: &AppId) -> AdapterResult<()> {
        if *id == AppId::from(ID) {
            (self.open)();
            return Ok(());
        }
        self.apps.launch(id)
    }

    // the rest of what a program's entry says is the installed programs' own to answer: a wrapper that leaves one of
    // these out silently turns the feature off in the shell
    fn window_hint(&self, id: &AppId) -> Option<WindowHint> {
        if *id == AppId::from(ID) {
            return None;
        }
        self.apps.window_hint(id)
    }

    fn actions(&self, id: &AppId) -> Vec<AppAction> {
        self.apps.actions(id)
    }

    fn launch_action(&self, id: &AppId, action: &str) -> AdapterResult<()> {
        self.apps.launch_action(id, action)
    }

    fn set_gpu_preferences(&self, preferences: std::collections::BTreeMap<String, String>) {
        self.apps.set_gpu_preferences(preferences);
    }

    fn actions(&self, id: &AppId) -> Vec<AppAction> {
        self.apps.actions(id)
    }

    fn launch_action(&self, id: &AppId, action: &str) -> AdapterResult<()> {
        self.apps.launch_action(id, action)
    }

    fn suggested(&self) -> Vec<AppId> {
        self.apps.suggested()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    struct Inner(Arc<Mutex<Vec<AppId>>>);

    impl AppsService for Inner {
        fn list_apps(&self) -> Vec<AppEntry> {
            vec![AppEntry {
                id: AppId::from("zed"),
                name: "Zed".to_owned(),
                icon: None,
                categories: vec![],
            }]
        }

        fn launch(&self, id: &AppId) -> AdapterResult<()> {
            self.0.lock().unwrap().push(id.clone());
            Ok(())
        }

        fn window_hint(&self, _id: &AppId) -> Option<WindowHint> {
            Some(WindowHint { single: true, wm_class: Some("ZedWin".to_owned()) })
        }

        fn actions(&self, _id: &AppId) -> Vec<AppAction> {
            vec![AppAction { id: "new".to_owned(), name: "New file".to_owned() }]
        }

        fn launch_action(&self, id: &AppId, action: &str) -> AdapterResult<()> {
            self.0.lock().unwrap().push(AppId::from(format!("{}:{action}", id.0).as_str()));
            Ok(())
        }

        fn suggested(&self) -> Vec<AppId> {
            vec![AppId::from("zed")]
        }
    }

    #[test]
    fn what_an_entry_says_reaches_the_shell_through_the_wrapper() {
        let launched = Arc::new(Mutex::new(Vec::new()));
        let apps = WithSizes::new(Box::new(Inner(Arc::clone(&launched))), Arc::new(|| {}));
        let zed = AppId::from("zed");
        assert!(apps.window_hint(&zed).is_some_and(|h| h.single && h.wm_class.as_deref() == Some("ZedWin")));
        assert_eq!(apps.window_hint(&AppId::from(ID)), None);
        assert_eq!(apps.actions(&zed).len(), 1);
        apps.launch_action(&zed, "new").unwrap();
        assert_eq!(*launched.lock().unwrap(), [AppId::from("zed:new")]);
    }

    #[test]
    fn the_entry_opens_the_window_and_other_programs_start_as_before() {
        let launched = Arc::new(Mutex::new(Vec::new()));
        let opened = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&opened);
        let apps = WithSizes::new(
            Box::new(Inner(Arc::clone(&launched))),
            Arc::new(move || {
                count.fetch_add(1, Ordering::Relaxed);
            }),
        );
        let names: Vec<String> = apps.list_apps().into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["Desktop sizes", "Zed"]);
        apps.launch(&AppId::from(ID)).unwrap();
        apps.launch(&AppId::from("zed")).unwrap();
        assert_eq!(opened.load(Ordering::Relaxed), 1);
        assert_eq!(*launched.lock().unwrap(), [AppId::from("zed")]);
    }

    #[test]
    fn a_programs_actions_and_the_suggestions_are_passed_on() {
        let launched = Arc::new(Mutex::new(Vec::new()));
        let apps = WithSizes::new(Box::new(Inner(Arc::clone(&launched))), Arc::new(|| {}));
        let zed = AppId::from("zed");
        assert_eq!(apps.actions(&zed).len(), 1);
        apps.launch_action(&zed, "new").unwrap();
        assert_eq!(*launched.lock().unwrap(), [AppId::from("zed:new")]);
        assert_eq!(apps.suggested(), [zed]);
    }

    #[test]
    fn the_window_is_given_the_same_settings_folder() {
        assert_eq!(
            arguments(Path::new("/c"), Some(Path::new("/e"))),
            ["--settings", "--config-dir", "/c", "--event-log", "/e"]
        );
    }
}
