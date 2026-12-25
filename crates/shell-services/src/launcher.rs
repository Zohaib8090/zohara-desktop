//! Launcher badges: the count, progress and urgent state that programs send on the session bus as
//! `com.canonical.Unity.LauncherEntry.Update` (Firefox, Thunderbird, Telegram, file managers); a program's marks go when
//! its bus name goes. What is kept of it: the values are merged and the programs limited (`shell_model::marks`). The bus
//! side is `shell_parts::launcher_bus`. Pure, so it is tested without a bus.

use shell_model::marks::{Badge, MOST_BADGES, progress_of};

/// Most launcher names kept for one bus name.
const MOST_PER_SENDER: usize = 4;

/// What a program said in one update. A field left out keeps what the program said before.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Props {
    pub count: Option<i64>,
    pub count_visible: Option<bool>,
    pub progress: Option<f64>,
    pub progress_visible: Option<bool>,
    pub urgent: Option<bool>,
}

impl Props {
    fn merge(&mut self, change: &Props) {
        self.count = change.count.or(self.count);
        self.count_visible = change.count_visible.or(self.count_visible);
        self.progress = change.progress.or(self.progress);
        self.progress_visible = change.progress_visible.or(self.progress_visible);
        self.urgent = change.urgent.or(self.urgent);
    }

    /// The badge the program shows, if it shows one. A count and a progress line are shown unless the program hides them.
    pub fn badge(&self) -> Option<Badge> {
        let count = self
            .count
            .filter(|_| self.count_visible.unwrap_or(true))
            .filter(|n| *n > 0);
        let progress = self
            .progress
            .filter(|_| self.progress_visible.unwrap_or(true))
            .and_then(progress_of);
        let urgent = self.urgent.unwrap_or(false);
        (count.is_some() || progress.is_some() || urgent).then_some(Badge {
            count,
            progress,
            urgent,
        })
    }
}

/// One message that matters: a program's launcher update, or a bus name that has no owner any more.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Update {
        sender: String,
        app: String,
        change: Props,
    },
    Gone {
        name: String,
    },
}

struct Entry {
    sender: String,
    app: String,
    props: Props,
}

/// The programs' launcher state. Each program is kept under its bus name and launcher name.
#[derive(Default)]
pub struct Store {
    entries: Vec<Entry>,
}

impl Store {
    pub fn apply(&mut self, event: Event) {
        match event {
            Event::Update {
                sender,
                app,
                change,
            } => {
                if let Some(entry) = self
                    .entries
                    .iter_mut()
                    .find(|e| e.sender == sender && e.app == app)
                {
                    entry.props.merge(&change);
                    return;
                }
                // one sender cannot push every other program's badge out: it loses its own oldest first
                let own = self.entries.iter().filter(|e| e.sender == sender).count();
                if own >= MOST_PER_SENDER {
                    if let Some(at) = self.entries.iter().position(|e| e.sender == sender) {
                        self.entries.remove(at);
                    }
                } else if self.entries.len() >= MOST_BADGES {
                    self.entries.remove(0);
                }
                let mut props = Props::default();
                props.merge(&change);
                self.entries.push(Entry { sender, app, props });
            }
            Event::Gone { name } => self.entries.retain(|e| e.sender != name),
        }
    }

    /// Forgets everything: the bus was lost, so names may have gone without our hearing of it.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Each program's launcher name and badge, for the programs that show one.
    pub fn badges(&self) -> Vec<(String, Badge)> {
        self.entries
            .iter()
            .filter_map(|e| e.props.badge().map(|badge| (e.app.clone(), badge)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(count: Option<i64>, progress: Option<f64>, urgent: Option<bool>) -> Props {
        Props {
            count,
            count_visible: Some(true),
            progress,
            progress_visible: Some(true),
            urgent,
        }
    }

    #[test]
    fn a_program_that_gives_a_count_shows_it_unless_it_hides_it() {
        let shown = props(Some(3), None, None);
        assert_eq!(shown.badge().and_then(|b| b.count), Some(3));
        let hidden = Props {
            count_visible: Some(false),
            ..shown.clone()
        };
        assert_eq!(hidden.badge(), None);
        assert_eq!(
            props(Some(0), None, None).badge(),
            None,
            "zero shows nothing"
        );
    }

    #[test]
    fn a_bad_progress_is_no_progress_and_urgent_alone_is_a_badge() {
        assert_eq!(props(None, Some(f64::NAN), None).badge(), None);
        assert_eq!(
            props(None, None, Some(true)).badge().map(|b| b.urgent),
            Some(true)
        );
    }

    #[test]
    fn a_later_update_keeps_what_it_leaves_out() {
        let mut store = Store::default();
        store.apply(Event::Update {
            sender: ":1.1".into(),
            app: "firefox.desktop".into(),
            change: props(Some(5), None, None),
        });
        store.apply(Event::Update {
            sender: ":1.1".into(),
            app: "firefox.desktop".into(),
            change: Props {
                progress: Some(0.5),
                progress_visible: Some(true),
                ..Props::default()
            },
        });
        let badges = store.badges();
        assert_eq!(badges.len(), 1);
        assert_eq!(badges[0].1.count, Some(5));
        assert_eq!(badges[0].1.progress, Some(0.5));
    }

    #[test]
    fn a_program_that_is_gone_takes_its_badges_with_it() {
        let mut store = Store::default();
        store.apply(Event::Update {
            sender: ":1.1".into(),
            app: "firefox.desktop".into(),
            change: props(Some(5), None, None),
        });
        store.apply(Event::Gone {
            name: ":1.1".into(),
        });
        assert!(store.badges().is_empty());
    }

    #[test]
    fn the_programs_kept_are_capped_and_the_oldest_goes() {
        let mut store = Store::default();
        for n in 0..=MOST_BADGES {
            let change = props(Some(1), None, None);
            store.apply(Event::Update {
                sender: format!(":1.{n}"),
                app: format!("app{n}"),
                change,
            });
        }
        let badges = store.badges();
        assert_eq!(badges.len(), MOST_BADGES);
        assert_eq!(badges[0].0, "app1", "the first one went");
    }

    #[test]
    fn one_sender_loses_its_own_oldest_and_not_the_others() {
        let mut store = Store::default();
        let update = |sender: &str, app: String| Event::Update {
            sender: sender.into(),
            app,
            change: props(Some(1), None, None),
        };
        store.apply(update(":1.1", "firefox".into()));
        for n in 0..MOST_BADGES * 2 {
            store.apply(update(":1.2", format!("flood{n}")));
        }
        let badges = store.badges();
        assert_eq!(badges.len(), 1 + MOST_PER_SENDER);
        assert_eq!(badges[0].0, "firefox");
        store.clear();
        assert!(store.badges().is_empty());
    }
}
