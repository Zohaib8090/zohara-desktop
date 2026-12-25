//! The focus timer's run: do not disturb on while it runs, and back as it was at the end. The rules are in
//! `shell_model::focus`. A run is timed on the monotonic clock, so a time-zone or clock change does not move it; a
//! file keeps it across a restart of the shell, and only then is the wall clock read.

use std::{
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use shell_model::{
    calendar::{self, Choices},
    focus::{self, Saved},
};

use crate::system;

struct Run {
    length: u64,
    /// Seconds of the run that passed before this shell took it up (after a restart), else 0.
    offset: u64,
    started: Instant,
    hand_before: bool,
}

impl Run {
    fn seconds_left(&self) -> u64 {
        focus::seconds_left(self.length, self.offset + self.started.elapsed().as_secs())
    }
}

static RUN: Mutex<Option<Run>> = Mutex::new(None);

fn run() -> std::sync::MutexGuard<'static, Option<Run>> {
    RUN.lock().unwrap_or_else(|e| e.into_inner())
}

/// The file of the run in progress: under the state folder, so it outlasts a restart.
fn file() -> Option<PathBuf> {
    Some(system::state_home()?.join("zohara/focus-timer"))
}

fn wall_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or(0)
}

/// The file's text, read only when it is small (the decoder refuses anything larger too).
fn read_small(path: &PathBuf) -> Option<String> {
    if std::fs::metadata(path).ok()?.len() > 256 {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

fn write_saved(saved: &Saved) -> bool {
    let Some(path) = file() else {
        return false;
    };
    path.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok())
        && std::fs::write(&path, focus::encode(saved)).is_ok()
}

/// The clock card's saved choices (week numbers, the first day of the week). Read as the card opens.
pub fn load_card_choices() -> Choices {
    card_file()
        .and_then(|path| read_small(&path))
        .map(|text| calendar::decode_choices(&text))
        .unwrap_or_default()
}

/// Saves the card's choices; false when they could not be written (they still hold until the shell stops).
pub fn save_card_choices(choices: Choices) -> bool {
    let Some(path) = card_file() else {
        return false;
    };
    path.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok())
        && std::fs::write(&path, calendar::encode_choices(choices)).is_ok()
}

/// The first day of the week of the person's locale (0 = Sunday), asked of `locale` once. The environment is left as it
/// is, as it is what names the locale.
pub fn locale_first_weekday() -> Option<u32> {
    static FIRST: OnceLock<Option<u32>> = OnceLock::new();
    *FIRST.get_or_init(|| {
        let mut child = Command::new("locale")
            .args(["first_weekday", "week-1stday"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        // two short lines: they fit in the pipe, so reading after the end is safe
        if !system::wait_within(&mut child, Duration::from_secs(1)) {
            return None;
        }
        let mut answer = String::new();
        child.stdout.take()?.take(256).read_to_string(&mut answer).ok()?;
        calendar::locale_week_start(&answer)
    })
}

fn card_file() -> Option<PathBuf> {
    Some(system::state_home()?.join("zohara/clock-card"))
}

fn remove_saved() {
    if let Some(path) = file() {
        let _ = std::fs::remove_file(path);
    }
}

/// The end of a run: the file goes, and do not disturb goes back as it was (a hand "on" that was there before stays).
fn finish(hand_before: bool) {
    if !hand_before {
        system::set_quiet_hand(false);
    }
    remove_saved();
}

/// Starts a run of `minutes`. Refused while one is running.
pub fn start(minutes: u32) -> bool {
    let mut slot = run();
    if slot.is_some() {
        return false;
    }
    let hand_before = system::quiet_by_hand();
    let started_wall = wall_now();
    let length = u64::from(minutes) * 60;
    // a file that cannot be written only loses the run across a restart; the run itself still goes on
    let _ = write_saved(&Saved { length, started: started_wall, hand_before });
    if !hand_before {
        system::set_quiet_hand(true);
    }
    *slot = Some(Run { length, offset: 0, started: Instant::now(), hand_before });
    true
}

/// Ends the run now, by the person's choice. False when none runs.
pub fn stop() -> bool {
    let Some(done) = run().take() else {
        return false;
    };
    finish(done.hand_before);
    true
}

/// Whether a run is in progress.
pub fn running() -> bool {
    run().is_some()
}

/// The seconds left of the run in progress, or `None` when none runs.
pub fn seconds_left() -> Option<u64> {
    run().as_ref().map(Run::seconds_left)
}

/// Ends a run whose time is up. True once, at the moment it ends: the end is to be told then.
pub fn tick() -> bool {
    let mut slot = run();
    if !slot.as_ref().is_some_and(|r| r.seconds_left() == 0) {
        return false;
    }
    if let Some(done) = slot.take() {
        finish(done.hand_before);
    }
    true
}

/// After a restart: takes up the run the file holds. Returns true when its time ran out while the shell was not
/// there, so the end is to be told now. A file that is not understood is removed.
pub fn resume() -> bool {
    let Some(path) = file() else {
        return false;
    };
    let Some(saved) = read_small(&path).and_then(|text| focus::decode(&text)) else {
        if path.exists() {
            let _ = std::fs::remove_file(&path);
        }
        return false;
    };
    let elapsed = focus::elapsed_since(saved.started, wall_now());
    if focus::seconds_left(saved.length, elapsed) == 0 {
        finish(saved.hand_before);
        return true;
    }
    *run() = Some(Run {
        length: saved.length,
        offset: elapsed,
        started: Instant::now(),
        hand_before: saved.hand_before,
    });
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_counts_its_offset_after_a_restart() {
        let run = Run {
            length: 1500,
            offset: 600,
            started: Instant::now(),
            hand_before: false,
        };
        // 900 seconds of the 1500 are left straight after the restart
        assert!(run.seconds_left() > 890 && run.seconds_left() <= 900);
    }
}
