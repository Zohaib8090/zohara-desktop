//! Marks on the taskbar's buttons: a count badge, a thin progress line and an attention mark. The programs send their
//! launcher state over the session bus, and the compositor lists the windows that asked for attention. Both are text
//! from programs, so the lengths here are capped and the values checked. Pure logic, no display and no bus.

/// Most programs kept with a badge; past this the oldest is dropped.
pub const MOST_BADGES: usize = 64;
/// Most windows kept as asking for attention.
pub const MOST_ATTENTION: usize = 16;
/// The longest program name, window title or bus name kept.
pub const MOST_NAME: usize = 256;
/// The largest count shown as a number; above it the badge says `99+`.
pub const MOST_COUNT: i64 = 99;

/// What a program shows on its button, as it asked for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Badge {
    /// The count shown, when there is one to show (the count is 1 or more and the program shows it).
    pub count: Option<i64>,
    /// The progress line, 0 to 1, when the program shows one.
    pub progress: Option<f64>,
    /// The program asked for attention on its launcher entry.
    pub urgent: bool,
}

/// The marks the taskbar draws: each program's badge, and each window that asked for attention, as its program id
/// and its title.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TaskMarks {
    pub badges: Vec<(String, Badge)>,
    pub attention: Vec<(String, String)>,
    /// The windows of other desktops, which the task list leaves out (`[windows] taskbar_this_desktop`).
    pub elsewhere: Vec<(String, String)>,
}

/// Most windows of other desktops kept.
pub const MOST_ELSEWHERE: usize = 64;

/// Takes out of `windows` one window for each (program id, title) listed as on another desktop. `name` gives a window's
/// program id and title, or `None` for one that cannot be elsewhere (the window in use, which may have the same name as
/// one that is). A line that matches nothing takes nothing.
pub fn drop_elsewhere<T>(windows: &mut Vec<T>, list: &[(String, String)], name: impl Fn(&T) -> Option<(&str, &str)>) {
    for (app, title) in list {
        let found = windows.iter().position(|w| name(w).is_some_and(|(a, t)| a == app && shown_title(t) == *title));
        if let Some(at) = found {
            windows.remove(at);
        }
    }
}

/// The text of a count badge: `None` for nothing to show (zero or less), `99+` above 99.
pub fn count_text(count: i64) -> Option<String> {
    match count {
        n if n <= 0 => None,
        n if n > MOST_COUNT => Some(format!("{MOST_COUNT}+")),
        n => Some(n.to_string()),
    }
}

/// A progress value from a program: 0 to 1, or `None` when it is not a number.
pub fn progress_of(value: f64) -> Option<f64> {
    value.is_finite().then(|| value.clamp(0.0, 1.0))
}

/// A window title as the compositor lists it: control characters (a line break, a tab) become spaces, at most `MOST_NAME`
/// characters. Spaces at the ends are kept, so that the title compares as the window's own.
pub fn shown_title(title: &str) -> String {
    title.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MOST_NAME).collect()
}

/// The text with its control characters taken out, at most `most` characters long.
pub fn bounded(text: &str, most: usize) -> String {
    text.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(most)
        .collect()
}

/// Whether a program's launcher name (`firefox.desktop`, `org.mozilla.firefox`) is the window's program id. The name
/// is compared without `.desktop`, in full or by its last part, as the program list does.
pub fn same_program(name: &str, app_id: &str) -> bool {
    let plain = |s: &str| s.trim().trim_end_matches(".desktop").to_ascii_lowercase();
    let (name, app_id) = (plain(name), plain(app_id));
    if name.is_empty() || app_id.is_empty() {
        return false;
    }
    let last = |s: &str| s.rsplit('.').next().unwrap_or(s).to_owned();
    name == app_id || last(&name) == last(&app_id)
}

/// The badge of the window's program, the first one found.
pub fn badge_for<'a>(marks: &'a TaskMarks, app_id: &str) -> Option<&'a Badge> {
    marks
        .badges
        .iter()
        .find(|(name, _)| same_program(name, app_id))
        .map(|(_, badge)| badge)
}

/// Whether a window asks for attention: its own request (the program id and title, as the compositor lists them), or
/// its program's launcher entry is marked urgent.
pub fn attention_for(marks: &TaskMarks, app_id: &str, title: &str) -> bool {
    let shown = shown_title(title);
    let asked = marks
        .attention
        .iter()
        .any(|(app, listed)| app == app_id && *listed == shown);
    asked || badge_for(marks, app_id).is_some_and(|badge| badge.urgent)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn badge(count: Option<i64>, progress: Option<f64>, urgent: bool) -> Badge {
        Badge {
            count,
            progress,
            urgent,
        }
    }

    #[test]
    fn counts_are_numbers_up_to_99_and_99_plus_above() {
        assert_eq!(count_text(0), None);
        assert_eq!(count_text(-3), None);
        assert_eq!(count_text(1).as_deref(), Some("1"));
        assert_eq!(count_text(99).as_deref(), Some("99"));
        assert_eq!(count_text(100).as_deref(), Some("99+"));
        assert_eq!(count_text(i64::MAX).as_deref(), Some("99+"));
    }

    #[test]
    fn a_window_listed_elsewhere_takes_out_one_window_of_that_name_only() {
        let windows = || vec![("foot", "sh"), ("foot", "sh"), ("", "none")];
        let dropped = |list: &[(String, String)]| {
            let mut w = windows();
            drop_elsewhere(&mut w, list, |w| Some((w.0, w.1)));
            w
        };
        let line = |a: &str, t: &str| (a.to_owned(), t.to_owned());
        assert_eq!(dropped(&[]), windows(), "an empty list keeps all");
        assert_eq!(dropped(&[line("foot", "sh")]), vec![("foot", "sh"), ("", "none")]);
        assert_eq!(dropped(&[line("foot", "other"), line("x", "sh")]), windows(), "an unknown line drops nothing");
        assert_eq!(dropped(&[line("", "none")]), vec![("foot", "sh"), ("foot", "sh")], "a window with no program id");
        let long = "t".repeat(MOST_NAME + 40);
        let mut w = vec![("a", long.as_str())];
        drop_elsewhere(&mut w, &[line("a", &shown_title(&long))], |w| Some((w.0, w.1)));
        assert!(w.is_empty(), "a long title matches as it is shown");
        // two of one name, the first in use: the other one is the one elsewhere
        let mut w = vec![("foot", true), ("foot", false)];
        drop_elsewhere(&mut w, &[line("foot", "sh")], |w| (!w.1).then_some((w.0, "sh")));
        assert_eq!(w, vec![("foot", true)]);
    }

    #[test]
    fn progress_is_a_fraction_and_not_a_nan() {
        assert_eq!(progress_of(f64::NAN), None);
        assert_eq!(progress_of(f64::INFINITY), None);
        assert_eq!(progress_of(-1.0), Some(0.0));
        assert_eq!(progress_of(2.0), Some(1.0));
        assert_eq!(progress_of(0.25), Some(0.25));
    }

    #[test]
    fn text_from_a_program_loses_its_control_characters_and_length() {
        assert_eq!(bounded("  a\nb\tc  ", 10), "abc");
        assert_eq!(bounded("abcdef", 3), "abc");
        assert_eq!(bounded("", 3), "");
    }

    #[test]
    fn a_launcher_name_is_the_program_id_or_its_last_part() {
        assert!(same_program("firefox.desktop", "firefox"));
        assert!(same_program("firefox.desktop", "org.mozilla.firefox"));
        assert!(same_program("org.telegram.desktop", "org.telegram.desktop"));
        assert!(same_program("Thunderbird.desktop", "thunderbird"));
        assert!(!same_program("firefox.desktop", "fire"));
        assert!(!same_program("", "firefox"));
        assert!(!same_program("firefox", ""));
    }

    #[test]
    fn the_badge_of_a_window_is_its_programs() {
        let marks = TaskMarks {
            badges: vec![("thunderbird.desktop".into(), badge(Some(3), None, false))],
            attention: vec![],
            ..Default::default()
        };
        assert_eq!(
            badge_for(&marks, "org.mozilla.thunderbird").and_then(|b| b.count),
            Some(3)
        );
        assert!(badge_for(&marks, "firefox").is_none());
    }

    #[test]
    fn a_window_that_asked_for_attention_is_marked_until_it_is_gone_from_the_list() {
        let marks = TaskMarks {
            badges: vec![],
            attention: vec![("firefox".into(), "Mail".into())],
            ..Default::default()
        };
        assert!(attention_for(&marks, "firefox", "Mail"));
        assert!(
            !attention_for(&marks, "firefox", "Other"),
            "only that window, not the program"
        );
        assert!(!attention_for(&TaskMarks::default(), "firefox", "Mail"));
    }

    #[test]
    fn a_title_with_a_line_break_matches_its_listed_form() {
        let marks = TaskMarks { badges: vec![], attention: vec![("firefox".into(), shown_title("Mail\nNew "))], ..Default::default() };
        assert!(attention_for(&marks, "firefox", "Mail\nNew "));
        assert!(!attention_for(&marks, "firefox", "Mail New"), "the spaces at the end are part of it");
    }

    #[test]
    fn an_urgent_launcher_entry_marks_its_windows() {
        let marks = TaskMarks {
            badges: vec![("firefox.desktop".into(), badge(None, None, true))],
            attention: vec![],
            ..Default::default()
        };
        assert!(attention_for(&marks, "org.mozilla.firefox", "any"));
    }
}
