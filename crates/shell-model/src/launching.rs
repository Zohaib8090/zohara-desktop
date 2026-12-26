//! Launch feedback, as pure state: which programs were started from the shell and have not shown their window yet,
//! and when a plain launch of a program is a repeat. The caller gives the time in milliseconds and the windows as
//! they are now; nothing here reads a clock or talks to the compositor.

use crate::WindowInfo;

/// How long a started program may take to show a window. Then the feedback ends without a word.
pub const WAIT_MS: u64 = 10_000;
/// A plain launch of the same program within this time after the last one is ignored.
pub const REPEAT_MS: u64 = 3_000;

/// Decides whether a window belongs to the program that was started. The window's app id matches when it is the
/// desktop id, the StartupWMClass, or has the same last dotted part as either (`org.mozilla.firefox` is `firefox`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Matcher {
    desktop: String,
    wm_class: Option<String>,
}

impl Matcher {
    pub fn new(desktop_id: &str, wm_class: Option<&str>) -> Self {
        Self {
            desktop: desktop_id.to_ascii_lowercase(),
            wm_class: wm_class
                .filter(|c| !c.is_empty())
                .map(str::to_ascii_lowercase),
        }
    }

    /// Whether a window is surely the program's, so that it may be brought forward instead of a start: the same names,
    /// or the same last part where one side has no dots (`firefox` and `org.mozilla.firefox`). Two dotted names that
    /// only end alike (`org.gnome.Settings` and `org.zohara.Settings`) are two programs.
    pub fn owns(&self, app_id: &str) -> bool {
        let app = app_id.to_ascii_lowercase();
        self.matches(&app)
            && (app == self.desktop
                || self.wm_class.as_deref() == Some(app.as_str())
                || !app.contains('.')
                || !self.desktop.contains('.'))
    }

    /// True when an app id (of a window) is the program's.
    pub fn matches(&self, app_id: &str) -> bool {
        let app = app_id.to_ascii_lowercase();
        if app.is_empty() {
            return false;
        }
        app == self.desktop
            || self.wm_class.as_deref() == Some(app.as_str())
            || last_part(&app) == last_part(&self.desktop)
    }
}

fn last_part(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// The first window of the program, if any: the one a single-window program is brought forward to.
pub fn find_window<'a>(windows: &'a [WindowInfo], matcher: &Matcher) -> Option<&'a WindowInfo> {
    windows
        .iter()
        .find(|w| matcher.owns(w.app_id.as_ref().map_or("", |a| a.0.as_str())))
}

/// One started program that has not shown its window yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    /// The desktop id the program was started by.
    pub app: String,
    pub matcher: Matcher,
    /// The windows that were there when it started: only a window that is not among them counts as its new window.
    pub seen: Vec<String>,
    since_ms: u64,
}

/// Every launch still waiting, and the last time each program was started.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Launching {
    pending: Vec<Launch>,
    last: Vec<(String, u64)>,
}

impl Launching {
    /// True when a plain launch of `app` now would repeat one started within `REPEAT_MS`.
    pub fn repeats(&self, app: &str, now_ms: u64) -> bool {
        self.last
            .iter()
            .any(|(a, at)| a == app && now_ms.saturating_sub(*at) < REPEAT_MS)
    }

    /// Records that `app` was started now, and waits for its new window.
    pub fn note(&mut self, app: &str, matcher: Matcher, now_ms: u64, windows: &[WindowInfo]) {
        let seen = windows.iter().map(|w| w.id.0.clone()).collect();
        // a bar without a task list never settles them
        self.pending
            .retain(|p| now_ms.saturating_sub(p.since_ms) < WAIT_MS);
        self.pending.push(Launch {
            app: app.to_owned(),
            matcher,
            seen,
            since_ms: now_ms,
        });
        self.last.retain(|(a, _)| a != app);
        self.last.push((app.to_owned(), now_ms));
    }

    /// Ends each launch whose new window has shown, and each that has waited `WAIT_MS`. Old repeat times are dropped.
    pub fn settle(&mut self, now_ms: u64, windows: &[WindowInfo]) {
        self.last
            .retain(|(_, at)| now_ms.saturating_sub(*at) < REPEAT_MS);
        self.pending.retain(|p| {
            let expired = now_ms.saturating_sub(p.since_ms) >= WAIT_MS;
            let arrived = windows.iter().any(|w| {
                !p.seen.contains(&w.id.0)
                    && p.matcher
                        .matches(w.app_id.as_ref().map_or("", |a| a.0.as_str()))
            });
            !expired && !arrived
        });
    }

    /// The launches still waiting, in the order they started.
    pub fn pending(&self) -> &[Launch] {
        &self.pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AppId, WindowId};

    fn window(id: &str, app: &str) -> WindowInfo {
        WindowInfo {
            id: WindowId::from(id),
            title: String::new(),
            app_id: Some(AppId::from(app)),
            workspace_id: None,
            output_id: None,
            active: false,
            minimized: false,
            maximized: false,
            fullscreen: false,
        }
    }

    #[test]
    fn a_window_of_the_program_matches_by_id_class_or_last_part() {
        let firefox = Matcher::new("firefox", None);
        assert!(firefox.matches("firefox"));
        assert!(firefox.matches("org.mozilla.firefox"));
        assert!(firefox.matches("Firefox"));
        assert!(!firefox.matches("foot"));
        assert!(!firefox.matches(""));
        let slow = Matcher::new("org.zohara.slow", Some("SlowWin"));
        assert!(slow.matches("slowwin"));
        assert!(slow.matches("org.zohara.slow"));
        assert!(slow.matches("other.slow"));
        assert!(!slow.matches("org.zohara.fast"));
    }

    #[test]
    fn only_a_new_window_ends_a_launch() {
        let mut state = Launching::default();
        let old = [window("1", "foot")];
        state.note("foot", Matcher::new("foot", None), 0, &old);
        // the old window is not the program's new one, and a window of another program is not either
        state.settle(100, &[window("1", "foot"), window("2", "gedit")]);
        assert_eq!(state.pending().len(), 1);
        state.settle(200, &[window("1", "foot"), window("3", "foot")]);
        assert!(state.pending().is_empty());
    }

    #[test]
    fn a_launch_ends_without_a_window_after_ten_seconds() {
        let mut state = Launching::default();
        state.note("slow", Matcher::new("slow", None), 1_000, &[]);
        state.settle(1_000 + WAIT_MS - 1, &[]);
        assert_eq!(state.pending().len(), 1);
        state.settle(1_000 + WAIT_MS, &[]);
        assert!(state.pending().is_empty());
    }

    #[test]
    fn a_plain_repeat_is_refused_for_three_seconds_only() {
        let mut state = Launching::default();
        state.note("foot", Matcher::new("foot", None), 0, &[]);
        assert!(state.repeats("foot", REPEAT_MS - 1));
        assert!(!state.repeats("foot", REPEAT_MS));
        assert!(!state.repeats("gedit", 1));
    }

    #[test]
    fn several_launches_wait_together_and_end_apart() {
        let mut state = Launching::default();
        state.note("foot", Matcher::new("foot", None), 0, &[]);
        state.note("gedit", Matcher::new("gedit", None), 10, &[]);
        state.settle(20, &[window("9", "gedit")]);
        let left: Vec<&str> = state.pending().iter().map(|p| p.app.as_str()).collect();
        assert_eq!(left, vec!["foot"]);
    }

    #[test]
    fn a_program_that_only_ends_alike_is_not_brought_forward() {
        let windows = [window("1", "org.zohara.Settings")];
        assert!(find_window(&windows, &Matcher::new("org.gnome.Settings", None)).is_none());
        assert!(find_window(&windows, &Matcher::new("settings", None)).is_some());
        assert!(find_window(&windows, &Matcher::new("org.zohara.settings", None)).is_some());
        let windows = [window("1", "settings")];
        assert!(find_window(&windows, &Matcher::new("org.gnome.Settings", None)).is_some());
    }

    #[test]
    fn find_window_takes_the_first_of_the_program() {
        let windows = [
            window("1", "gedit"),
            window("2", "org.gnome.gedit"),
            window("3", "gedit"),
        ];
        let found = find_window(&windows, &Matcher::new("gedit", None)).map(|w| w.id.0.clone());
        assert_eq!(found.as_deref(), Some("1"));
        assert!(find_window(&windows, &Matcher::new("foot", None)).is_none());
    }
}
