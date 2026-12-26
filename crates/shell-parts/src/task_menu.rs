//! The menu of a taskbar button. A right click or a long press opens it: the program's own actions from its `.desktop`
//! file, New window, Pin to or Unpin from the taskbar, and Close (of the one window, or of all of the program's windows). A middle click, or a Shift+click,
//! starts a new instance. Force quit is not here: only the compositor knows that a window has stopped answering.

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::gdk::ModifierType;
use gtk4::glib::WeakRef;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, EventSequenceState, GestureClick, GestureLongPress, Label, Orientation, Popover,
    PropagationPhase, Separator,
};
use shell_adapter::{AdapterResult, AppsService};
use shell_model::{AppId, WindowId};

use crate::{PartContext, launch};

/// The Close item for a program with `windows` windows open: none for none, Close window for one, Close all for more.
pub fn close_label(windows: usize) -> Option<&'static str> {
    match windows {
        0 => None,
        1 => Some("Close window"),
        _ => Some("Close all windows"),
    }
}

/// The pin item's words for a program that is pinned or not.
pub fn pin_label(pinned: bool) -> &'static str {
    if pinned { "Unpin from taskbar" } else { "Pin to taskbar" }
}

/// Whether a press starts a new instance rather than showing the window: a middle click, or Shift with the left button.
/// `button` is GTK's number: 1 left, 2 middle.
pub fn starts_new_instance(button: u32, shift: bool) -> bool {
    button == 2 || (button == 1 && shift)
}

/// The menu's popover, which is a child of its button. It must be let go of before the button is, or GTK warns that the
/// button is finalized with a child. The owner keeps this next to the button and drops it first.
pub struct Menu(Popover);

impl Drop for Menu {
    fn drop(&mut self) {
        self.0.unparent();
    }
}

/// Gives a taskbar button its menu and its new-instance clicks. `app` is the program's id ("" when unknown) and
/// `windows` the windows the button stands for, in the order they are closed; `pins` the programs pinned now, by their
/// `.desktop` names. Keep the returned menu as long as the button.
pub fn attach(
    button: &Button,
    app: Rc<RefCell<String>>,
    windows: Rc<RefCell<Vec<WindowId>>>,
    pins: &Rc<RefCell<Vec<String>>>,
    ctx: &PartContext,
) -> Menu {
    let popover = Popover::new();
    popover.add_css_class("zohara-task-popover");
    popover.set_parent(button);
    let list = GtkBox::new(Orientation::Vertical, 2);
    list.add_css_class("zohara-task-list");
    popover.set_child(Some(&list));

    // the menu is filled each time it opens, so that the program's actions and windows are the ones there are now
    let (apps, close) = (ctx.apps.clone(), ctx.on_window_close.clone());
    {
        let (app, windows, list) = (Rc::clone(&app), Rc::clone(&windows), list.clone());
        let (apps, close, pop) = (apps.clone(), close.clone(), popover.downgrade());
        let emit = ctx.on_event.clone();
        let (pins, on_pin) = (Rc::clone(pins), ctx.on_pin.clone());
        popover.connect_show(move |_| {
            if let Some(emit) = &emit {
                emit("taskmenu:opened");
            }
            let windows = windows.borrow().clone();
            let pin = on_pin.as_ref().map(|on_pin| (pins.borrow().clone(), Rc::clone(on_pin)));
            fill(&list, &pop, &app.borrow(), &windows, apps.as_ref(), pin, close.as_ref());
        });
    }

    let right = GestureClick::new();
    right.set_button(3);
    let pop = popover.downgrade();
    right.connect_pressed(move |_, _, _, _| {
        if let Some(p) = pop.upgrade() {
            p.popup();
        }
    });
    button.add_controller(right);

    let hold = GestureLongPress::new();
    let pop = popover.downgrade();
    hold.connect_pressed(move |gesture, _, _| {
        // a held finger does what a right click does, and lifting it is not a click as well
        gesture.set_state(EventSequenceState::Claimed);
        if let Some(widget) = gesture.widget() {
            forget_clicks(&widget, None);
        }
        if let Some(p) = pop.upgrade() {
            p.popup();
        }
    });
    button.add_controller(hold);

    // taken in the capture phase, before the button's own gesture. A claim does not stop another gesture of the same
    // widget, so the button's own is reset at the release, or it would also do what a plain click does
    let launch = GestureClick::new();
    launch.set_button(0);
    launch.set_propagation_phase(PropagationPhase::Capture);
    launch.connect_pressed(move |gesture, _, _, _| {
        let shift = gesture.current_event_state().contains(ModifierType::SHIFT_MASK);
        if !starts_new_instance(gesture.current_button(), shift) {
            return;
        }
        gesture.set_state(EventSequenceState::Claimed);
        if let Some(apps) = &apps
            && let Some(id) = entry_of(apps, &app.borrow())
        {
            report(launch::start(&**apps, &id, true).map(|_| ()));
        }
    });
    launch.connect_released(|gesture, _, _, _| {
        let shift = gesture.current_event_state().contains(ModifierType::SHIFT_MASK);
        if starts_new_instance(gesture.current_button(), shift) {
            forget_own_click(gesture);
        }
    });
    button.add_controller(launch);
    Menu(popover)
}

/// Makes the button's own click gesture forget the press `ours` has taken, so that no click follows.
fn forget_own_click(ours: &GestureClick) {
    let Some(widget) = ours.widget() else {
        return;
    };
    forget_clicks(&widget, Some(ours));
}

/// The same for every click gesture of `widget` but `except`.
pub(crate) fn forget_clicks(widget: &gtk4::Widget, except: Option<&GestureClick>) {
    let controllers = widget.observe_controllers();
    for at in 0..controllers.n_items() {
        if let Some(other) = controllers.item(at).and_downcast::<GestureClick>()
            && Some(&other) != except
            && other.propagation_phase() == PropagationPhase::Capture
        {
            other.reset();
        }
    }
}

/// The program's `.desktop` entry for the name a window gives, which is not always the file's name. None for a program
/// without one, which cannot be started.
fn entry_of(apps: &Rc<dyn AppsService>, app: &str) -> Option<AppId> {
    if app.is_empty() {
        return None;
    }
    crate::icons::find(&apps.list_apps(), app).map(|a| a.id.clone())
}

/// The programs pinned now, and what pins or unpins one.
type Pinning = (Vec<String>, Rc<dyn Fn(&str, bool)>);

/// Puts the menu's items in the list: the program's actions, New window, Pin or Unpin, and Close for its windows.
fn fill(
    list: &GtkBox,
    pop: &WeakRef<Popover>,
    app: &str,
    windows: &[WindowId],
    apps: Option<&Rc<dyn AppsService>>,
    pin: Option<Pinning>,
    close: Option<&Rc<dyn Fn(WindowId)>>,
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    let entry = apps.and_then(|apps| Some((apps, entry_of(apps, app)?)));
    // a program without an entry could not be started from its pin; one that is pinned can always be unpinned
    let name = entry.as_ref().map_or(app, |(_, id)| id.0.as_str()).to_owned();
    let pin = pin.map(|(pins, on_pin)| (pins.contains(&name), on_pin)).filter(|(pinned, _)| *pinned || entry.is_some());
    if let Some((apps, id)) = entry {
        let actions = apps.actions(&id);
        for action in &actions {
            let (svc, id, action_id) = (Rc::clone(apps), id.clone(), action.id.clone());
            add(list, pop, &action.name, move || report(svc.launch_action(&id, &action_id)));
        }
        if !actions.is_empty() {
            list.append(&Separator::new(Orientation::Horizontal));
        }
        let svc = Rc::clone(apps);
        add(list, pop, "New window", move || report(launch::start(&*svc, &id, true).map(|_| ())));
    }
    if let Some((pinned, on_pin)) = pin {
        add(list, pop, pin_label(pinned), move || on_pin(&name, !pinned));
    }
    if let (Some(label), Some(close)) = (close_label(windows.len()), close) {
        let (all, close) = (windows.to_vec(), Rc::clone(close));
        add(list, pop, label, move || {
            for window in &all {
                close(window.clone());
            }
        });
    }
}

/// One item: a click closes the menu and runs `run`.
fn add(list: &GtkBox, pop: &WeakRef<Popover>, label: &str, run: impl Fn() + 'static) {
    let text = Label::new(Some(label));
    text.set_xalign(0.0);
    text.set_halign(Align::Fill);
    let item = Button::new();
    item.set_child(Some(&text));
    item.set_has_frame(false);
    let pop = pop.clone();
    item.connect_clicked(move |_| {
        if let Some(p) = pop.upgrade() {
            p.popdown();
        }
        run();
    });
    list.append(&item);
}

/// A failed launch or close is said on the shell's stderr, and the menu does not stay open for it.
fn report(result: AdapterResult<()>) {
    if let Err(err) = result {
        eprintln!("zohara-shell: taskbar: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_says_window_for_one_and_all_for_more() {
        assert_eq!(close_label(0), None);
        assert_eq!(close_label(1), Some("Close window"));
        assert_eq!(close_label(3), Some("Close all windows"));
    }

    #[test]
    fn the_pin_item_says_what_it_will_do() {
        assert_eq!(pin_label(false), "Pin to taskbar");
        assert_eq!(pin_label(true), "Unpin from taskbar");
    }

    #[test]
    fn a_middle_click_or_shift_and_left_start_a_new_instance() {
        assert!(starts_new_instance(2, false));
        assert!(starts_new_instance(1, true));
        assert!(!starts_new_instance(1, false), "a plain click shows the window");
        assert!(!starts_new_instance(3, false), "the right button opens the menu");
        assert!(!starts_new_instance(3, true));
    }
}
