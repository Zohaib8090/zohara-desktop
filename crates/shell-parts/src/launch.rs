//! Launch feedback for the shell's own starts (the Start menu, a pin, Super+Alt+N): a program started here shows a spinner
//! on its pin, or a button at the end of the task list, until its window shows. A program whose entry allows one main
//! window is brought forward instead of started twice. The state is kept on the GTK thread, as the bus helpers keep
//! theirs; the rules themselves are in `shell_model::launching`.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use shell_adapter::{AdapterResult, AppsService};
use shell_model::launching::{Launch, Launching, Matcher, find_window};
use shell_model::{AppId, WindowId, WindowInfo};

/// Reads the windows as they are now.
pub type WindowList = Rc<dyn Fn() -> Vec<WindowInfo>>;
/// Brings a window forward (restored, and its desktop shown).
pub type Activate = Rc<dyn Fn(&WindowId)>;

thread_local! {
    static STATE: RefCell<Launching> = RefCell::new(Launching::default());
    static HOOKS: RefCell<Option<(WindowList, Activate)>> = const { RefCell::new(None) };
    static EPOCH: Instant = Instant::now();
}

/// What a start did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The program was started, and its window is awaited.
    Started,
    /// A single-window program's window was brought forward; nothing was started.
    Shown,
    /// A plain start that repeats one made a moment ago; nothing was started.
    Ignored,
}

/// Gives the launch feedback the windows and the way to bring one forward. The shell calls it once, on the GTK thread.
pub fn install(windows: WindowList, activate: Activate) {
    HOOKS.with(|hooks| *hooks.borrow_mut() = Some((windows, activate)));
}

fn now_ms() -> u64 {
    EPOCH.with(|epoch| u64::try_from(epoch.elapsed().as_millis()).unwrap_or(u64::MAX))
}

fn hooks() -> Option<(WindowList, Activate)> {
    HOOKS.with(|hooks| hooks.borrow().clone())
}

fn windows_now() -> Vec<WindowInfo> {
    hooks().map_or_else(Vec::new, |(windows, _)| windows())
}

/// Starts `id`. A plain start (`fresh` false, from the menu, a pin or Super+Alt+N) brings a single-window program's
/// window forward when it has one, and is ignored when the program was started within the last 3 s. A fresh start
/// (a new window, a middle click, Shift+click) always starts the program.
pub fn start(apps: &dyn AppsService, id: &AppId, fresh: bool) -> AdapterResult<Outcome> {
    let now = now_ms();
    let hint = apps.window_hint(id);
    let matcher = Matcher::new(&id.0, hint.as_ref().and_then(|h| h.wm_class.as_deref()));
    let windows = windows_now();
    if !fresh
        && hint.as_ref().is_some_and(|h| h.single)
        && let Some(window) = find_window(&windows, &matcher)
    {
        if let Some((_, activate)) = hooks() {
            activate(&window.id);
        }
        return Ok(Outcome::Shown);
    }
    if !fresh && STATE.with(|state| state.borrow().repeats(&id.0, now)) {
        return Ok(Outcome::Ignored);
    }
    apps.launch(id)?;
    STATE.with(|state| state.borrow_mut().note(&id.0, matcher, now, &windows));
    Ok(Outcome::Started)
}

/// The launches still waiting for their window, given the windows now. A launch ends here when its window has shown,
/// or after its wait is over, and is not listed again.
pub fn pending(windows: &[WindowInfo]) -> Vec<Launch> {
    let now = now_ms();
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        state.settle(now, windows);
        state.pending().to_vec()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use shell_adapter::{AdapterError, AppEntry, WindowHint};
    use shell_model::WorkspaceId;
    use std::sync::Mutex;

    /// Records the launches; a program can be told to refuse to start.
    #[derive(Default)]
    struct Apps {
        launched: Mutex<Vec<String>>,
        hint: Option<WindowHint>,
        refuse: bool,
    }

    impl AppsService for Apps {
        fn list_apps(&self) -> Vec<AppEntry> {
            Vec::new()
        }

        fn launch(&self, id: &AppId) -> AdapterResult<()> {
            if self.refuse {
                return Err(AdapterError::NotFound(id.0.clone()));
            }
            self.launched.lock().unwrap().push(id.0.clone());
            Ok(())
        }

        fn window_hint(&self, _id: &AppId) -> Option<WindowHint> {
            self.hint.clone()
        }
    }

    fn window(id: &str, app: &str) -> WindowInfo {
        WindowInfo {
            id: WindowId::from(id),
            title: String::new(),
            app_id: Some(AppId::from(app)),
            workspace_id: Some(WorkspaceId::from("1")),
            output_id: None,
            active: false,
            minimized: false,
            maximized: false,
            fullscreen: false,
        }
    }

    /// Installs the windows and records what is brought forward.
    fn install_with(
        windows: Vec<WindowInfo>,
    ) -> (Rc<RefCell<Vec<WindowInfo>>>, Rc<RefCell<Vec<String>>>) {
        let list = Rc::new(RefCell::new(windows));
        let shown = Rc::new(RefCell::new(Vec::new()));
        let (list_r, shown_w) = (Rc::clone(&list), Rc::clone(&shown));
        install(
            Rc::new(move || list_r.borrow().clone()),
            Rc::new(move |id: &WindowId| shown_w.borrow_mut().push(id.0.clone())),
        );
        (list, shown)
    }

    #[test]
    fn a_plain_start_waits_for_a_new_window_and_a_repeat_is_ignored() {
        let _ = install_with(vec![]);
        let apps = Apps::default();
        assert_eq!(
            start(&apps, &AppId::from("gedit"), false),
            Ok(Outcome::Started)
        );
        assert_eq!(
            start(&apps, &AppId::from("gedit"), false),
            Ok(Outcome::Ignored)
        );
        assert_eq!(apps.launched.lock().unwrap().as_slice(), ["gedit"]);
        let waiting = pending(&[]);
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].app, "gedit");
        // its window shows: the feedback ends
        assert!(pending(&[window("7", "gedit")]).is_empty());
    }

    #[test]
    fn a_fresh_start_always_starts_and_is_not_a_repeat() {
        let _ = install_with(vec![]);
        let apps = Apps::default();
        assert_eq!(
            start(&apps, &AppId::from("foot"), false),
            Ok(Outcome::Started)
        );
        assert_eq!(
            start(&apps, &AppId::from("foot"), true),
            Ok(Outcome::Started)
        );
        assert_eq!(apps.launched.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_single_window_program_is_brought_forward_and_nothing_starts() {
        let (_, shown) = install_with(vec![window("3", "org.gnome.gedit")]);
        let apps = Apps {
            hint: Some(WindowHint {
                single: true,
                wm_class: None,
            }),
            ..Apps::default()
        };
        assert_eq!(
            start(&apps, &AppId::from("gedit"), false),
            Ok(Outcome::Shown)
        );
        assert!(apps.launched.lock().unwrap().is_empty());
        assert_eq!(shown.borrow().as_slice(), ["3"]);
        // a new window, a middle click or Shift+click starts one anyway
        assert_eq!(
            start(&apps, &AppId::from("gedit"), true),
            Ok(Outcome::Started)
        );
        assert_eq!(apps.launched.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_single_window_program_without_a_window_starts() {
        let _ = install_with(vec![window("3", "foot")]);
        let apps = Apps {
            hint: Some(WindowHint {
                single: true,
                wm_class: None,
            }),
            ..Apps::default()
        };
        assert_eq!(
            start(&apps, &AppId::from("gedit"), false),
            Ok(Outcome::Started)
        );
        assert_eq!(apps.launched.lock().unwrap().as_slice(), ["gedit"]);
    }

    #[test]
    fn a_refused_start_waits_for_nothing() {
        let _ = install_with(vec![]);
        let apps = Apps {
            refuse: true,
            ..Apps::default()
        };
        assert!(start(&apps, &AppId::from("gone"), false).is_err());
        assert!(pending(&[]).is_empty());
        // and it is not a repeat for the next try
        let apps = Apps::default();
        assert_eq!(
            start(&apps, &AppId::from("gone"), false),
            Ok(Outcome::Started)
        );
    }

    #[test]
    fn several_programs_wait_at_once() {
        let _ = install_with(vec![]);
        let apps = Apps::default();
        start(&apps, &AppId::from("foot"), false).unwrap();
        start(&apps, &AppId::from("gedit"), false).unwrap();
        assert_eq!(pending(&[window("1", "gedit")]).len(), 1);
    }
}
