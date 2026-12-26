//! Windows that stop answering. A ping goes to a window when it is given the keyboard or asked to close; no pong within
//! `PATIENCE` makes it "not responding": its title says so, and its menu offers "Force quit". Force quit ends the
//! program's process: SIGTERM, then SIGKILL after `GRACE` if the same process is still there. Only the program's own
//! process is ever signalled (see `refused`), never the session, the shell, the lock program or the X bridge.

use std::{
    fs,
    time::{Duration, Instant},
};

use rustix::process::{Pid, Signal, getppid, getuid, kill_process};
use smithay::utils::IsAlive;
use smithay::{desktop::Window, reexports::wayland_server::Resource};

use crate::{
    state::{ClientState, State},
    windows, x11,
};

/// How long a window may take to answer a ping.
pub const PATIENCE: Duration = Duration::from_secs(5);
/// How long a program has between SIGTERM and SIGKILL.
pub const GRACE: Duration = Duration::from_secs(3);

/// Programs that are never ended, by their process name (the kernel keeps 15 characters).
const PROTECTED: [&str; 5] = ["zohara-session", "zohara-shell", "zohara-lock", "swaylock", "xwayland-satell"];

/// Whether a ping sent at `sent` has gone unanswered for too long at `now`.
pub fn overdue(sent: Instant, now: Instant) -> bool {
    now.saturating_duration_since(sent) >= PATIENCE
}

/// The start time of a process, from the text of its `/proc/<pid>/stat`: field 22, in clock ticks since boot. The name
/// in brackets may hold spaces and brackets itself, so the fields are counted after its last `)`.
pub fn start_time(stat: &str) -> Option<u64> {
    let after = stat.get(stat.rfind(')')? + 1..)?;
    after.split_whitespace().nth(19)?.parse().ok()
}

/// True when a process must not be ended: init, the session itself (`own`) and its parent, a protected program by its
/// name `comm`. Anything that is not a real process id is refused too.
pub fn refused(pid: i32, own: i32, parent: Option<i32>, comm: &str) -> bool {
    pid <= 1 || pid == own || parent == Some(pid) || PROTECTED.iter().any(|name| comm.trim_end() == *name)
}

/// Whether the process with a start time of `now` is the one recorded when the program connected.
pub fn same_process(born: Option<u64>, now: u64) -> bool {
    born == Some(now)
}

/// A process that has been asked to stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Doomed {
    pub pid: i32,
    /// Its start time when it was asked: a process with another one is a different process.
    pub start: u64,
    pub asked: Instant,
}

/// What to do with a process that was asked to stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Still the same process, and the grace time has not run out.
    Wait,
    /// Still the same process after the grace time: SIGKILL.
    Kill,
    /// Gone, or a different process now has the id: forget it.
    Done,
}

/// The next step for a process asked to stop, given its start time now (`None` when it is gone).
pub fn step(d: &Doomed, now: Instant, start_now: Option<u64>) -> Step {
    if start_now != Some(d.start) {
        Step::Done
    } else if now.saturating_duration_since(d.asked) < GRACE {
        Step::Wait
    } else {
        Step::Kill
    }
}

/// The start time of a process now, from `/proc`.
pub fn start_time_of(pid: i32) -> Option<u64> {
    start_time(&fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
}

/// The process name of a process, from `/proc`.
pub fn comm_of(pid: i32) -> Option<String> {
    fs::read_to_string(format!("/proc/{pid}/comm")).ok().map(|s| s.trim_end().to_string())
}

/// The program's process may be ended by this session: it is the same user's, not refused, and still running.
/// Returns its start time, which the later SIGKILL must find unchanged.
pub fn target(pid: i32, uid: u32) -> Option<u64> {
    if getuid().as_raw() != uid {
        return None;
    }
    let parent = getppid().map(|p| p.as_raw_pid());
    let comm = comm_of(pid)?;
    if refused(pid, std::process::id() as i32, parent, &comm) {
        return None;
    }
    start_time_of(pid)
}

/// Sends a signal to a process; false when it could not be sent (the process is gone, or not ours).
pub fn send(pid: i32, sig: Signal) -> bool {
    Pid::from_raw(pid).is_some_and(|p| kill_process(p, sig).is_ok())
}

/// The processes asked to stop, and when.
#[derive(Default)]
pub struct Ending {
    doomed: Vec<Doomed>,
}

impl Ending {
    /// Asks a process to stop: SIGTERM now, SIGKILL later if it is still there. False when it could not be asked.
    pub fn begin(&mut self, pid: i32, start: u64, now: Instant) -> bool {
        if !send(pid, Signal::TERM) {
            return false;
        }
        eprintln!("force quit: TERM to {pid}");
        self.doomed.push(Doomed { pid, start, asked: now });
        true
    }

    /// Called every round: SIGKILL for those past the grace time, and forgets the ones that are gone.
    pub fn round(&mut self, now: Instant) {
        self.doomed.retain(|d| match step(d, now, start_time_of(d.pid)) {
            Step::Wait => true,
            Step::Kill => {
                eprintln!("force quit: KILL to {}", d.pid);
                send(d.pid, Signal::KILL);
                false
            }
            Step::Done => false,
        });
    }
}

/// Whether a window is one an end-task request means: the program's id as it is, and the title when one is given (by its
/// start where the request's was cut short to fit).
pub fn is_task(app: &str, title: &str, want_app: &str, want_title: Option<&str>) -> bool {
    /// A title this long was cut by the sender (at 150 bytes, on a whole character).
    const CUT: usize = 147;
    if want_app.is_empty() || app != want_app {
        return false;
    }
    let Some(want) = want_title else {
        return true;
    };
    let title: String = title.chars().map(|c| if c.is_control() || c == '\u{2028}' || c == '\u{2029}' { ' ' } else { c }).collect();
    let title = title.trim();
    !want.is_empty() && (title == want || (want.len() >= CUT && title.starts_with(want)))
}

/// Which programs a request ends, each once, of what was found for every window that matched it (None: one that may not
/// be ended). Where one window was meant (a title was given) and the windows matching it belong to more than one program,
/// which of them cannot be told, so none is ended: the wrong one would lose its unsaved work.
pub fn ends<T: Ord + Clone>(found: Vec<Option<T>>, one_window: bool) -> Vec<T> {
    if one_window && found.windows(2).any(|two| two[0] != two[1]) {
        return Vec::new();
    }
    let mut ends: Vec<T> = found.into_iter().flatten().collect();
    ends.sort();
    ends.dedup();
    ends
}

impl State {
    /// Ends the programs of the windows meant (`is_task`), minimised ones and those on other desktops too. Each program
    /// is asked once, and only where Force quit could end it.
    pub fn end_task(&mut self, app_id: &str, title: Option<&str>) {
        let found: Vec<Option<(i32, u32)>> = self
            .space
            .elements()
            .chain(self.minimized.iter())
            .chain(self.parked.iter())
            .filter(|w| w.alive())
            .filter(|w| self.app_and_title(w).is_some_and(|(app, t)| is_task(&app, &t, app_id, title)))
            .map(|w| self.force_quit_target(w))
            .collect();
        let targets = ends(found, title.is_some());
        if targets.is_empty() {
            eprintln!("end task: no one program that may be ended");
        }
        for (pid, uid) in targets {
            if let Some(start) = target(pid, uid) {
                self.ending.begin(pid, start, Instant::now());
            }
        }
    }

    /// Called every round: a window whose ping has waited too long is not responding.
    pub fn check_pings(&mut self) {
        let now = Instant::now();
        for window in self.space.elements() {
            if windows::check_ping(window, now) {
                eprintln!("window not responding: its program did not answer a ping for 5 seconds");
            }
        }
    }

    /// The process Force quit would end for a window, with its user. None when it may not be ended: X11 windows behind
    /// the satellite (they share one process), another user's programs, the session's own parts.
    pub fn force_quit_target(&self, window: &Window) -> Option<(i32, u32)> {
        let client = window.toplevel()?.wl_surface().client()?;
        if !x11::may_use(&client) {
            return None;
        }
        let cred = client.get_credentials(&self.display_handle).ok()?;
        if self.x11.satellite_pid().map(|p| p as i32) == Some(cred.pid) {
            return None;
        }
        // the process there now must be the one that connected: its pid may have been given to another since
        let born = client.get_data::<ClientState>().and_then(|d| d.born.get().copied());
        same_process(born, target(cred.pid, cred.uid)?).then_some((cred.pid, cred.uid))
    }

    /// Force quit: asks the window's program to stop now, and SIGKILLs it later if it is still there.
    pub fn force_quit(&mut self, window: &Window) {
        let Some((pid, uid)) = self.force_quit_target(window) else { return };
        if let Some(start) = target(pid, uid) {
            self.ending.begin(pid, start, Instant::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_is_the_program_and_the_title_when_given() {
        assert!(is_task("foot", "a\nshell", "foot", Some("a shell")));
        assert!(is_task("foot", "anything", "foot", None));
        assert!(!is_task("foot", "a shell", "foot", Some("a")), "a short title is the whole title");
        assert!(!is_task("footer", "x", "foot", None));
        assert!(!is_task("", "x", "", None), "no id means nothing");
        assert!(!is_task("foot", "", "foot", Some("")));
        let long = "n".repeat(300);
        assert!(is_task("foot", &long, "foot", Some(&long[..150])), "cut to fit");
    }

    #[test]
    fn one_window_ends_one_program_or_none() {
        assert_eq!(ends(vec![Some(7)], true), [7]);
        assert_eq!(ends(vec![Some(7), Some(7)], true), [7], "one program with two windows of that title");
        assert_eq!(ends(vec![Some(7), Some(9)], true), Vec::<i32>::new(), "two programs alike: which one is not known");
        assert_eq!(ends(vec![Some(7), None], true), Vec::<i32>::new(), "the other may be the one meant");
        assert_eq!(ends(vec![Some(9), None, Some(7), Some(9)], false), [7, 9], "the whole of a program id");
        assert_eq!(ends(Vec::<Option<i32>>::new(), true), Vec::<i32>::new());
    }

    #[test]
    fn a_ping_is_overdue_after_patience_only() {
        let sent = Instant::now();
        assert!(!overdue(sent, sent + PATIENCE - Duration::from_millis(1)));
        assert!(overdue(sent, sent + PATIENCE));
    }

    #[test]
    fn the_start_time_is_read_after_the_name() {
        // field 22 of this line is 4242; the name has spaces and a bracket in it
        let stat = "123 (my (odd) name) S 1 123 123 0 -1 4194560 10 0 0 0 1 2 0 0 20 0 1 0 4242 1000 50 18446744073709551615";
        assert_eq!(start_time(stat), Some(4242));
        assert_eq!(start_time("garbage"), None);
        assert_eq!(start_time("1 (x) S 1"), None);
    }

    #[test]
    fn the_session_the_shell_and_the_lock_are_never_ended() {
        assert!(refused(0, 500, Some(400), "foo"));
        assert!(refused(1, 500, Some(400), "foo"));
        assert!(refused(500, 500, Some(400), "foo"), "the session itself");
        assert!(refused(400, 500, Some(400), "bash"), "its parent");
        assert!(refused(777, 500, None, "zohara-shell"));
        assert!(refused(778, 500, None, "zohara-lock"));
        assert!(refused(778, 500, None, "swaylock"), "the other lock program");
        assert!(refused(779, 500, None, "xwayland-satell"), "the X bridge, as the kernel names it");
        assert!(!refused(780, 500, Some(400), "foot"));
    }

    #[test]
    fn only_the_process_that_connected_is_the_target() {
        assert!(same_process(Some(77), 77));
        assert!(!same_process(Some(77), 78), "the pid was given to another program");
        assert!(!same_process(None, 77), "nothing was recorded");
    }

    #[test]
    fn a_program_gets_grace_then_a_kill_unless_it_changed() {
        let t0 = Instant::now();
        let d = Doomed { pid: 900, start: 77, asked: t0 };
        assert_eq!(step(&d, t0 + Duration::from_secs(1), Some(77)), Step::Wait);
        assert_eq!(step(&d, t0 + GRACE, Some(77)), Step::Kill);
        assert_eq!(step(&d, t0 + Duration::from_secs(1), None), Step::Done, "gone");
        assert_eq!(step(&d, t0 + GRACE, Some(78)), Step::Done, "the pid was reused");
    }
}
