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
