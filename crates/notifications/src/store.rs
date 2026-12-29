//! The notifications that are kept, and which of them are popups. Time is passed in, so it can be tested.

use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime};

use crate::{clean, markup};

/// How many are kept; the oldest goes when one more comes.
pub const MOST_KEPT: usize = 50;
/// How many popups are on the screen at once.
pub const MOST_POPUPS: usize = 4;
/// How many buttons one notification may have, besides what a click on it does.
pub const MOST_ACTIONS: usize = 4;
/// How many popups of one program are on the screen at once; the rest are counted, not shown.
pub const MOST_POPUPS_PER_APP: usize = 3;
/// The action that asks for a written answer.
pub const REPLY_KEY: &str = "inline-reply";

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
    /// The `value` hint (a progress from 0 to 100, cut to that range): a progress bar, updated in place.
    pub value: Option<i32>,
    /// The `action-icons` hint: the actions' keys are names of icons.
    pub action_icons: bool,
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
    /// The `desktop-entry` hint, cleaned: the launcher name of the program (`org.gnome.Nautilus`), or empty.
    pub desktop_entry: String,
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
    /// The progress of a progress bar, 0 to 100.
    pub value: Option<u8>,
    /// Its buttons are drawn as the icons their keys name.
    pub action_icons: bool,
    /// It takes a written answer (the `inline-reply` action): the words to show in the empty box.
    pub reply: Option<String>,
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

    /// Whether a card that shows this one can show `new` by changing what is there: nothing else differs, or it is a
    /// progress bar and only its value and words do. A reply box belongs to one sender.
    pub fn changes_in_place(&self, new: &Self) -> bool {
        let words = self.summary == new.summary && self.runs == new.runs;
        let progress = self.value.is_some() && new.value.is_some() && self.body.is_empty() == new.body.is_empty();
        (progress || (words && self.value == new.value))
            && (self.id, &self.app, &self.icon, self.at) == (new.id, &new.app, &new.icon, new.at)
            && (&self.actions, self.has_default, &self.reply) == (&new.actions, new.has_default, &new.reply)
            && (self.critical, self.transient, self.resident) == (new.critical, new.transient, new.resident)
            && self.action_icons == new.action_icons
            && (self.reply.is_none() || self.sender == new.sender)
    }
}

/// The notifications of one program, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group<'a> {
    pub app: &'a str,
    pub items: Vec<&'a Notification>,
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
    /// The most pop-ups at once; None: `MOST_POPUPS`.
    most: Option<usize>,
}

impl Store {
    pub fn set_most(&mut self, most: usize) {
        self.most = Some(most);
    }

    /// Takes one in. Returns its id and the one that had to go for it, if any.
    pub fn add(
        &mut self,
        request: &Request<'_>,
        sender: &str,
        now: Instant,
    ) -> (u32, Option<Notification>) {
        let replaces = if self.replaceable(request.replaces, sender, request.app) {
            request.replaces
        } else {
            0
        };
        let at = self.items.iter().position(|n| n.id == replaces);
        let replaced = self.close(replaces);
        // a progress bar updated in place keeps its place, its pop-up time and its popup state
        // one that has just become critical is shown anew instead
        let raised = request.urgency >= 2 && replaced.as_ref().is_some_and(|old| !old.critical);
        let in_place = at.filter(|_| request.value.is_some() && replaced.is_some() && !raised);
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
        let mut reply = None;
        for pair in request.actions.as_chunks::<2>().0 {
            let Some(key) = clean::action_key(pair[0]) else {
                continue;
            };
            if key == "default" {
                has_default = true;
            } else if key == REPLY_KEY {
                reply = Some(clean::line(pair[1], clean::LABEL));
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
        let mut item = Notification {
            id,
            sender: sender.to_owned(),
            app: clean::line(request.app, clean::APP),
            desktop_entry: clean::line(request.desktop_entry, clean::APP),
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
            value: request.value.map(|v| v.clamp(0, 100) as u8),
            action_icons: request.action_icons,
            reply,
            popup: snoozed.is_none(),
            deadline: stays.filter(|_| !held && snoozed.is_none()).map(|d| now + d),
            stays,
            held,
            snoozed,
        };
        match (in_place, replaced) {
            (Some(at), Some(old)) => {
                item.at = old.at;
                item.popup = old.popup;
                // the same time asked for does not start again; another one is taken
                if item.stays == old.stays {
                    item.deadline = old.deadline;
                } else if !old.popup {
                    item.deadline = None;
                }
                item.snoozed = old.snoozed;
                item.held = old.held;
                self.items.insert(at.min(self.items.len()), item);
            }
            _ => self.items.push(item),
        }
        let evicted = (self.items.len() > MOST_KEPT).then(|| {
            // one that was put away to be seen again goes late, and one the person is busy with too
            let at = (self.items.iter().position(|n| n.snoozed.is_none() && !n.held && n.id != id))
                .or_else(|| self.items.iter().position(|n| n.id != id));
            self.items.remove(at.unwrap_or(0))
        });
        (id, evicted)
    }

    /// Whether `replaces_id` may take the place of that one: only for the same connection or a program of the same name
    /// (`notify-send -r` is a new connection each time), so no program writes over another's.
    pub fn replaceable(&self, id: u32, sender: &str, app: &str) -> bool {
        self.get(id)
            .is_some_and(|old| {
                old.sender == sender || (!old.app.is_empty() && old.app == clean::line(app, clean::APP))
            })
    }

    /// A program left the bus: nobody would hear an answer, so its reply boxes go. True when one did.
    pub fn sender_left(&mut self, sender: &str) -> bool {
        let mut any = false;
        for n in self.items.iter_mut().filter(|n| n.sender == sender && n.reply.is_some()) {
            n.reply = None;
            any = true;
        }
        any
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

    /// Those to show on the screen, newest first: at most `MOST_POPUPS_PER_APP` of one program.
    pub fn popups(&self) -> impl Iterator<Item = &Notification> {
        self.popups_where(|_| true)
    }

    /// The same of those `wanted` lets through (do not disturb, a program with pop-ups off).
    pub fn popups_where<'a>(
        &'a self,
        wanted: impl Fn(&Notification) -> bool + 'a,
    ) -> impl Iterator<Item = &'a Notification> {
        let mut per_app: HashMap<&str, usize> = HashMap::new();
        self.list()
            .filter(move |n| {
                if !n.popup || !wanted(n) {
                    return false;
                }
                let shown = per_app.entry(n.app.as_str()).or_insert(0);
                *shown += 1;
                *shown <= MOST_POPUPS_PER_APP
            })
            .take(self.most.unwrap_or(MOST_POPUPS))
    }

    /// The pop-ups that are not shown: over the most per program, or over the most on the screen.
    pub fn popups_left_out(&self) -> usize {
        self.left_out_where(|_| true)
    }

    pub fn left_out_where(&self, wanted: impl Fn(&Notification) -> bool) -> usize {
        let all = self.list().filter(|n| n.popup && wanted(n)).count();
        all.saturating_sub(self.popups_where(&wanted).count())
    }

    /// The kept notifications by program, newest group first; each group newest first.
    pub fn groups(&self) -> Vec<Group<'_>> {
        let mut groups: Vec<Group<'_>> = Vec::new();
        for n in self.list() {
            match groups.iter_mut().find(|g| g.app == n.app) {
                Some(group) => group.items.push(n),
                None => groups.push(Group {
                    app: &n.app,
                    items: vec![n],
                }),
            }
        }
        groups
    }

    /// Takes out all of one program's that are in the list, as `clear` does for all. Those put away stay.
    pub fn clear_app(&mut self, app: &str) -> Vec<Notification> {
        let (gone, kept) = std::mem::take(&mut self.items)
            .into_iter()
            .partition(|n| n.snoozed.is_none() && n.app == app);
        self.items = kept;
        gone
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
        // all from one program: no more than its own most on the screen
        assert_eq!(store.popups().count(), MOST_POPUPS_PER_APP);
        assert_eq!(store.popups().next().map(|n| n.id), Some(51));
        assert_eq!(store.popups_left_out(), MOST_KEPT - MOST_POPUPS_PER_APP);
    }

    #[test]
    fn popups_of_many_programs_fill_the_screen_up_to_its_most() {
        let mut store = Store::default();
        let now = Instant::now();
        for app in ["a", "b", "c", "d", "e"] {
            let each = Request { app, ..request("x") };
            store.add(&each, "", now);
            store.add(&each, "", now);
        }
        assert_eq!(store.popups().count(), MOST_POPUPS);
        store.set_most(2);
        assert_eq!((store.popups().count(), store.popups_left_out()), (2, 8));
        store.set_most(MOST_POPUPS);
        assert_eq!(store.popups_left_out(), 10 - MOST_POPUPS);
    }

    #[test]
    fn a_program_is_one_group_newest_first_and_clears_as_a_whole() {
        let mut store = Store::default();
        let now = Instant::now();
        let mail = |summary| Request { app: "Mail", ..request(summary) };
        store.add(&mail("1"), "", now);
        store.add(&Request { app: "Chat", ..request("2") }, "", now);
        store.add(&mail("3"), "", now);
        let groups = store.groups();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].app, "Mail");
        let mails: Vec<&str> = groups[0].items.iter().map(|n| n.summary.as_str()).collect();
        assert_eq!(mails, ["3", "1"]);
        assert_eq!(groups[1].app, "Chat");
        let gone = store.clear_app("Mail");
        assert_eq!(gone.len(), 2);
        assert_eq!(store.len(), 1);
        assert_eq!(store.groups()[0].app, "Chat");
    }

    #[test]
    fn a_progress_bar_updates_in_place_without_moving_or_sounding_again() {
        let mut store = Store::default();
        let now = Instant::now();
        store.set_usual(Duration::from_secs(10));
        let (bar, _) = store.add(&Request { value: Some(10), ..request("copy") }, "", now);
        store.add(&request("other"), "", now + Duration::from_secs(1));
        let deadline_before = store.get(bar).and_then(|n| n.deadline);
        let later = now + Duration::from_secs(6);
        let update = Request { replaces: bar, value: Some(250), ..request("copy") };
        assert_eq!(store.add(&update, "", later).0, bar);
        let n = store.get(bar).unwrap();
        assert_eq!(n.value, Some(100), "the value is cut to the range");
        assert_eq!(n.deadline, deadline_before, "its pop-up time is not restarted");
        let order: Vec<u32> = store.list().map(|n| n.id).collect();
        assert_eq!(order, [bar + 1, bar], "it stays where it was in the list");
    }

    #[test]
    fn a_progress_update_with_another_time_takes_it() {
        let mut store = Store::default();
        let now = Instant::now();
        let bar = Request { value: Some(1), timeout: 0, ..request("copy") };
        let (id, _) = store.add(&bar, "", now);
        store.add(&Request { replaces: id, value: Some(100), timeout: 2000, ..request("done") }, "", now);
        assert!(!store.expire(now + Duration::from_secs(1)).0);
        assert!(store.expire(now + Duration::from_secs(2)).0, "a finished copy does not stay for ever");
    }

    #[test]
    fn a_card_changes_in_place_only_for_a_progress_bar() {
        let mut store = Store::default();
        let now = Instant::now();
        let bar = Request { app: "copy", value: Some(1), ..request("1 of 9") };
        let (id, _) = store.add(&bar, ":1.1", now);
        let first = store.get(id).unwrap().clone();
        // notify-send is a new connection each time
        store.add(&Request { replaces: id, value: Some(50), summary: "5 of 9", ..bar.clone() }, ":1.2", now);
        let next = store.get(id).unwrap().clone();
        assert!(first.changes_in_place(&next));
        store.add(&Request { replaces: id, actions: vec!["x", "Stop"], ..bar.clone() }, ":1.2", now);
        assert!(!next.changes_in_place(store.get(id).unwrap()), "a new button is drawn anew");
        let (plain, _) = store.add(&request("a"), ":1.1", now);
        let old = store.get(plain).unwrap().clone();
        assert!(old.changes_in_place(&old));
        store.add(&Request { replaces: plain, ..request("b") }, ":1.1", now);
        assert!(!old.changes_in_place(store.get(plain).unwrap()));
    }

    #[test]
    fn a_held_one_is_not_the_one_a_flood_pushes_out() {
        let mut store = Store::default();
        let now = Instant::now();
        let (read, _) = store.add(&request("being answered"), "", now);
        store.hold(read);
        for _ in 0..MOST_KEPT * 2 {
            store.add(&request("flood"), "", now);
        }
        assert!(store.get(read).is_some());
        assert_eq!(store.len(), MOST_KEPT);
    }

    #[test]
    fn a_program_that_left_takes_its_reply_boxes_with_it() {
        let mut store = Store::default();
        let now = Instant::now();
        let asking = || Request { actions: vec!["inline-reply", "Answer"], ..request("?") };
        let (gone, _) = store.add(&asking(), ":1.1", now);
        let (stays, _) = store.add(&asking(), ":1.2", now);
        assert!(!store.sender_left(":1.9"));
        assert!(store.sender_left(":1.1"));
        assert!(store.get(gone).is_some_and(|n| n.reply.is_none()));
        assert!(store.get(stays).is_some_and(|n| n.reply.is_some()));
    }

    #[test]
    fn the_reply_action_is_a_box_not_a_button_and_a_raised_bar_pops_up_again() {
        let mut store = Store::default();
        let now = Instant::now();
        let actions = vec!["a", "A", "b", "B", "c", "C", "d", "D", "inline-reply", "Answer"];
        let (id, _) = store.add(&Request { actions, value: Some(1), ..request("x") }, "", now);
        let n = store.get(id).unwrap();
        assert_eq!((n.actions.len(), n.reply.as_deref()), (MOST_ACTIONS, Some("Answer")));
        assert!(!n.has_action("inline-reply"));
        store.without_popup(id);
        store.add(&Request { replaces: id, value: Some(2), urgency: 2, ..request("failed") }, "", now);
        assert!(store.get(id).is_some_and(|n| n.popup));
    }

    #[test]
    fn a_replacement_keeps_the_id_and_an_unknown_one_gets_a_new_one() {
        let mut store = Store::default();
        let now = Instant::now();
        let (first, _) = store.add(&Request { app: "volume", ..request("one") }, ":1.1", now);
        let again = Request {
            replaces: first,
            ..request("two")
        };
        assert!(!store.replaceable(first, ":1.2", ""), "no name is not the same name");
        let again = Request { app: "volume", ..again };
        assert_eq!(store.add(&again, ":1.2", now).0, first);
        assert_eq!(store.len(), 1);
        // another program under another name writes over nothing
        let stranger = Request { replaces: first, app: "Other", ..request("evil") };
        assert_ne!(store.add(&stranger, ":1.9", now).0, first);
        assert_eq!(store.get(first).map(|n| n.summary.as_str()), Some("two"));
        store.close(first + 1);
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
    fn a_hover_hold_restarts_the_full_time_and_a_gone_id_is_harmless() {
        let mut store = Store::default();
        let now = Instant::now();
        store.set_usual(Duration::from_secs(5));
        let (id, _) = store.add(&request("looked at"), "", now);
        // the pointer rests for 12 s: the time does not run
        store.hold(id);
        assert!(!store.expire(now + Duration::from_secs(12)).0);
        assert_eq!(store.popups().count(), 1);
        // it leaves at 12 s: the full five seconds again
        let left = now + Duration::from_secs(12);
        store.release(id, left);
        assert!(!store.expire(left + Duration::from_millis(4_999)).0);
        assert!(store.expire(left + Duration::from_secs(5)).0);
        // a release for one that is gone (or never held) changes nothing
        store.release(id, left);
        store.release(id + 99, left);
        assert_eq!(store.popups().count(), 0);
    }

    #[test]
    fn the_desktop_entry_is_kept_on_the_notification() {
        let mut store = Store::default();
        let now = Instant::now();
        let (id, _) = store.add(&Request { desktop_entry: "org.gnome.Nautilus", ..request("x") }, "", now);
        assert_eq!(store.get(id).map(|n| n.desktop_entry.as_str()), Some("org.gnome.Nautilus"));
        let (plain, _) = store.add(&request("y"), "", now);
        assert_eq!(store.get(plain).map(|n| n.desktop_entry.is_empty()), Some(true));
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
