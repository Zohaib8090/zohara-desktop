//! The taskbar's programs in the order Super+1 to Super+9 number them: the pinned programs first, in the preset's order,
//! then the other running programs, in the order of their windows. Pure, so that the order can be tested without a screen.

/// One program of the taskbar: started when it is pinned and not running, shown when it runs (by its app id).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Program {
    Launch(String),
    Show(String),
}

/// The programs in order. `pinned` is the preset's list; `running` the app id of each window, in window order ("" when
/// unknown, which is no program). A program that runs is listed once, at its first window or its pin.
pub fn program_order(pinned: &[String], running: &[&str]) -> Vec<Program> {
    let is_running = |app: &str| running.contains(&app);
    let mut order: Vec<Program> = Vec::new();
    for app in pinned {
        if order.iter().any(|p| matches!(p, Program::Launch(a) | Program::Show(a) if a == app)) {
            continue;
        }
        order.push(if is_running(app) {
            Program::Show(app.clone())
        } else {
            Program::Launch(app.clone())
        });
    }
    for app in running {
        let known = !app.is_empty() && !pinned.iter().any(|p| p == app);
        if known && !order.iter().any(|p| matches!(p, Program::Show(a) if a == app)) {
            order.push(Program::Show((*app).to_owned()));
        }
    }
    order
}

/// The program that the key number `n` (from 1) means, if there is one.
pub fn nth(order: &[Program], n: usize) -> Option<&Program> {
    n.checked_sub(1).and_then(|at| order.get(at))
}

/// The window the wheel goes to from the one in use: the next one in the bar's order (`forward`) or the one before, round
/// the ends. With none of them in use it starts at the first, or the last going back. None for an empty bar.
pub fn next_window<'a, T: PartialEq>(order: &'a [T], active: Option<&T>, forward: bool) -> Option<&'a T> {
    let n = order.len();
    let at = match active.and_then(|a| order.iter().position(|w| w == a)) {
        Some(at) if forward => (at + 1) % n,
        Some(at) => (at + n - 1) % n,
        None if forward => 0,
        None => n.checked_sub(1)?,
    };
    order.get(at)
}

/// Puts the window in use at the front of the windows last used, and forgets those that are gone.
pub fn note_used<T: PartialEq + Clone>(recent: &mut Vec<T>, open: &[T], active: Option<&T>) {
    recent.retain(|w| open.contains(w) && Some(w) != active);
    if let Some(active) = active {
        recent.insert(0, active.clone());
    }
}

/// Of one program's windows, the one used most lately; the first where none has been.
pub fn latest<'a, T: PartialEq>(recent: &[T], windows: &'a [T]) -> Option<&'a T> {
    recent.iter().find_map(|r| windows.iter().find(|w| *w == r)).or_else(|| windows.first())
}

/// The line the shell's control socket carries for the key number `n` (from 1): `taskbar 3`.
pub fn line(n: u8) -> String {
    format!("taskbar {n}")
}

/// The key number that a line from the socket asks for, when it is one (1 to 9).
pub fn parse_line(line: &str) -> Option<usize> {
    let mut words = line.split_whitespace();
    if words.next()? != "taskbar" {
        return None;
    }
    let n: usize = words.next()?.parse().ok()?;
    (words.next().is_none() && (1..=9).contains(&n)).then_some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_goes_round_the_windows_in_order() {
        let order = [1, 2, 3];
        assert_eq!(next_window(&order, Some(&1), true), Some(&2));
        assert_eq!(next_window(&order, Some(&3), true), Some(&1));
        assert_eq!(next_window(&order, Some(&1), false), Some(&3));
        assert_eq!(next_window(&order, None, true), Some(&1));
        assert_eq!(next_window(&order, Some(&9), false), Some(&3), "the one in use has no button");
        assert_eq!(next_window(&[7], Some(&7), true), Some(&7));
        assert_eq!(next_window::<i32>(&[], None, true), None);
        assert_eq!(next_window::<i32>(&[], None, false), None);
    }

    #[test]
    fn the_group_brings_the_window_used_last() {
        let mut recent = Vec::new();
        for active in [1, 3, 2] {
            note_used(&mut recent, &[1, 2, 3], Some(&active));
        }
        assert_eq!(recent, [2, 3, 1]);
        assert_eq!(latest(&recent, &[1, 3]), Some(&3));
        note_used(&mut recent, &[1, 2], None);
        assert_eq!(recent, [2, 1], "closed windows are forgotten");
        assert_eq!(latest(&[], &[4, 5]), Some(&4));
        assert_eq!(latest::<i32>(&recent, &[]), None);
    }

    #[test]
    fn the_key_lines_are_read_for_one_to_nine_only() {
        assert_eq!(parse_line(&line(3)), Some(3));
        assert_eq!(parse_line("taskbar 9\n"), Some(9));
        assert_eq!(parse_line("taskbar 0"), None);
        assert_eq!(parse_line("taskbar 10"), None);
        assert_eq!(parse_line("taskbar"), None);
        assert_eq!(parse_line("taskbar 2 now"), None);
        assert_eq!(parse_line("toggle taskbar 2"), None);
        assert_eq!(parse_line("start-menu"), None);
    }

    fn show(app: &str) -> Program {
        Program::Show(app.to_owned())
    }

    fn launch(app: &str) -> Program {
        Program::Launch(app.to_owned())
    }

    #[test]
    fn pinned_programs_come_first_and_a_running_one_is_shown_not_started() {
        let pinned = vec!["files".to_owned(), "browser".to_owned()];
        let order = program_order(&pinned, &["term", "browser"]);
        assert_eq!(order, vec![launch("files"), show("browser"), show("term")]);
    }

    #[test]
    fn a_program_with_many_windows_is_one_program() {
        let order = program_order(&[], &["term", "term", "mail"]);
        assert_eq!(order, vec![show("term"), show("mail")]);
    }

    #[test]
    fn unknown_programs_and_repeated_pins_are_not_listed_twice() {
        let pinned = vec!["a".to_owned(), "a".to_owned()];
        assert_eq!(program_order(&pinned, &["", ""]), vec![launch("a")]);
    }

    #[test]
    fn nth_counts_from_one() {
        let order = program_order(&["a".to_owned()], &["b"]);
        assert_eq!(nth(&order, 1), Some(&launch("a")));
        assert_eq!(nth(&order, 2), Some(&show("b")));
        assert_eq!(nth(&order, 3), None);
        assert_eq!(nth(&order, 0), None);
    }
}
