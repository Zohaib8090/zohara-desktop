//! The notifications that are kept, and which of them are popups. Time is passed in, so it can be tested.

use std::time::{Duration, Instant, SystemTime};

use crate::{clean, markup};

/// How many are kept; the oldest goes when one more comes.
pub const MOST_KEPT: usize = 50;
/// How many popups are on the screen at once.
pub const MOST_POPUPS: usize = 4;
/// How many buttons one notification may have, besides what a click on it does.
pub const MOST_ACTIONS: usize = 4;

const USUAL: Duration = Duration::from_secs(5);
/// How long "Snooze" puts a notification away.
pub const SNOOZE: Duration = Duration::from_secs(3600);
const SHORTEST: i32 = 1_000;
const LONGEST: i32 = 60_000;

/// What a program asked for, as it came.
#[derive(Debug, Clone, Default)]
pub struct Request<'a> {
    pub app: &'a str,
    pub replaces: u32,
    pub icon: &'a str,
    /// The `desktop-entry` hint: the icon's name when no icon is given.
    pub desktop_entry: &'a str,
    pub summary: &'a str,
    pub body: &'a str,
    /// Key, label, key, label ...
    pub actions: Vec<&'a str>,
    /// 0 low, 1 normal, 2 critical: a critical popup stays until it is dealt with.
    pub urgency: u8,
    /// Not to be kept in the list.
    pub transient: bool,
    /// Stays after one of its actions is used.
    pub resident: bool,
    /// Milliseconds; 0 = never, below 0 = as usual.
    pub timeout: i32,
    /// There is a `value` hint: the notification is a progress bar.
    pub progress: bool,
    /// The `suppress-sound` hint: no sound.
    pub suppress_sound: bool,
    /// The `sound-name` hint: a name in the sound theme.
    pub sound_name: &'a str,
    /// The `sound-file` hint: a path to a sound file.
    pub sound_file: &'a str,
}

/// One notification, cleaned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub id: u32,
    /// The bus name of the program that sent it; its signals go there.
    pub sender: String,
    pub app: String,
    pub icon: Option<String>,
    pub summary: String,
    /// Without its styles.
    pub body: String,
    /// The same text with bold, italic and links.
    pub runs: Vec<markup::Run>,
    /// When it came, or was last replaced.
    pub at: SystemTime,
    /// (key, label)
    pub actions: Vec<(String, String)>,
    /// A click on the notification itself does something.
    pub has_default: bool,
    pub critical: bool,
    pub transient: bool,
    pub resident: bool,
    /// Still on the screen as a popup.
    pub popup: bool,
    deadline: Option<Instant>,
    /// How long its popup stays; None: until it is dealt with.
    stays: Option<Duration>,
    /// The person is reading it: its time does not run.
    held: bool,
    /// Put away until then.
    snoozed: Option<SystemTime>,
}

impl Notification {
    pub fn has_action(&self, key: &str) -> bool {
        (key == "default" && self.has_default) || self.actions.iter().any(|a| a.0 == key)
    }
}

#[derive(Debug, Default)]
pub struct Store {
    /// Oldest first.
    items: Vec<Notification>,
    last_id: u32,
    /// How long a popup stays when its program does not say; None: 5 seconds.
    usual: Option<Duration>,
    /// Another length of snooze, for tests.
    snooze: Option<Duration>,
}

impl Store {
    /// Takes one in. Returns its id and the one that had to go for it, if any.
    pub fn add(
        &mut self,
        request: &Request<'_>,
        sender: &str,
        now: Instant,
    ) -> (u32, Option<Notification>) {
        let replaced = self.close(request.replaces);
        let held = replaced.as_ref().is_some_and(|old| old.held);
        // a program that updates what was put away does not bring it back, unless it has become critical
        let snoozed = replaced
            .as_ref()
            .and_then(|old| old.snoozed)
            .filter(|_| request.urgency < 2);
        let id = match &replaced {
            Some(old) => old.id,
            None => self.next_id(),
        };
        let mut actions = Vec::new();
        let mut has_default = false;
        for pair in request.actions.as_chunks::<2>().0 {
            let Some(key) = clean::action_key(pair[0]) else {
                continue;
            };
            if key == "default" {
                has_default = true;
            } else if actions.len() < MOST_ACTIONS {
                actions.push((key.to_owned(), clean::line(pair[1], clean::LABEL)));
            }
        }
        let critical = request.urgency >= 2;
        let stays = match request.timeout {
            0 => None,
            t if t < 0 => (!critical).then_some(self.usual.unwrap_or(USUAL)),
            t => Some(Duration::from_millis(
                t.clamp(SHORTEST, LONGEST).unsigned_abs().into(),
            )),
        };
        let runs = markup::body(request.body, clean::BODY);
        self.items.push(Notification {
            id,
            sender: sender.to_owned(),
            app: clean::line(request.app, clean::APP),
            icon: clean::icon_name(request.icon)
                .or_else(|| clean::icon_name(request.desktop_entry)),
            summary: clean::line(request.summary, clean::SUMMARY),
            body: markup::plain(&runs),
            runs,
            at: SystemTime::now(),
            actions,
            has_default,
            critical,
            transient: request.transient,
            resident: request.resident,
            popup: snoozed.is_none(),
            deadline: stays.filter(|_| !held && snoozed.is_none()).map(|d| now + d),
            stays,
            held,
            snoozed,
        });
        let evicted = (self.items.len() > MOST_KEPT).then(|| {
            // one that was put away to be seen again goes last
            let at = self.items.iter().position(|n| n.snoozed.is_none() && n.id != id);
            self.items.remove(at.unwrap_or(0))
        });
        (id, evicted)
    }

    /// Kept in the list without a popup: one of the shell's own.
    pub fn without_popup(&mut self, id: u32) {
        if let Some(n) = self.find(id) {
            n.popup = false;
            n.deadline = None;
        }
    }

    /// The next free id; 0 means "none" and is never used.
    fn next_id(&mut self) -> u32 {
        loop {
            self.last_id = self.last_id.wrapping_add(1);
            if self.last_id != 0 && self.get(self.last_id).is_none() {
                return self.last_id;
            }
        }
    }

    pub fn get(&self, id: u32) -> Option<&Notification> {
        self.items.iter().find(|n| n.id == id)
    }

    pub fn close(&mut self, id: u32) -> Option<Notification> {
        let at = self.items.iter().position(|n| n.id == id)?;
        Some(self.items.remove(at))
    }

    /// All that are in the list. Those put away stay: they were asked to come back.
    pub fn clear(&mut self) -> Vec<Notification> {
        let (kept, gone) = std::mem::take(&mut self.items)
            .into_iter()
            .partition(|n| n.snoozed.is_some());
        self.items = kept;
        gone
    }

    pub fn set_usual(&mut self, stays: Duration) {
        self.usual = Some(stays);
    }

    pub fn set_snooze(&mut self, length: Duration) {
        self.snooze = Some(length);
    }

    fn find(&mut self, id: u32) -> Option<&mut Notification> {
        self.items.iter_mut().find(|n| n.id == id)
    }

    /// The popup stays while it is read.
    pub fn hold(&mut self, id: u32) {
        if let Some(n) = self.find(id) {
            n.held = true;
            n.deadline = None;
        }
    }

    /// Its time runs again, from the start.
    pub fn release(&mut self, id: u32, now: Instant) {
        if let Some(n) = self.find(id).filter(|n| n.held) {
            n.held = false;
            n.deadline = n.stays.filter(|_| n.popup).map(|d| now + d);
        }
    }

    /// Puts one away for an hour. `wall` is the clock: a sleeping machine's hour goes on.
    pub fn snooze(&mut self, id: u32, wall: SystemTime) -> bool {
        let length = self.snooze.unwrap_or(SNOOZE);
        let Some(n) = self.find(id) else {
            return false;
        };
        n.snoozed = Some(wall + length);
        n.popup = false;
        n.held = false;
        n.deadline = None;
        true
    }

    /// Brings back those whose time away is over, newest among the popups. A clock set back does not keep them away
    /// longer than a snooze.
    pub fn wake(&mut self, now: Instant, wall: SystemTime) -> bool {
        let length = self.snooze.unwrap_or(SNOOZE);
        let due = |n: &Notification| {
            n.snoozed
                .is_some_and(|until| until.duration_since(wall).map_or(true, |left| left.is_zero() || left > length))
        };
        let mut woken = false;
        while let Some(at) = self.items.iter().position(due) {
            let mut n = self.items.remove(at);
            n.snoozed = None;
            n.popup = true;
            n.deadline = n.stays.map(|d| now + d);
            self.items.push(n);
            woken = true;
        }
        woken
    }

    /// Takes down the popups whose time is up. Returns whether anything changed, and those that are gone altogether
    /// (not to be kept).
    pub fn expire(&mut self, now: Instant) -> (bool, Vec<Notification>) {
        let mut changed = false;
        let mut gone = Vec::new();
        self.items.retain_mut(|n| {
            if !(n.popup && n.deadline.is_some_and(|d| d <= now)) {
                return true;
            }
            changed = true;
            n.popup = false;
            if n.transient {
                gone.push(n.clone());
            }
            !n.transient
        });
        (changed, gone)
    }

    /// Those in the list, newest first: not the ones put away.
    pub fn list(&self) -> impl Iterator<Item = &Notification> {
        self.items.iter().rev().filter(|n| n.snoozed.is_none())
    }

    pub fn is_snoozed(&self, id: u32) -> bool {
        self.get(id).is_some_and(|n| n.snoozed.is_some())
    }

    pub fn snoozed(&self) -> usize {
        self.items.iter().filter(|n| n.snoozed.is_some()).count()
    }

    /// Those to show on the screen, newest first.
    pub fn popups(&self) -> impl Iterator<Item = &Notification> {
        self.list().filter(|n| n.popup).take(MOST_POPUPS)
    }

    /// How many are in the list.
    pub fn len(&self) -> usize {
        self.list().count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(summary: &str) -> Request<'_> {
        Request {
            summary,
            timeout: -1,
            ..Default::default()
        }
    }

    #[test]
    fn one_without_a_popup_is_kept_in_the_list() {
        let mut store = Store::default();
        let (id, _) = store.add(&request("x"), "", Instant::now());
        store.without_popup(id);
        assert_eq!((store.len(), store.popups().count()), (1, 0));
    }

    #[test]
    fn only_so_many_are_kept_and_popped_up() {
        let mut store = Store::default();
        let now = Instant::now();
        for i in 1..=MOST_KEPT {
            assert_eq!(
                store.add(&request("x"), ":1.1", now),
                (u32::try_from(i).unwrap(), None)
            );
        }
        let (_, evicted) = store.add(&request("x"), ":1.1", now);
        assert_eq!(evicted.map(|n| n.id), Some(1));
        assert_eq!(store.len(), MOST_KEPT);
        assert_eq!(store.popups().count(), MOST_POPUPS);
        assert_eq!(store.popups().next().map(|n| n.id), Some(51));
    }

    #[test]
    fn a_replacement_keeps_the_id_and_an_unknown_one_gets_a_new_one() {
        let mut store = Store::default();
        let now = Instant::now();
        let (first, _) = store.add(&request("one"), ":1.1", now);
        let again = Request {
            replaces: first,
            ..request("two")
        };
        assert_eq!(store.add(&again, ":1.2", now).0, first);
        assert_eq!(store.len(), 1);
        assert_eq!(store.get(first).map(|n| n.summary.as_str()), Some("two"));
        let unknown = Request {
            replaces: 99,
            ..request("three")
        };
        assert_ne!(store.add(&unknown, ":1.1", now).0, 99);
    }

    #[test]
    fn popups_time_out_but_stay_in_the_list() {
        let mut store = Store::default();
        let now = Instant::now();
        store.add(&request("usual"), "", now);
        let critical = Request {
            urgency: 2,
            ..request("critical")
        };
        store.add(&critical, "", now);
        let never = Request {
            timeout: 0,
            ..request("never")
        };
        store.add(&never, "", now);
        let transient = Request {
            transient: true,
            timeout: 1,
            ..request("transient")
        };
        store.add(&transient, "", now);
        assert!(!store.expire(now).0);
        // a very short time is made long enough to be read
        assert!(!store.expire(now + Duration::from_millis(900)).0);
        let (changed, gone) = store.expire(now + Duration::from_secs(1));
        assert!(changed);
        assert_eq!(gone.len(), 1);
        store.expire(now + Duration::from_secs(3600));
        assert_eq!(store.len(), 3);
        let left: Vec<&str> = store.popups().map(|n| n.summary.as_str()).collect();
        assert_eq!(left, ["never", "critical"]);
    }

    #[test]
    fn actions_are_pairs_and_limited() {
        let mut store = Store::default();
        let mut actions = vec!["default", "Open"];
        actions.extend(["a", "A", "b", "B", "c", "C", "d", "D", "e", "E", "odd"]);
        let (id, _) = store.add(
            &Request {
                actions,
                ..request("x")
            },
            "",
            Instant::now(),
        );
        let n = store.get(id).unwrap();
        assert!(n.has_default && n.has_action("default") && n.has_action("d"));
        assert_eq!(n.actions.len(), MOST_ACTIONS);
        assert!(!n.has_action("e") && !n.has_action("odd") && !n.has_action("rm -rf /"));
    }

    #[test]
    fn a_snoozed_one_is_away_for_an_hour_and_then_pops_up_again() {
        let mut store = Store::default();
        let (now, wall) = (Instant::now(), SystemTime::now());
        let (first, _) = store.add(&request("first"), "", now);
        store.add(&request("second"), "", now);
        assert!(store.snooze(first, wall));
        assert!(!store.snooze(999, wall));
        assert_eq!((store.len(), store.snoozed()), (1, 1));
        assert!(store.popups().all(|n| n.id != first));
        // an update from its program does not bring it back
        let again = Request { replaces: first, ..request("updated") };
        store.add(&again, "", now);
        assert_eq!(store.snoozed(), 1);
        assert!(store.is_snoozed(first) && !store.is_snoozed(first + 1));
        // clearing the list leaves it
        assert_eq!(store.clear().len(), 1);
        assert!(!store.wake(now, wall + SNOOZE - Duration::from_secs(1)));
        assert!(store.wake(now, wall + SNOOZE));
        assert_eq!(store.popups().next().map(|n| n.summary.as_str()), Some("updated"));
        // the clock set back a day
        store.snooze(first, wall);
        assert!(store.wake(now, wall - Duration::from_secs(86_400)));
        // a critical update comes through
        store.snooze(first, wall);
        store.add(&Request { replaces: first, urgency: 2, ..request("now") }, "", now);
        assert_eq!(store.snoozed(), 0);
    }

    #[test]
    fn the_usual_time_is_as_set_and_a_read_popup_stays() {
        let mut store = Store::default();
        let now = Instant::now();
        store.set_usual(Duration::from_secs(20));
        let (read, _) = store.add(&request("read"), "", now);
        let own = Request { timeout: 2000, ..request("its own") };
        store.add(&own, "", now);
        store.hold(read);
        store.expire(now + Duration::from_secs(19));
        let left: Vec<u32> = store.popups().map(|n| n.id).collect();
        assert_eq!(left, [read], "the program's own time is kept to");
        store.expire(now + Duration::from_secs(3600));
        assert_eq!(store.popups().count(), 1);
        store.release(read, now);
        assert!(!store.expire(now + Duration::from_secs(19)).0);
        assert!(store.expire(now + Duration::from_secs(20)).0);
    }

    #[test]
    fn a_full_store_gives_up_others_before_a_snoozed_one() {
        let mut store = Store::default();
        let now = Instant::now();
        let (first, _) = store.add(&request("x"), "", now);
        store.snooze(first, SystemTime::now());
        let evicted = (0..MOST_KEPT).filter_map(|_| store.add(&request("x"), "", now).1).map(|n| n.id).last();
        assert_eq!(evicted, Some(first + 1));
        assert!(store.get(first).is_some());
    }

    #[test]
    fn ids_wrap_without_zero_or_a_repeat() {
        let mut store = Store {
            last_id: u32::MAX - 1,
            ..Default::default()
        };
        let now = Instant::now();
        assert_eq!(store.add(&request("a"), "", now).0, u32::MAX);
        assert_eq!(store.add(&request("b"), "", now).0, 1);
        store.last_id = u32::MAX;
        assert_eq!(store.add(&request("c"), "", now).0, 2);
    }
}
