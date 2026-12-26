//! Which window belongs to the program that sent a notification, so that a click on its card can bring that window
//! forward. Nothing is started here: a program that is not running has no window and is not launched.

/// A launcher name or a window's program id as they are compared: lower case, without `.desktop`.
fn plain(name: &str) -> String {
    name.trim().trim_end_matches(".desktop").to_ascii_lowercase()
}

/// The last dot-separated part: `nautilus` for `org.gnome.Nautilus`.
fn last(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// Two names that are both not empty and equal. An empty name never matches anything.
fn same(a: &str, b: &str) -> bool {
    !a.is_empty() && a == b
}

/// The window of the program that sent a notification, from `windows` (each with its program id, as the compositor
/// lists them, oldest first). Tried in order, and the most recent window wins within each step:
///
/// 1. the `desktop-entry` hint equals the program id, ignoring case and `.desktop`;
/// 2. the last dot-separated part of the two is equal (`org.gnome.Nautilus` and `nautilus`);
/// 3. the program's name equals the program id, or its last part.
pub fn window_for<T: Clone>(entry: &str, app: &str, windows: &[(T, &str)]) -> Option<T> {
    let entry = plain(entry);
    let app = plain(app);
    let ids: Vec<(&T, String)> = windows.iter().map(|(window, id)| (window, plain(id))).collect();
    let found = |step: usize| {
        ids.iter().rev().find(|(_, id)| match step {
            0 => same(id, &entry),
            1 => same(last(id), last(&entry)),
            _ => same(id, &app) || same(last(id), &app),
        })
    };
    (0..3).find_map(|step| found(step).map(|(window, _)| (*window).clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAUTILUS: &str = "org.gnome.Nautilus";

    #[test]
    fn the_entry_matches_the_program_id_ignoring_case_and_the_suffix() {
        let windows = [(1, "other"), (2, NAUTILUS)];
        assert_eq!(window_for("org.gnome.nautilus.desktop", "", &windows), Some(2));
        assert_eq!(window_for("ORG.GNOME.NAUTILUS", "", &windows), Some(2));
    }

    #[test]
    fn the_last_part_matches_when_the_full_names_differ() {
        let windows = [(1, NAUTILUS)];
        assert_eq!(window_for("nautilus", "", &windows), Some(1));
        assert_eq!(window_for("nautilus.desktop", "Files", &windows), Some(1));
        let short = [(7, "nautilus")];
        assert_eq!(window_for("org.gnome.Nautilus", "", &short), Some(7));
    }

    #[test]
    fn the_program_name_matches_when_no_entry_does() {
        let windows = [(1, NAUTILUS), (2, "kitty")];
        assert_eq!(window_for("", "Nautilus", &windows), Some(1));
        assert_eq!(window_for("missing", "kitty", &windows), Some(2));
    }

    #[test]
    fn no_match_gives_none() {
        let windows = [(1, NAUTILUS)];
        assert_eq!(window_for("firefox", "Firefox", &windows), None);
        assert_eq!(window_for("", "", &windows), None);
        assert_eq!(window_for("x", "y", &[] as &[(u32, &str)]), None);
    }

    #[test]
    fn empty_strings_never_match_anything() {
        let windows = [(1, ""), (2, "."), (3, ".desktop")];
        assert_eq!(window_for("", "", &windows), None);
        assert_eq!(window_for("", "x", &windows), None);
        assert_eq!(window_for(".desktop", "", &windows), None);
    }

    #[test]
    fn an_earlier_step_beats_a_later_window_that_matches_only_later() {
        // the exact entry is on the older window, the last-part match is on the newer one
        let windows = [(1, NAUTILUS), (2, "nautilus")];
        assert_eq!(window_for(NAUTILUS, "Nautilus", &windows), Some(1));
    }

    #[test]
    fn the_most_recent_of_the_matches_wins() {
        let windows = [(1, NAUTILUS), (2, "elsewhere"), (3, NAUTILUS)];
        assert_eq!(window_for(NAUTILUS, "", &windows), Some(3));
    }
}
