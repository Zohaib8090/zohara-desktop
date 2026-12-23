//! The notifications that are kept, and which of them are popups. Time is passed in, so it can be tested.

use std::time::{Duration, Instant};

use crate::clean;

/// How many are kept; the oldest goes when one more comes.
pub const MOST_KEPT: usize = 50;
/// How many popups are on the screen at once.
pub const MOST_POPUPS: usize = 4;
/// How many buttons one notification may have, besides what a click on it does.
pub const MOST_ACTIONS: usize = 4;

const USUAL: Duration = Duration::from_secs(5);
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
    pub body: String,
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
            t if t < 0 => (!critical).then_some(USUAL),
            t => Some(Duration::from_millis(
                t.clamp(SHORTEST, LONGEST).unsigned_abs().into(),
            )),
        };
        self.items.push(Notification {
            id,
            sender: sender.to_owned(),
            app: clean::line(request.app, clean::APP),
            icon: clean::icon_name(request.icon)
                .or_else(|| clean::icon_name(request.desktop_entry)),
            summary: clean::line(request.summary, clean::SUMMARY),
            body: clean::block(request.body, clean::BODY),
            actions,
            has_default,
            critical,
            transient: request.transient,
            resident: request.resident,
            popup: true,
            deadline: stays.map(|d| now + d),
        });
        let evicted = (self.items.len() > MOST_KEPT).then(|| self.items.remove(0));
        (id, evicted)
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

    pub fn clear(&mut self) -> Vec<Notification> {
        std::mem::take(&mut self.items)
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

    /// All of them, newest first.
    pub fn list(&self) -> impl Iterator<Item = &Notification> {
        self.items.iter().rev()
    }

    /// Those to show on the screen, newest first.
    pub fn popups(&self) -> impl Iterator<Item = &Notification> {
        self.list().filter(|n| n.popup).take(MOST_POPUPS)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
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
