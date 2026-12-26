//! Signing out, restarting or shutting down asks the programs to close first (Lane D, D3). This is the state only: the
//! shell asks the windows to close, looks at them again on a timer, shows the card once the wait is over and runs the
//! action. Nothing here is killed, and nothing is forced: a program that keeps its window keeps the card up.

use crate::{WindowId, WindowInfo};

/// How long the windows get to close before the card lists the ones still open.
pub const WAIT_MS: u64 = 5_000;
/// Window titles the card lists; the rest are counted.
pub const LISTED: usize = 8;
/// The longest title the card keeps.
pub const TITLE_CHARS: usize = 80;
/// The title of a window that has none.
const UNTITLED: &str = "Untitled program";
/// The app id of the shell's own windows (its GTK application id), which are not asked to close.
const SHELL_APP: &str = "org.zohara.Shell";

/// The actions that wait: for the windows (not the two kinds of sleep) and for programs that block them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Logout,
    Restart,
    Shutdown,
    RestartFirmware,
    Sleep,
    Hibernate,
}

impl Action {
    /// The word the power menu and the start menu send for this action.
    pub fn from_word(word: &str) -> Option<Self> {
        match word {
            "logout" => Some(Self::Logout),
            "restart" => Some(Self::Restart),
            "shutdown" => Some(Self::Shutdown),
            "restart-firmware" => Some(Self::RestartFirmware),
            "sleep" => Some(Self::Sleep),
            "hibernate" => Some(Self::Hibernate),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Logout => "logout",
            Self::Restart => "restart",
            Self::Shutdown => "shutdown",
            Self::RestartFirmware => "restart-firmware",
            Self::Sleep => "sleep",
            Self::Hibernate => "hibernate",
        }
    }

    /// The name on the card's buttons: "Sign out anyway" and so on.
    pub fn label(self) -> &'static str {
        match self {
            Self::Logout => "Sign out",
            Self::Restart | Self::RestartFirmware => "Restart",
            Self::Shutdown => "Shut down",
            Self::Sleep => "Sleep",
            Self::Hibernate => "Hibernate",
        }
    }

    /// A sleep leaves every program running: no window is asked to close.
    pub fn sleeps(self) -> bool {
        matches!(self, Self::Sleep | Self::Hibernate)
    }

    /// The word of `logind`'s inhibitor locks that holds this action back; none for signing out.
    pub fn blocked_by(self) -> Option<&'static str> {
        match self {
            Self::Logout => None,
            Self::Restart | Self::Shutdown | Self::RestartFirmware => Some("shutdown"),
            Self::Sleep | Self::Hibernate => Some("sleep"),
        }
    }
}

/// What the card shows: the action, the programs that block it, the titles listed and how many more windows are open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub action: Action,
    pub blockers: Vec<String>,
    pub titles: Vec<String>,
    pub more: usize,
}

/// What the shell does after a change: ask these windows to close, show or refresh the card, run the action.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Step {
    pub close: Vec<WindowId>,
    pub card: Option<Card>,
    pub run: Option<Action>,
}

#[derive(Debug)]
struct Pending {
    action: Action,
    started: u64,
    card: Option<Card>,
    /// The programs that block the action, as the card names them.
    blockers: Vec<String>,
}

/// The one request that may be waiting. A second request while it waits only replaces the action.
#[derive(Debug, Default)]
pub struct SessionEnd {
    pending: Option<Pending>,
}

impl SessionEnd {
    /// Whether a request is waiting, so the shell keeps its timer going.
    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Whether the card is up.
    pub fn has_card(&self) -> bool {
        self.pending.as_ref().is_some_and(|p| p.card.is_some())
    }

    /// The waiting action, while programs block it: the shell asks about them again.
    pub fn blocked(&self) -> Option<Action> {
        self.pending.as_ref().filter(|p| !p.blockers.is_empty()).map(|p| p.action)
    }

    /// The programs that block `action` now. An answer about an action no longer waiting is dropped.
    pub fn set_blockers(&mut self, action: Action, blockers: Vec<String>) {
        if let Some(pending) = self.pending.as_mut().filter(|p| p.action == action) {
            pending.blockers = blockers;
        }
    }

    /// A request at `now` (milliseconds on any clock that only grows), with the programs that block it. With no window
    /// open and nothing blocking the action runs at once. Otherwise every open window is asked to close (a sleep asks
    /// none) and the wait starts; with only blockers the card is shown at once. A second request replaces the first;
    /// between a sleep and another action it starts afresh.
    pub fn request(&mut self, action: Action, now: u64, windows: &[WindowInfo], blockers: Vec<String>) -> Step {
        if self.pending.as_ref().is_some_and(|p| p.action.sleeps() != action.sleeps()) {
            self.pending = None;
        }
        if let Some(pending) = self.pending.as_mut() {
            pending.action = action;
            pending.blockers = blockers;
            if pending.card.is_some() {
                return self.tick(now, windows);
            }
            return Step::default();
        }
        let open = if action.sleeps() { Vec::new() } else { open_windows(windows) };
        if open.is_empty() && blockers.is_empty() {
            return Step { run: Some(action), ..Step::default() };
        }
        let ids: Vec<WindowId> = open.iter().map(|w| w.id.clone()).collect();
        let card = open.is_empty().then(|| card_for(action, &open, &blockers));
        self.pending = Some(Pending { action, started: now, card: card.clone(), blockers });
        Step { close: ids, card, run: None }
    }

    /// Looks at the windows again. A window that opened during the wait is never asked to close: it is most often the
    /// program's own Save question, which a close would answer with Cancel before the person had seen it. After the
    /// wait the card shows the windows still open, and is refreshed when the card would change. When none is left and
    /// nothing blocks, the action runs and the request is over.
    pub fn tick(&mut self, now: u64, windows: &[WindowInfo]) -> Step {
        let Some(pending) = self.pending.as_mut() else {
            return Step::default();
        };
        let open = if pending.action.sleeps() { Vec::new() } else { open_windows(windows) };
        if open.is_empty() && pending.blockers.is_empty() {
            let action = pending.action;
            self.pending = None;
            return Step { run: Some(action), ..Step::default() };
        }
        let mut step = Step::default();
        if open.is_empty() || pending.card.is_some() || now.saturating_sub(pending.started) >= WAIT_MS {
            let card = card_for(pending.action, &open, &pending.blockers);
            if pending.card.as_ref() != Some(&card) {
                pending.card = Some(card.clone());
                step.card = Some(card);
            }
        }
        step
    }

    /// "Go back": the request is dropped, and the windows that were told to close are left as they are. Returns
    /// whether there was a request to drop.
    pub fn go_back(&mut self) -> bool {
        self.pending.take().is_some()
    }

    /// "<action> anyway": the request is over, and its action runs now. The flag says that programs still block it.
    pub fn anyway(&mut self) -> Option<(Action, bool)> {
        self.pending.take().map(|pending| (pending.action, !pending.blockers.is_empty()))
    }
}

/// The windows the shell asks to close: all of them except its own.
fn open_windows(windows: &[WindowInfo]) -> Vec<&WindowInfo> {
    windows
        .iter()
        .filter(|w| w.app_id.as_ref().is_none_or(|app| app.0 != SHELL_APP))
        .collect()
}

fn card_for(action: Action, open: &[&WindowInfo], blockers: &[String]) -> Card {
    let titles: Vec<String> = open.iter().map(|w| clean_title(&w.title)).collect();
    let (titles, more) = list_titles(&titles);
    Card { action, blockers: blockers.iter().take(LISTED).cloned().collect(), titles, more }
}

/// The first titles for the card, and how many windows are left out.
pub fn list_titles(titles: &[String]) -> (Vec<String>, usize) {
    let listed = titles.iter().take(LISTED).cloned().collect();
    (listed, titles.len().saturating_sub(LISTED))
}

/// A title as the card shows it: control and bidi marks are removed, runs of spaces made one, the length cut, and an
/// empty title named.
pub fn clean_title(raw: &str) -> String {
    let kept: String = raw.chars().filter(|c| !is_bidi_mark(*c)).collect();
    let words: Vec<String> = kept
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    let joined = words.join(" ");
    if joined.is_empty() {
        return UNTITLED.to_owned();
    }
    joined.chars().take(TITLE_CHARS).collect()
}

fn is_bidi_mark(c: char) -> bool {
    matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AppId, WorkspaceId};

    fn window(id: &str, title: &str) -> WindowInfo {
        WindowInfo {
            id: WindowId::from(id),
            title: title.to_owned(),
            app_id: Some(AppId::from("editor")),
            workspace_id: Some(WorkspaceId::from("1")),
            output_id: None,
            active: false,
            minimized: false,
            maximized: false,
            fullscreen: false,
        }
    }

    fn ids(list: &[&str]) -> Vec<WindowId> {
        list.iter().map(|id| WindowId::from(*id)).collect()
    }

    #[test]
    fn no_window_runs_the_action_at_once() {
        let mut end = SessionEnd::default();
        let step = end.request(Action::Shutdown, 0, &[], Vec::new());
        assert_eq!(step, Step { run: Some(Action::Shutdown), ..Step::default() });
        assert!(!end.is_pending());
    }

    #[test]
    fn the_shells_own_windows_are_not_asked() {
        let mut end = SessionEnd::default();
        let mut mine = window("shell", "Edit screenshot");
        mine.app_id = Some(AppId::from(SHELL_APP));
        let step = end.request(Action::Restart, 0, &[mine.clone()], Vec::new());
        assert_eq!(step, Step { run: Some(Action::Restart), ..Step::default() });
        let step = end.request(Action::Restart, 0, &[mine, window("a", "A")], Vec::new());
        assert_eq!(step.close, ids(&["a"]));
    }

    #[test]
    fn windows_that_close_in_time_run_the_action_without_a_card() {
        let mut end = SessionEnd::default();
        let open = vec![window("a", "Notes"), window("b", "Files")];
        let step = end.request(Action::Logout, 0, &open, Vec::new());
        assert_eq!(step.close, ids(&["a", "b"]));
        assert_eq!(step.card, None);
        assert_eq!(step.run, None);
        let step = end.tick(1_000, &[window("b", "Files")]);
        assert_eq!(step, Step { close: vec![], card: None, run: None });
        let step = end.tick(2_000, &[]);
        assert_eq!(step, Step { close: vec![], card: None, run: Some(Action::Logout) });
        assert!(!end.is_pending());
    }

    #[test]
    fn a_window_still_open_after_the_wait_shows_the_card_once() {
        let mut end = SessionEnd::default();
        let open = vec![window("a", "Draft"), window("b", "Mail")];
        end.request(Action::Shutdown, 0, &open, Vec::new());
        assert_eq!(end.tick(4_999, &open).card, None, "no card before the 5 s wait is over");
        let step = end.tick(WAIT_MS, &open);
        assert_eq!(
            step.card,
            Some(Card { blockers: vec![], action: Action::Shutdown, titles: vec!["Draft".into(), "Mail".into()], more: 0 })
        );
        assert_eq!(step.close, vec![], "windows already asked are not asked again");
        assert_eq!(end.tick(WAIT_MS + 250, &open), Step::default(), "an unchanged card is not shown again");
    }

    #[test]
    fn a_later_close_refreshes_the_card_and_the_last_one_runs_the_action() {
        let mut end = SessionEnd::default();
        let open = vec![window("a", "Draft"), window("b", "Mail")];
        end.request(Action::Restart, 0, &open, Vec::new());
        end.tick(WAIT_MS, &open);
        let step = end.tick(WAIT_MS + 500, &[window("b", "Mail")]);
        assert_eq!(
            step.card,
            Some(Card { blockers: vec![], action: Action::Restart, titles: vec!["Mail".into()], more: 0 })
        );
        let step = end.tick(WAIT_MS + 750, &[]);
        assert_eq!(step.run, Some(Action::Restart));
        assert_eq!(step.card, None);
        assert!(!end.is_pending());
    }

    #[test]
    fn a_save_question_that_opens_during_the_wait_is_left_to_the_person() {
        let mut end = SessionEnd::default();
        end.request(Action::Logout, 0, &[window("a", "Draft")], Vec::new());
        let asking = [window("a", "Draft"), window("c", "Save changes?")];
        let step = end.tick(250, &asking);
        assert_eq!(step, Step::default(), "it is not told to close");
        let step = end.tick(WAIT_MS, &asking);
        assert_eq!(step.close, vec![]);
        assert_eq!(step.card.map(|c| c.titles), Some(vec!["Draft".to_owned(), "Save changes?".to_owned()]));
        // the dialog alone still holds the action back
        assert_eq!(end.tick(WAIT_MS + 250, &asking[1..]).run, None);
        assert_eq!(end.tick(WAIT_MS + 500, &[]).run, Some(Action::Logout));
    }

    #[test]
    fn a_second_request_replaces_the_action_and_asks_nothing_again() {
        let mut end = SessionEnd::default();
        let open = vec![window("a", "Draft")];
        end.request(Action::Logout, 0, &open, Vec::new());
        let step = end.request(Action::Shutdown, 100, &open, Vec::new());
        assert_eq!(step, Step::default(), "still waiting, no card yet");
        let step = end.tick(WAIT_MS, &open);
        assert_eq!(step.card.map(|c| c.action), Some(Action::Shutdown));
        let step = end.request(Action::Restart, WAIT_MS + 10, &open, Vec::new());
        assert_eq!(step.card, Some(Card { blockers: vec![], action: Action::Restart, titles: vec!["Draft".into()], more: 0 }));
        assert_eq!(end.tick(WAIT_MS + 20, &[]).run, Some(Action::Restart));
    }

    #[test]
    fn go_back_drops_the_request_and_nothing_runs_after_it() {
        let mut end = SessionEnd::default();
        let open = vec![window("a", "Draft")];
        end.request(Action::Shutdown, 0, &open, Vec::new());
        end.tick(WAIT_MS, &open);
        assert!(end.go_back());
        assert!(!end.is_pending());
        assert_eq!(end.tick(WAIT_MS + 1_000, &[]), Step::default());
        assert!(!end.go_back(), "a second Go back has nothing to drop");
    }

    #[test]
    fn anyway_runs_the_action_at_once_and_ends_the_request() {
        let mut end = SessionEnd::default();
        let open = vec![window("a", "Draft")];
        end.request(Action::Restart, 0, &open, Vec::new());
        end.tick(WAIT_MS, &open);
        assert_eq!(end.anyway(), Some((Action::Restart, false)));
        assert_eq!(end.anyway(), None);
        assert_eq!(end.tick(WAIT_MS + 1_000, &[]), Step::default());
    }

    #[test]
    fn the_list_keeps_eight_titles_and_counts_the_rest() {
        let titles: Vec<String> = (0..11).map(|i| format!("W{i}")).collect();
        let (listed, more) = list_titles(&titles);
        assert_eq!(listed.len(), LISTED);
        assert_eq!(listed.last().map(String::as_str), Some("W7"));
        assert_eq!(more, 3);
        assert_eq!(list_titles(&titles[..2]), (titles[..2].to_vec(), 0));
    }

    #[test]
    fn titles_lose_control_and_bidi_marks_and_long_ones_are_cut() {
        assert_eq!(clean_title("Notes\n\u{7}  for\tyou\u{202e}!"), "Notes for you!");
        assert_eq!(clean_title("\u{200f}a\u{200e}b\u{061c}"), "ab");
        assert_eq!(clean_title("   \n\t "), UNTITLED);
        assert_eq!(clean_title(&"n".repeat(300)).chars().count(), TITLE_CHARS);
    }

    #[test]
    fn the_words_and_names_of_the_actions() {
        for action in [Action::Logout, Action::Restart, Action::Shutdown, Action::RestartFirmware, Action::Sleep, Action::Hibernate] {
            assert_eq!(Action::from_word(action.word()), Some(action));
        }
        assert_eq!(Action::from_word("lock"), None);
        assert_eq!(Action::Logout.label(), "Sign out");
        assert_eq!(Action::Shutdown.label(), "Shut down");
    }

    fn backup() -> Vec<String> {
        vec!["Backup: Copying files".to_owned()]
    }

    #[test]
    fn a_blocker_with_no_window_shows_the_card_at_once() {
        for action in [Action::Shutdown, Action::Sleep] {
            let mut end = SessionEnd::default();
            let step = end.request(action, 0, &[], backup());
            assert_eq!(step.card, Some(Card { action, blockers: backup(), titles: vec![], more: 0 }));
            assert_eq!(step.run, None);
            assert_eq!(end.blocked(), Some(action));
            assert_eq!(end.anyway(), Some((action, true)));
            assert_eq!(end.blocked(), None);
        }
    }

    #[test]
    fn a_blocker_that_goes_away_lets_the_action_run() {
        let mut end = SessionEnd::default();
        end.request(Action::Hibernate, 0, &[], backup());
        assert_eq!(end.tick(1_000, &[]), Step::default());
        end.set_blockers(Action::Shutdown, vec![]);
        assert_eq!(end.tick(2_000, &[]).run, None, "an answer about another action is dropped");
        end.set_blockers(Action::Hibernate, vec![]);
        assert_eq!(end.tick(3_000, &[]).run, Some(Action::Hibernate));
        assert!(!end.is_pending());
    }

    #[test]
    fn a_sleep_closes_no_window_and_replaces_a_waiting_restart() {
        let open = vec![window("a", "Draft")];
        let mut end = SessionEnd::default();
        let step = end.request(Action::Sleep, 0, &open, vec![]);
        assert_eq!(step, Step { run: Some(Action::Sleep), ..Step::default() });
        end.request(Action::Restart, 0, &open, vec![]);
        let step = end.request(Action::Sleep, 10, &open, vec![]);
        assert_eq!(step, Step { run: Some(Action::Sleep), ..Step::default() });
        assert!(!end.is_pending(), "the restart is not waiting any more");
        end.request(Action::Sleep, 20, &open, backup());
        let step = end.request(Action::Shutdown, 30, &open, vec![]);
        assert_eq!((step.close, step.card, step.run), (ids(&["a"]), None, None));
        assert!(!end.has_card());
    }

    #[test]
    fn with_windows_and_blockers_the_card_waits_and_stays_for_the_blocker() {
        let open = vec![window("a", "Draft")];
        let mut end = SessionEnd::default();
        let step = end.request(Action::Shutdown, 0, &open, backup());
        assert_eq!((step.close, step.card), (ids(&["a"]), None));
        let card = end.tick(WAIT_MS, &open).card.expect("a card");
        assert_eq!((card.blockers, card.titles), (backup(), vec!["Draft".to_owned()]));
        let step = end.tick(WAIT_MS + 250, &[]);
        assert_eq!(step.run, None);
        assert_eq!(step.card.map(|c| (c.blockers, c.titles)), Some((backup(), vec![])));
    }
}
