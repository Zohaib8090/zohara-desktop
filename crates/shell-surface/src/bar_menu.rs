//! The menu of an empty part of a bar: a right click, or a press held about 600 ms (a finger on a touch screen), on the
//! bar's own background or on a spacer. Its entries: Task manager (only when one is installed), Show desktop, Run a
//! command, and Settings (only when installed). A button or any other part keeps its own menu. Escape or a press outside
//! closes it (a popover does that). While it is open the bar stays shown. Nothing opens while the screen is locked.

use std::cell::Cell;
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk4::gdk::{InputSource, Rectangle};
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, Button, EventControllerMotion, EventSequenceState, GestureClick, GestureLongPress, Orientation,
    PickFlags, Popover, glib,
};

use crate::bar::SurfaceEventCallback;

/// How long a press is held for the menu. The long press waits for `gtk-long-press-time` (500 ms) times this factor.
const HOLD_FACTOR: f64 = 1.2;
/// After the menu closes, how long the pointer has to come back to the bar before an auto-hiding bar goes.
const LET_GO_AFTER: Duration = Duration::from_millis(250);

/// What an entry does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    TaskManager,
    ShowDesktop,
    RunCommand,
    Settings,
}

/// One entry of the menu: its label and what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub label: &'static str,
    pub action: Action,
}

/// The entries that are there, top to bottom. `tasks` and `settings` say whether those programs are installed.
pub fn items(tasks: bool, settings: bool) -> Vec<Entry> {
    let entry = |label, action| Entry { label, action };
    let mut out = Vec::new();
    if tasks {
        out.push(entry("Task manager", Action::TaskManager));
    }
    out.push(entry("Show desktop", Action::ShowDesktop));
    out.push(entry("Run a command", Action::RunCommand));
    if settings {
        out.push(entry("Settings", Action::Settings));
    }
    out
}

/// The event the shell acts on for an entry (the same ones as the power menu). Show desktop is not an event: it is
/// asked of the compositor directly.
pub fn event(action: Action) -> Option<&'static str> {
    match action {
        Action::TaskManager => Some("tasks:open"),
        Action::RunCommand => Some("run:open"),
        Action::Settings => Some("settings:open"),
        Action::ShowDesktop => None,
    }
}

/// Attaches the menu to a bar's content box. `held` is set while the menu is open, so that an auto-hiding bar stays.
/// `let_go` runs a moment after the menu closed with the pointer no longer on the bar: an auto-hiding bar gets no
/// "leave" for that, and would otherwise stay until the pointer had visited it again.
///
/// Nothing here may hold the content box or its window strongly: the box's own controllers would then keep it, and
/// every part on it with its timers, after the bar is torn down. So `let_go`, which holds the window, is held weakly:
/// the bar's list of hide hooks owns it.
pub fn attach(content: &GtkBox, on_event: Option<SurfaceEventCallback>, held: Rc<Cell<bool>>, let_go: Option<Weak<dyn Fn()>>) {
    let popover = Popover::new();
    popover.add_css_class("zohara-bar-menu");
    popover.set_parent(content);
    let list = GtkBox::new(Orientation::Vertical, 2);
    list.add_css_class("zohara-bar-menu-list");
    popover.set_child(Some(&list));
    let motion = EventControllerMotion::new();
    content.add_controller(motion.clone());
    {
        let held = Rc::clone(&held);
        let motion = motion.downgrade();
        popover.connect_closed(move |_| {
            held.set(false);
            if let Some(let_go) = &let_go {
                let (let_go, motion) = (let_go.clone(), motion.clone());
                glib::timeout_add_local_once(LET_GO_AFTER, move || {
                    if let Some(let_go) = let_go.upgrade()
                        && motion.upgrade().is_some_and(|m| !m.contains_pointer())
                    {
                        let_go();
                    }
                });
            }
        });
    }

    let open = {
        let popover = popover.clone();
        move |x: f64, y: f64| {
            if shell_services::control::locked() || popover.is_visible() {
                return;
            }
            // a clean list each time: the programs installed may have changed
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            let (tasks, settings) = installed();
            for entry in items(tasks, settings) {
                let button = Button::with_label(entry.label);
                button.add_css_class("zohara-bar-menu-item");
                let on_event = on_event.clone();
                let popover_ref = popover.downgrade();
                button.connect_clicked(move |_| {
                    if let Some(popover) = popover_ref.upgrade() {
                        popover.popdown();
                    }
                    match (entry.action, event(entry.action)) {
                        (Action::ShowDesktop, _) => {
                            shell_services::control::show_desktop();
                        }
                        (_, Some(name)) => {
                            if let Some(cb) = &on_event {
                                cb(name);
                            }
                        }
                        _ => {}
                    }
                });
                list.append(&button);
            }
            popover.set_pointing_to(Some(&Rectangle::new(x as i32, y as i32, 1, 1)));
            held.set(true);
            popover.popup();
        }
    };
    let open = Rc::new(open);

    // a right click on the empty part of the bar
    let click = GestureClick::new();
    click.set_button(3);
    {
        let open = Rc::clone(&open);
        let content = content.downgrade();
        click.connect_pressed(move |gesture, _, x, y| {
            if content.upgrade().is_some_and(|content| empty_here(&content, x, y)) {
                gesture.set_state(EventSequenceState::Claimed);
                open(x, y);
            }
        });
    }
    content.add_controller(click);

    // a finger held still on the empty part of the bar
    let hold = GestureLongPress::new();
    hold.set_delay_factor(HOLD_FACTOR);
    {
        let content = content.downgrade();
        let open = Rc::clone(&open);
        hold.connect_pressed(move |gesture, x, y| {
            // a finger only: a mouse button held down is not a long press here
            let finger = gesture.current_event_device().is_some_and(|d| d.source() == InputSource::Touchscreen);
            if finger && content.upgrade().is_some_and(|content| empty_here(&content, x, y)) {
                gesture.set_state(EventSequenceState::Claimed);
                open(x, y);
            }
        });
    }
    content.add_controller(hold);
}

/// Whether the point is the bar's own background or a spacer, and not a button or another part.
fn empty_here(content: &GtkBox, x: f64, y: f64) -> bool {
    let Some(picked) = content.pick(x, y, PickFlags::DEFAULT) else {
        return false;
    };
    picked == *content.upcast_ref::<gtk4::Widget>() || picked.has_css_class("zohara-part-spacer")
}

/// Whether the task manager and Settings are installed: (task manager, settings).
fn installed() -> (bool, bool) {
    let have = crate::power::have_now();
    (have.tasks, have.settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(entries: &[Entry]) -> Vec<&'static str> {
        entries.iter().map(|e| e.label).collect()
    }

    #[test]
    fn the_entries_are_in_order_and_only_the_installed_ones_are_there() {
        assert_eq!(labels(&items(false, false)), vec!["Show desktop", "Run a command"]);
        assert_eq!(
            labels(&items(true, true)),
            vec!["Task manager", "Show desktop", "Run a command", "Settings"]
        );
        assert_eq!(labels(&items(false, true)), vec!["Show desktop", "Run a command", "Settings"]);
        assert_eq!(labels(&items(true, false)), vec!["Task manager", "Show desktop", "Run a command"]);
    }

    #[test]
    fn each_entry_sends_the_event_the_power_menu_uses() {
        assert_eq!(event(Action::TaskManager), Some("tasks:open"));
        assert_eq!(event(Action::RunCommand), Some("run:open"));
        assert_eq!(event(Action::Settings), Some("settings:open"));
        assert_eq!(event(Action::ShowDesktop), None, "asked of the compositor, not sent as an event");
    }

    #[test]
    fn the_events_are_known_to_the_power_menu() {
        // the shell acts on these words only if the power menu knows them too
        for action in [Action::TaskManager, Action::RunCommand, Action::Settings] {
            let name = event(action).unwrap();
            let known = ["settings:open", "terminal:open", "files:open", "tasks:open", "run:open", "power:"];
            assert!(known.contains(&name), "{name} is not an event of the power menu");
        }
    }
}
