//! Which programs the person starts, for "Recommended" in the start menu: a program used often and lately comes first.
//! Each start counts one, and what was counted is worth half as much a week later. Pure, so that the order can be tested
//! without a clock. Times are seconds since 1970.

/// What a start is worth halves in this time: a week.
const HALF_LIFE: f64 = 7.0 * 24.0 * 3600.0;
/// Most programs remembered; the one worth least goes first.
const MOST: usize = 200;
/// The longest program id remembered, in bytes.
const MOST_ID: usize = 256;

#[derive(Debug, Clone, PartialEq)]
struct One {
    app: String,
    /// what its starts were worth at `last`
    worth: f64,
    last: u64,
}

impl One {
    fn worth_at(&self, now: u64) -> f64 {
        self.worth * 0.5_f64.powf(now.saturating_sub(self.last) as f64 / HALF_LIFE)
    }
}

/// The programs started so far.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Used(Vec<One>);

impl Used {
    /// Counts one start of `app` at `now`.
    pub fn note(&mut self, app: &str, now: u64) {
        if app.is_empty() || app.len() > MOST_ID || app.chars().any(char::is_control) {
            return;
        }
        // a clock that was wrong and ran ahead must not keep a program first for ever
        for one in &mut self.0 {
            one.last = one.last.min(now);
        }
        match self.0.iter_mut().find(|o| o.app == app) {
            Some(one) => {
                one.worth = one.worth_at(now) + 1.0;
                one.last = now;
            }
            None => self.0.push(One { app: app.to_owned(), worth: 1.0, last: now }),
        }
        if self.0.len() > MOST {
            let ranked = self.sorted(now);
            self.0 = ranked.into_iter().take(MOST).cloned().collect();
        }
    }

    fn sorted(&self, now: u64) -> Vec<&One> {
        let mut all: Vec<&One> = self.0.iter().collect();
        all.sort_by(|a, b| {
            b.worth_at(now)
                .total_cmp(&a.worth_at(now))
                .then(b.last.cmp(&a.last))
                .then_with(|| a.app.cmp(&b.app))
        });
        all
    }

    /// The programs, the one worth most at `now` first.
    pub fn ranked(&self, now: u64) -> Vec<String> {
        self.sorted(now).into_iter().map(|o| o.app.clone()).collect()
    }

    /// The file's text: a line for each program, `worth last id`.
    pub fn to_text(&self) -> String {
        self.0
            .iter()
            .map(|o| format!("{:.4} {} {}\n", o.worth, o.last, o.app))
            .collect()
    }

    /// Reads the file's text. A line that makes no sense is left out.
    pub fn parse(text: &str) -> Self {
        let mut found: Vec<One> = Vec::new();
        for line in text.lines() {
            let mut words = line.splitn(3, ' ');
            let (Some(worth), Some(last), Some(app)) = (words.next(), words.next(), words.next()) else {
                continue;
            };
            let (Ok(worth), Ok(last)) = (worth.parse::<f64>(), last.parse::<u64>()) else {
                continue;
            };
            let bad = app.is_empty() || app.len() > MOST_ID || app.chars().any(char::is_control);
            if bad || !worth.is_finite() || worth < 0.0 || found.iter().any(|o| o.app == app) {
                continue;
            }
            found.push(One { app: app.to_owned(), worth, last });
            if found.len() == MOST {
                break;
            }
        }
        Self(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 24 * 3600;
    const NOW: u64 = 1_800_000_000;

    #[test]
    fn the_program_started_most_comes_first() {
        let mut used = Used::default();
        for app in ["mail", "browser", "browser", "files"] {
            used.note(app, NOW);
        }
        assert_eq!(used.ranked(NOW)[0], "browser");
        assert_eq!(used.ranked(NOW).len(), 3);
    }

    #[test]
    fn of_two_started_as_often_the_later_one_comes_first() {
        let mut used = Used::default();
        used.note("mail", NOW);
        used.note("files", NOW + 60);
        assert_eq!(used.ranked(NOW + 60), ["files", "mail"]);
    }

    #[test]
    fn what_was_used_long_ago_gives_way_to_what_is_used_now() {
        let mut used = Used::default();
        for _ in 0..5 {
            used.note("old", NOW);
        }
        used.note("new", NOW + 28 * DAY);
        assert_eq!(used.ranked(NOW + 28 * DAY), ["new", "old"]);
    }

    #[test]
    fn a_clock_that_ran_ahead_does_not_keep_a_program_first() {
        let mut used = Used::default();
        used.note("ahead", NOW + 3650 * DAY);
        used.note("now", NOW);
        for _ in 0..2 {
            used.note("now", NOW + 21 * DAY);
        }
        assert_eq!(used.ranked(NOW + 21 * DAY), ["now", "ahead"]);
    }

    #[test]
    fn the_file_gives_back_what_was_written() {
        let mut used = Used::default();
        used.note("org.kde.dolphin", NOW);
        used.note("a program with spaces", NOW);
        used.note("org.kde.dolphin", NOW);
        assert_eq!(Used::parse(&used.to_text()), used);
    }

    #[test]
    fn damaged_lines_are_left_out() {
        let text = "1.0 5 good\nnan 5 a\ninf 5 b\n-1 5 c\n1.0 x d\n1.0 5\n1.0 5 \n\n2.0 9 good\n1.5 7 fine\n";
        assert_eq!(Used::parse(text).ranked(9), ["fine", "good"]);
    }

    #[test]
    fn only_so_many_are_kept_and_strange_names_are_not() {
        let mut used = Used::default();
        used.note("", NOW);
        used.note("a\nb", NOW);
        used.note(&"x".repeat(MOST_ID + 1), NOW);
        assert!(used.ranked(NOW).is_empty());
        used.note("kept", NOW);
        used.note("kept", NOW);
        for i in 0..MOST + 20 {
            used.note(&format!("p{i}"), NOW + 1 + i as u64);
        }
        let ranked = used.ranked(NOW + 1000);
        assert_eq!(ranked.len(), MOST);
        assert_eq!(ranked[0], "kept");
    }
}
