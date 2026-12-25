//! The clock's month card: the days of a month in weeks, the ISO week numbers, the first day of the week (from the
//! locale's territory unless the person picks one) and the card's saved choices. Pure: the caller passes the days in;
//! no clock is read here. Days are counted from 1970-01-01 in the proleptic Gregorian calendar.

/// A day as a count from 1970-01-01 (negative before it).
pub type Day = i64;

/// The day of a date. `month` is 1 to 12; the caller keeps `day` inside the month.
pub fn day_of(year: i32, month: u32, day: u32) -> Day {
    // days_from_civil, Howard Hinnant's algorithm: years start on 1 March so the leap day is last
    let y = i64::from(if month <= 2 { year - 1 } else { year });
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (i64::from(month) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date of a day: (year, month, day).
pub fn date_of(day: Day) -> (i32, u32, u32) {
    // civil_from_days
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y as i32, m as u32, d as u32)
}

/// The same day of the month `months` away. When that month is shorter, its last day.
pub fn shift_month(day: Day, months: i32) -> Day {
    let (year, month, d) = date_of(day);
    let index = year * 12 + month as i32 - 1 + months;
    let (ny, nm) = (index.div_euclid(12), index.rem_euclid(12) as u32 + 1);
    day_of(ny, nm, d.min(days_in_month(ny, nm)))
}

/// The weekday of a day, Sunday 0 to Saturday 6. 1970-01-01 was a Thursday.
pub fn weekday(day: Day) -> u32 {
    (day + 4).rem_euclid(7) as u32
}

/// The number of days in a month.
pub fn days_in_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    (day_of(ny, nm, 1) - day_of(year, month, 1)) as u32
}

/// Whether a day is in the given month.
pub fn in_month(day: Day, year: i32, month: u32) -> bool {
    let (y, m, _) = date_of(day);
    y == year && m == month
}

/// The ISO 8601 week of a day. The week is the one of the Thursday of its Monday-to-Sunday week.
pub fn iso_week(day: Day) -> u32 {
    let thursday = day + 3 - i64::from(monday_index(day));
    let (year, _, _) = date_of(thursday);
    ((thursday - day_of(year, 1, 1)) / 7 + 1) as u32
}

/// Monday 0 to Sunday 6.
fn monday_index(day: Day) -> u32 {
    (weekday(day) + 6) % 7
}

/// The ISO week of a row of seven days that starts on `start` (whatever weekday that is). Each such row holds one
/// Thursday, and the week is that Thursday's.
pub fn row_week(start: Day) -> u32 {
    let to_thursday = (3 + 7 - monday_index(start)) % 7;
    iso_week(start + i64::from(to_thursday))
}

/// The first day shown in the month card: the start of the week (0 = Sunday) that holds the first of the month.
pub fn first_cell(year: i32, month: u32, first: u32) -> Day {
    let first_of_month = day_of(year, month, 1);
    let back = (weekday(first_of_month) + 7 - first % 7) % 7;
    first_of_month - i64::from(back)
}

/// The days of the card: six weeks of seven days, the weeks starting on `first` (0 = Sunday, 1 = Monday, ...).
pub fn grid(year: i32, month: u32, first: u32) -> [Day; 42] {
    let start = first_cell(year, month, first);
    let mut cells = [0; 42];
    for (i, cell) in cells.iter_mut().enumerate() {
        *cell = start + i as i64;
    }
    cells
}

/// Where the first day of the week is. The person may choose one; `Locale` takes it from the territory of the locale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FirstDay {
    #[default]
    Locale,
    Monday,
    Sunday,
    Saturday,
}

impl FirstDay {
    /// The next choice, for the button that cycles them.
    pub fn next(self) -> Self {
        match self {
            Self::Locale => Self::Monday,
            Self::Monday => Self::Sunday,
            Self::Sunday => Self::Saturday,
            Self::Saturday => Self::Locale,
        }
    }

    /// The word in the card and in the saved file.
    pub fn word(self) -> &'static str {
        match self {
            Self::Locale => "locale",
            Self::Monday => "monday",
            Self::Sunday => "sunday",
            Self::Saturday => "saturday",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        [Self::Locale, Self::Monday, Self::Sunday, Self::Saturday]
            .into_iter()
            .find(|c| c.word() == word)
    }

    /// The weekday the weeks start on (0 = Sunday). `territory` is the two letters of the locale's country, if known.
    pub fn start(self, territory: Option<&str>) -> u32 {
        match self {
            Self::Locale => territory_start(territory),
            Self::Monday => 1,
            Self::Sunday => 0,
            Self::Saturday => 6,
        }
    }
}

/// The two letters of the country in a locale name: `en_US.UTF-8` gives `US`, `zh_Hant_TW` gives `TW`, `C` gives none.
pub fn territory_of(locale: &str) -> Option<String> {
    let base = locale.split(['.', '@']).next()?;
    let part = base.rsplit('_').next()?;
    (base.contains('_') && part.len() == 2 && part.bytes().all(|b| b.is_ascii_uppercase()))
        .then(|| part.to_string())
}

/// The first weekday (0 = Sunday) from the answer of `locale first_weekday week-1stday`: a number counted from 1, and a
/// date (`19971130`) whose weekday that 1 stands for. `None` for anything else.
pub fn locale_week_start(answer: &str) -> Option<u32> {
    let mut lines = answer.lines().map(str::trim);
    let first: u32 = lines.next()?.parse().ok().filter(|n| (1..=7).contains(n))?;
    let base: u32 = lines.next()?.parse().ok().filter(|d| (19_000_101..=20_991_231).contains(d))?;
    let (month, day) = (base / 100 % 100, base % 100);
    let real = (1..=12).contains(&month) && (1..=31).contains(&day);
    real.then(|| (weekday(day_of((base / 10_000) as i32, month, day)) + first - 1) % 7)
}

/// The first weekday of a territory (0 = Sunday), for when the locale cannot be asked. Countries not listed start on Monday. A short list, not the full
/// locale database: a person who wants another day picks it on the card.
pub fn territory_start(territory: Option<&str>) -> u32 {
    match territory {
        Some("US" | "JP" | "BR" | "IL" | "MX" | "KR" | "TW" | "PH") => 0,
        Some("SA" | "AE" | "IR" | "AF") => 6,
        _ => 1,
    }
}

/// The card's saved choices: week numbers on or off, and the first day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Choices {
    pub week_numbers: bool,
    pub first: FirstDay,
}

/// What the card's file holds: `weeks=0|1` and `first=<word>`, one per line.
pub fn encode_choices(c: Choices) -> String {
    format!("weeks={}\nfirst={}\n", u8::from(c.week_numbers), c.first.word())
}

/// The saved choices. The file is read with a size limit; a line that is not understood keeps its default.
pub fn decode_choices(text: &str) -> Choices {
    let mut c = Choices::default();
    if text.len() > 256 {
        return c;
    }
    for line in text.lines() {
        match line.split_once('=') {
            Some(("weeks", "1")) => c.week_numbers = true,
            Some(("weeks", "0")) => c.week_numbers = false,
            Some(("first", word)) => c.first = FirstDay::parse(word).unwrap_or(c.first),
            _ => {}
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_day_is_read_from_the_locale() {
        assert_eq!(locale_week_start("1\n19971130\n"), Some(0), "en_US: Sunday");
        assert_eq!(locale_week_start("2\n19971130\n"), Some(1), "de_DE: Monday");
        assert_eq!(locale_week_start("1\n19971201\n"), Some(1), "counted from a Monday");
        assert_eq!(locale_week_start("7\n19971130\n"), Some(6));
        for bad in ["", "1", "8\n19971130", "1\n99999999", "x\ny", "0\n19971130", "1\n19971399"] {
            assert_eq!(locale_week_start(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_epoch_and_a_known_date() {
        assert_eq!(day_of(1970, 1, 1), 0);
        assert_eq!(date_of(0), (1970, 1, 1));
        assert_eq!(date_of(day_of(2026, 12, 25)), (2026, 12, 25));
        assert_eq!(weekday(day_of(2026, 12, 25)), 5, "Christmas 2026 is a Friday");
        assert_eq!(weekday(day_of(1969, 12, 31)), 3);
    }

    #[test]
    fn every_day_of_a_range_round_trips() {
        let mut day = day_of(1899, 1, 1);
        while day <= day_of(2101, 12, 31) {
            let (y, m, d) = date_of(day);
            assert_eq!(day_of(y, m, d), day);
            day += 1;
        }
    }

    #[test]
    fn leap_years_follow_the_century_rule() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2000, 2), 29);
        assert_eq!(days_in_month(2100, 2), 28);
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(2026, 12), 31);
        assert_eq!(days_in_month(2026, 4), 30);
    }

    #[test]
    fn iso_weeks_match_the_standard() {
        assert_eq!(iso_week(day_of(2024, 1, 1)), 1, "a Monday in week 1");
        assert_eq!(iso_week(day_of(2021, 1, 1)), 53, "a Friday in 2020's week 53");
        assert_eq!(iso_week(day_of(2026, 12, 28)), 53, "2026 starts on a Thursday, so it has 53 weeks");
        assert_eq!(iso_week(day_of(2026, 1, 1)), 1, "a Thursday is in week 1");
        assert_eq!(iso_week(day_of(2026, 12, 25)), 52);
    }

    #[test]
    fn a_row_takes_the_week_of_its_thursday() {
        // Sunday 2026-12-27 to Saturday 2027-01-02: its Thursday is 2026-12-31, week 53
        assert_eq!(row_week(day_of(2026, 12, 27)), 53);
        // Monday 2026-12-28 to Sunday 2027-01-03: the same week
        assert_eq!(row_week(day_of(2026, 12, 28)), 53);
        // Monday 2027-01-04: week 1 of 2027
        assert_eq!(row_week(day_of(2027, 1, 4)), 1);
    }

    #[test]
    fn the_grid_starts_on_the_chosen_day_and_holds_six_weeks() {
        // December 2026 starts on a Tuesday: a Monday-first grid starts on Monday 30 November
        let cells = grid(2026, 12, 1);
        assert_eq!(date_of(cells[0]), (2026, 11, 30));
        assert_eq!(date_of(cells[1]), (2026, 12, 1));
        assert_eq!(weekday(cells[0]), 1);
        // a Sunday-first grid starts on Sunday 29 November
        assert_eq!(date_of(grid(2026, 12, 0)[0]), (2026, 11, 29));
        // a month that starts on a Sunday, Sunday first: no days of the month before it
        assert_eq!(date_of(grid(2026, 11, 0)[0]), (2026, 11, 1));
        // every grid holds all of the month and runs on without a gap
        for first in 0..7 {
            let cells = grid(2026, 2, first);
            assert_eq!(cells.iter().filter(|d| in_month(**d, 2026, 2)).count(), 28);
            assert!(cells.windows(2).all(|w| w[1] == w[0] + 1));
            assert_eq!(weekday(cells[0]), first);
        }
    }

    #[test]
    fn the_first_day_comes_from_the_locale_unless_chosen() {
        assert_eq!(territory_of("en_US.UTF-8"), Some("US".to_string()));
        assert_eq!(territory_of("zh_Hant_TW"), Some("TW".to_string()));
        assert_eq!(territory_of("de_DE@euro"), Some("DE".to_string()));
        assert_eq!(territory_of("C"), None);
        assert_eq!(territory_of("en"), None);
        assert_eq!(territory_of("en_us"), None);
        assert_eq!(FirstDay::Locale.start(Some("US")), 0);
        assert_eq!(FirstDay::Locale.start(Some("DE")), 1);
        assert_eq!(FirstDay::Locale.start(None), 1);
        assert_eq!(FirstDay::Locale.start(Some("SA")), 6);
        assert_eq!(FirstDay::Monday.start(Some("US")), 1, "a choice wins over the locale");
        assert_eq!(FirstDay::Saturday.start(None), 6);
    }

    #[test]
    fn a_month_away_keeps_the_day_or_takes_the_last_of_a_shorter_month() {
        assert_eq!(date_of(shift_month(day_of(2026, 1, 31), 1)), (2026, 2, 28));
        assert_eq!(date_of(shift_month(day_of(2028, 1, 31), 1)), (2028, 2, 29));
        assert_eq!(date_of(shift_month(day_of(2026, 3, 31), -1)), (2026, 2, 28));
        assert_eq!(date_of(shift_month(day_of(2026, 1, 15), 12)), (2027, 1, 15));
        assert_eq!(date_of(shift_month(day_of(2026, 1, 15), -13)), (2024, 12, 15));
        assert_eq!(date_of(shift_month(day_of(2026, 6, 10), 0)), (2026, 6, 10));
    }

    #[test]
    fn the_first_day_cycles_and_reads_back() {
        let mut c = FirstDay::Locale;
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen.push(c.word());
            c = c.next();
        }
        assert_eq!(seen, ["locale", "monday", "sunday", "saturday"]);
        assert_eq!(c, FirstDay::Locale);
        assert_eq!(FirstDay::parse("sunday"), Some(FirstDay::Sunday));
        assert_eq!(FirstDay::parse("Sunday"), None);
    }

    #[test]
    fn choices_round_trip_and_bad_text_keeps_the_defaults() {
        let c = Choices { week_numbers: true, first: FirstDay::Sunday };
        assert_eq!(decode_choices(&encode_choices(c)), c);
        assert_eq!(decode_choices(""), Choices::default());
        assert_eq!(decode_choices("weeks=yes\nfirst=friday\n"), Choices::default());
        assert_eq!(decode_choices("weeks=1\nfirst=bogus\n").first, FirstDay::Locale);
        let long = "x".repeat(300);
        assert_eq!(decode_choices(&format!("weeks=1\n{long}")), Choices::default(), "a file this long is not read");
    }
}
