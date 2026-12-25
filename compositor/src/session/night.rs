//! Night light: warmer colours, made by the graphics card's colour table on the way to the screen. It costs nothing to
//! draw and screenshots keep their true colours. A card without such a table (the virtual machine's) cannot do it.
//!
//! The night light is on by hand (Super+N), or by a schedule: from a time to a time, or from sunset to sunrise. A
//! scheduled change fades over a minute; a change by hand fades in a second. The hand choice holds until the next
//! scheduled change.

use crate::{config::NightLight, config::Schedule, state::State};
use std::{
    f64::consts::PI,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const USUAL: u32 = 4000;
/// Daylight: the straight colour table.
pub const DAYLIGHT: u32 = 6500;
/// How long a scheduled change takes to fade, and a change made by hand.
pub const SCHEDULED_FADE: Duration = Duration::from_secs(60);
pub const BY_HAND_FADE: Duration = Duration::from_secs(1);
/// A fade moves in steps: each one is a commit to the graphics card that the compositor may have to wait for.
const SHORTEST_STEP: Duration = Duration::from_millis(50);
const STEPS_AT_MOST: u32 = 120;
/// How often the schedule is looked at again.
const LOOK_EVERY: Duration = Duration::from_secs(5);
/// Used by sunset when there is no place in the settings, and by a place where the sun does not set.
const DEFAULT_FROM: u32 = 19 * 60;
const DEFAULT_TO: u32 = 7 * 60;

/// How much of red, green and blue is left at this colour temperature, against daylight (6500 K). After Tanner
/// Helland's fit of the black body colours.
fn gains(kelvin: u32) -> [f64; 3] {
    let at = |kelvin: u32| {
        let t = f64::from(kelvin.clamp(1000, 6500)) / 100.0;
        let green = 99.470_802_586_1 * t.ln() - 161.119_568_166_1;
        let blue = if t <= 19.0 { 0.0 } else { 138.517_731_223_1 * (t - 10.0).ln() - 305.044_792_730_7 };
        [255.0, green.clamp(0.0, 255.0), blue.clamp(0.0, 255.0)]
    };
    let (warm, day) = (at(kelvin), at(DAYLIGHT));
    [warm[0] / day[0], warm[1] / day[1], warm[2] / day[2]]
}

/// The table for a card with `entries` of them; `None` is daylight, the straight line.
pub fn table(kelvin: Option<u32>, entries: usize) -> [Vec<u16>; 3] {
    let gain = kelvin.map_or([1.0; 3], gains);
    let last = entries.saturating_sub(1).max(1) as f64;
    gain.map(|g| (0..entries).map(|i| (i as f64 / last * g * 65535.0).round() as u16).collect())
}

/// "HH:MM" as minutes after midnight; `None` for anything that is not a time of day.
pub fn clock(text: &str) -> Option<u32> {
    let (h, m) = text.split_once(':')?;
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if !(1..=2).contains(&h.len()) || m.len() != 2 || !digits(h) || !digits(m) {
        return None;
    }
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Whether a window from `from` to `to` (minutes after midnight, and it may run past midnight) holds `minute`.
pub fn wanted_at(from: u32, to: u32, minute: u32) -> bool {
    if from == to {
        false
    } else if from < to {
        (from..to).contains(&minute)
    } else {
        minute >= from || minute < to
    }
}

/// The colour temperature `elapsed` into a fade from `from` to `to`, which takes `span`.
pub fn fade_kelvin(from: u32, to: u32, elapsed: Duration, span: Duration) -> u32 {
    if span.is_zero() || elapsed >= span {
        return to;
    }
    let t = elapsed.as_secs_f64() / span.as_secs_f64();
    (f64::from(from) + (f64::from(to) - f64::from(from)) * t).round() as u32
}

/// `passed` rounded down to a whole step of a fade that takes `span`; a finished fade stays finished.
fn stepped(passed: Duration, span: Duration) -> Duration {
    if passed >= span {
        return span;
    }
    let step = (span / STEPS_AT_MOST).max(SHORTEST_STEP).as_millis();
    Duration::from_millis((passed.as_millis() / step * step) as u64)
}

/// A change of colour temperature on its way: `kelvin` gives the value at each moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fade {
    pub from: u32,
    pub to: u32,
    pub start: Instant,
    pub span: Duration,
}

impl Fade {
    pub fn kelvin(&self, now: Instant) -> u32 {
        let passed = now.saturating_duration_since(self.start);
        fade_kelvin(self.from, self.to, stepped(passed, self.span), self.span)
    }

    pub fn done(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) >= self.span
    }
}

/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The year of a day count since 1970-01-01.
pub fn year_of(days: i64) -> i64 {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let year = yoe + era * 400;
    if mp >= 10 { year + 1 } else { year }
}

/// Sunrise and sunset in minutes after UTC midnight on day `day` of the year (1 = 1 January), by the NOAA formulas
/// (within a minute or two). `lon` is positive to the east. `None` where the sun does not rise or set that day.
pub fn sun_times(day: u32, lat: f64, lon: f64) -> Option<(f64, f64)> {
    let g = 2.0 * PI / 365.0 * (f64::from(day) - 1.0);
    let eqtime = 229.18
        * (0.000_075 + 0.001_868 * g.cos() - 0.032_077 * g.sin() - 0.014_615 * (2.0 * g).cos() - 0.040_849 * (2.0 * g).sin());
    let decl = 0.006_918 - 0.399_912 * g.cos() + 0.070_257 * g.sin() - 0.006_758 * (2.0 * g).cos() + 0.000_907 * (2.0 * g).sin()
        - 0.002_697 * (3.0 * g).cos()
        + 0.001_48 * (3.0 * g).sin();
    let lat = lat.to_radians();
    // the sun's top at 0.833 degrees below the horizon, as the almanacs count sunrise
    let cos_ha = (90.833f64.to_radians().cos() / (lat.cos() * decl.cos())) - lat.tan() * decl.tan();
    if !(-1.0..=1.0).contains(&cos_ha) {
        return None;
    }
    let ha = cos_ha.acos().to_degrees();
    Some((720.0 - 4.0 * (lon + ha) - eqtime, 720.0 - 4.0 * (lon - ha) - eqtime))
}

/// The UTC offset in seconds at `unix`, from the zone the system uses (`/etc/localtime`); UTC if it cannot be read.
pub fn zone_offset(unix: i64) -> i64 {
    std::fs::read("/etc/localtime").ok().and_then(|bytes| offset_in(&bytes, unix)).unwrap_or(0)
}

/// The offset at `unix` in a TZif file, from its first block: transitions up to 2037. Later times keep the last one.
fn offset_in(bytes: &[u8], unix: i64) -> Option<i64> {
    if bytes.get(0..4)? != b"TZif" {
        return None;
    }
    let count = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize);
    // six counts after the 20 header bytes: UT, standard, leap, transitions, types, characters
    let times = count(32)?;
    let trans_at = 44;
    let index_at = trans_at + times * 4;
    let types_at = index_at + times;
    let kind = |i: usize| -> Option<i64> {
        let at = types_at + i * 6;
        Some(i32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?).into())
    };
    let mut offset = kind(0)?;
    for i in 0..times {
        let at = trans_at + i * 4;
        let when = i32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?);
        if i64::from(when) > unix {
            break;
        }
        offset = kind(*bytes.get(index_at + i)? as usize)?;
    }
    Some(offset)
}

fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// The local minute of the day at `unix`.
fn local_minute(unix: i64) -> u32 {
    ((unix + zone_offset(unix)).rem_euclid(86_400) / 60) as u32
}

/// The local time at `unix` as minutes since 1970.
fn local_minutes(unix: i64) -> i64 {
    (unix + zone_offset(unix)).div_euclid(60)
}

/// Whether the window from `from` to `to` started or ended after `was` and up to `now` (both local minutes since
/// 1970). A computer that slept may have missed both, which leaves what the schedule says as it was.
pub fn passed_change(from: u32, to: u32, was: i64, now: i64) -> bool {
    let gap = now - was;
    from != to && gap > 0 && [from, to].iter().any(|&m| (i64::from(m) - was - 1).rem_euclid(1440) < gap)
}

/// The window the schedule holds the night light on, as minutes after local midnight: from and to.
pub fn window(light: &NightLight, unix: i64) -> (u32, u32) {
    match light.schedule {
        Schedule::Sunset => sunset_window(light, unix).unwrap_or((DEFAULT_FROM, DEFAULT_TO)),
        _ => (clock(&light.from).unwrap_or(DEFAULT_FROM), clock(&light.to).unwrap_or(DEFAULT_TO)),
    }
}

/// From sunset to sunrise on the local day of `unix`; `None` without a place, or where the sun does not set that day.
fn sunset_window(light: &NightLight, unix: i64) -> Option<(u32, u32)> {
    let (lat, lon) = (light.latitude?, light.longitude?);
    let offset = zone_offset(unix);
    let days = (unix + offset).div_euclid(86_400);
    let day = days - days_from_civil(year_of(days), 1, 1) + 1;
    let (rise, set) = sun_times(u32::try_from(day).ok()?, lat, lon)?;
    let local = |utc: f64| (utc + offset as f64 / 60.0).rem_euclid(1440.0).round() as u32 % 1440;
    Some((local(set), local(rise)))
}

/// Whether the schedule wants the night light now; `None` when there is no schedule.
pub fn scheduled(light: &NightLight, unix: i64) -> Option<bool> {
    match light.schedule {
        Schedule::Off => None,
        Schedule::Custom | Schedule::Sunset => {
            let (from, to) = window(light, unix);
            Some(wanted_at(from, to, local_minute(unix)))
        }
    }
}

impl State {
    /// Whether the night light is wanted now: the hand choice if it has one, else the schedule, else the settings.
    pub fn night_wanted_now(&self) -> bool {
        self.night_switched.unwrap_or(self.night_sched.unwrap_or(self.config.night_light.on))
    }

    /// The colour temperature the screens should have; `None`: daylight, as they are.
    pub fn night_kelvin(&self, now: Instant) -> Option<u32> {
        match &self.night_fade {
            Some(fade) => Some(fade.kelvin(now)),
            None => self.night_wanted.unwrap_or(false).then_some(self.config.night_light.temperature),
        }
    }

    /// Called every round: looks at the schedule now and then, starts a fade when the wanted state changes, and sets
    /// the screens' colours.
    pub fn sync_night(&mut self, now: Instant) {
        // a change made by the clock, as against one by hand or by the settings
        let mut by_clock = false;
        if self.night_checked.map_or(true, |t| now.saturating_duration_since(t) >= LOOK_EVERY) {
            self.night_checked = Some(now);
            let light = &self.config.night_light;
            let unix = unix_now();
            let now_sched = scheduled(light, unix);
            let was = self.night_checked_at.replace(unix);
            if let (Some(before), Some(is), Some(was)) = (self.night_sched, now_sched, was) {
                let (from, to) = window(light, unix);
                by_clock = before != is;
                // a scheduled change puts the hand choice back to the schedule
                if by_clock || passed_change(from, to, local_minutes(was), local_minutes(unix)) {
                    by_clock = true;
                    self.night_switched = None;
                }
            }
            self.night_sched = now_sched;
        }
        let wanted = self.night_wanted_now();
        let span = if by_clock && self.night_switched.is_none() { SCHEDULED_FADE } else { BY_HAND_FADE };
        if let Some(was) = self.night_wanted {
            if was != wanted {
                let from = self.night_kelvin(now).unwrap_or(DAYLIGHT);
                let to = if wanted { self.config.night_light.temperature } else { DAYLIGHT };
                self.night_fade = Some(Fade { from, to, start: now, span });
            }
        }
        self.night_wanted = Some(wanted);
        if self.night_fade.is_some_and(|f| f.done(now)) {
            self.night_fade = None;
        }
        #[cfg(feature = "drm")]
        self.sync_colours(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(schedule: Schedule, from: &str, to: &str) -> NightLight {
        NightLight { schedule, from: from.into(), to: to.into(), ..NightLight::default() }
    }

    #[test]
    fn daylight_is_a_straight_line() {
        let [r, g, b] = table(None, 256);
        assert_eq!((r[0], r[255], r[128]), (0, 65535, 32896));
        assert_eq!(r, g);
        assert_eq!(g, b);
        assert_eq!(table(Some(6500), 256), [r, g, b]);
    }

    #[test]
    fn warmer_takes_more_blue_than_green_and_no_red() {
        let [r, g, b] = table(Some(4000), 1024);
        assert_eq!(r[1023], 65535);
        assert!(b[1023] < g[1023] && g[1023] < 65535, "{} {}", g[1023], b[1023]);
        assert!(table(Some(3000), 1024)[2][1023] < b[1023]);
        assert_eq!(table(Some(1500), 16)[2][15], 0);
    }

    #[test]
    fn a_card_with_no_table_gets_none() {
        assert!(table(Some(4000), 0)[0].is_empty());
    }

    #[test]
    fn times_of_day_are_hh_mm() {
        assert_eq!(clock("19:00"), Some(1140));
        assert_eq!(clock("7:05"), Some(425));
        assert_eq!(clock("0:00"), Some(0));
        assert_eq!(clock("23:59"), Some(1439));
        for bad in ["24:00", "12:60", "1200", "12:5", "12:345", "-1:00", "+5:00", "ab:cd", "", "12:"] {
            assert_eq!(clock(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_window_may_run_past_midnight() {
        let (from, to) = (22 * 60, 7 * 60);
        assert!(wanted_at(from, to, 23 * 60));
        assert!(wanted_at(from, to, 0));
        assert!(wanted_at(from, to, 6 * 60 + 59));
        assert!(!wanted_at(from, to, 7 * 60));
        assert!(!wanted_at(from, to, 12 * 60));
        assert!(wanted_at(9 * 60, 17 * 60, 9 * 60));
        assert!(!wanted_at(9 * 60, 17 * 60, 17 * 60));
        assert!(!wanted_at(5, 5, 5), "the same start and end: never");
    }

    #[test]
    fn a_fade_moves_in_a_straight_line_and_ends_at_its_target() {
        let span = Duration::from_secs(60);
        assert_eq!(fade_kelvin(6500, 4000, Duration::ZERO, span), 6500);
        assert_eq!(fade_kelvin(6500, 4000, Duration::from_secs(30), span), 5250);
        assert_eq!(fade_kelvin(6500, 4000, Duration::from_secs(60), span), 4000);
        assert_eq!(fade_kelvin(6500, 4000, Duration::from_secs(90), span), 4000);
        assert_eq!(fade_kelvin(4000, 6500, Duration::from_millis(500), BY_HAND_FADE), 5250);
        assert_eq!(fade_kelvin(4000, 6500, Duration::ZERO, Duration::ZERO), 6500, "no span: at once");
        let start = Instant::now();
        let fade = Fade { from: 6500, to: 4000, start, span };
        assert!(!fade.done(start + Duration::from_secs(59)));
        assert!(fade.done(start + span));
        assert_eq!(fade.kelvin(start + Duration::from_secs(60)), 4000);
    }

    #[test]
    fn a_fade_takes_few_steps() {
        let start = Instant::now();
        let slow = Fade { from: 6500, to: 4000, start, span: SCHEDULED_FADE };
        assert_eq!(slow.kelvin(start + Duration::from_millis(499)), 6500);
        assert!(slow.kelvin(start + Duration::from_millis(500)) < 6500);
        let steps = |fade: Fade| {
            let mut seen: Vec<u32> = (0..=fade.span.as_millis() as u64).map(|ms| fade.kelvin(start + Duration::from_millis(ms))).collect();
            seen.dedup();
            seen.len()
        };
        assert_eq!(steps(slow), 121);
        assert_eq!(steps(Fade { span: BY_HAND_FADE, ..slow }), 21);
    }

    #[test]
    fn a_change_that_was_slept_through_is_seen() {
        let (from, to) = (19 * 60, 7 * 60);
        let at = |day: i64, minute: i64| day * 1440 + minute;
        assert!(passed_change(from, to, at(9, 20 * 60), at(10, 20 * 60)), "a night and a day: on both times");
        assert!(passed_change(from, to, at(9, 18 * 60 + 59), at(9, 19 * 60)), "at the start");
        assert!(passed_change(from, to, at(9, 6 * 60), at(9, 7 * 60)), "at the end");
        assert!(!passed_change(from, to, at(9, 19 * 60), at(9, 23 * 60)), "already past the start");
        assert!(!passed_change(from, to, at(9, 23 * 60), at(10, 6 * 60)), "over midnight, no change");
        assert!(!passed_change(from, to, at(9, 20 * 60), at(9, 18 * 60)), "the clock went back");
        assert!(!passed_change(5, 5, 0, at(3, 0)), "a window that is never on");
    }

    #[test]
    fn days_and_years_agree_with_the_calendar() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(days_from_civil(2026, 12, 24) - days_from_civil(2026, 1, 1), 357);
        assert_eq!(year_of(days_from_civil(2026, 12, 24)), 2026);
        assert_eq!(year_of(days_from_civil(2027, 1, 1)), 2027);
        assert_eq!(year_of(days_from_civil(2026, 12, 31)), 2026);
        assert_eq!(year_of(days_from_civil(2000, 2, 29)), 2000);
        assert_eq!(year_of(-1), 1969);
    }

    #[test]
    fn sunrise_and_sunset_on_the_equator_at_the_equinox() {
        // about 06:00 and 18:00 local solar time, so 06:00 and 18:00 UTC at longitude 0
        let (rise, set) = sun_times(80, 0.0, 0.0).unwrap();
        assert!((rise - 360.0).abs() < 15.0, "{rise}");
        assert!((set - 1080.0).abs() < 15.0, "{set}");
    }

    #[test]
    fn sunset_moves_earlier_to_the_east() {
        let (_, west) = sun_times(172, 45.0, -75.0).unwrap();
        let (_, east) = sun_times(172, 45.0, 75.0).unwrap();
        assert!(east < west - 400.0, "{east} {west}");
    }

    #[test]
    fn the_polar_night_has_no_sunset() {
        assert_eq!(sun_times(355, 80.0, 0.0), None);
        assert_eq!(sun_times(172, 80.0, 0.0), None, "midnight sun");
    }

    #[test]
    fn the_zone_file_gives_the_offset_at_a_time() {
        // one transition at 1000 to +5h, a type 0 of +1h before it
        let mut b = b"TZif2".to_vec();
        b.resize(44, 0);
        b[32..36].copy_from_slice(&1u32.to_be_bytes());
        b[36..40].copy_from_slice(&2u32.to_be_bytes());
        b.extend_from_slice(&1000i32.to_be_bytes());
        b.push(1);
        b.extend_from_slice(&3600i32.to_be_bytes());
        b.extend_from_slice(&[0, 0]);
        b.extend_from_slice(&18000i32.to_be_bytes());
        b.extend_from_slice(&[0, 0]);
        assert_eq!(offset_in(&b, 0), Some(3600));
        assert_eq!(offset_in(&b, 1000), Some(18000));
        assert_eq!(offset_in(&b, 5_000_000), Some(18000));
        assert_eq!(offset_in(b"not a zone file", 0), None);
    }

    #[test]
    fn the_default_schedule_is_seven_pm_to_seven_am() {
        let custom = light(Schedule::Custom, "19:00", "07:00");
        assert_eq!(window(&custom, 0), (19 * 60, 7 * 60));
        let broken = light(Schedule::Custom, "25:00", "x");
        assert_eq!(window(&broken, 0), (DEFAULT_FROM, DEFAULT_TO));
        assert_eq!(scheduled(&NightLight::default(), 0), None, "no schedule: no answer");
    }
}
