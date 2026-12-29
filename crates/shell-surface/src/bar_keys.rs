//! The keyboard on a bar (Super+T: the start button and the programs; Super+B: the status end). The bar asks for the
//! whole keyboard, takes it, and then keeps it only on demand, so that a click elsewhere gives it back to the window.
//! Arrows, Home and End move along the buttons, Enter or Space presses, the Menu key or Shift+F10 opens a program
//! button's menu, Esc leaves. Outside this mode a bar never has the keyboard.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk4::{
    ApplicationWindow, Button, EventControllerKey, Popover, PropagationPhase, TextDirection, Widget, gdk, glib,
    prelude::*,
};
use gtk4_layer_shell::{KeyboardMode, LayerShell};

use crate::SurfaceEventCallback;

/// How long the bar waits for the keyboard before it gives the request up: a full-screen window hides the bar, and a
/// request left standing would take the keyboard later.
const WAIT: Duration = Duration::from_secs(1);
/// The keyboard may be away for a moment as a menu opens or closes.
const SETTLE: Duration = Duration::from_millis(150);

/// Which end of the bar the keys walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarGroup {
    Tasks,
    Status,
}

impl BarGroup {
    pub fn word(self) -> &'static str {
        match self {
            Self::Tasks => "tasks",
            Self::Status => "status",
        }
    }
}

/// The group a part of this kind (the preset's name for it) belongs to; none for parts with nothing to press.
pub fn group_of(kind: &str) -> Option<BarGroup> {
    Some(match kind {
        "launcher-button" | "task-view" | "workspaces" | "tasks" | "pinned-apps" | "dock" => BarGroup::Tasks,
        "tray" | "quick-settings" | "volume" | "network" | "battery" | "drives" | "screen-share" | "recording" | "keyboard-layout" | "notifications"
        | "clock" | "calendar" | "show-desktop" => BarGroup::Status,
        _ => return None,
    })
}

/// A move along the buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Next,
    Previous,
    First,
    Last,
}

/// The move a key makes. Where text runs from the right the bar is mirrored, and Left and Right with it.
fn step_for(key: gdk::Key, rtl: bool) -> Option<Step> {
    Some(match key {
        gdk::Key::Right if rtl => Step::Previous,
        gdk::Key::Left if rtl => Step::Next,
        gdk::Key::Right | gdk::Key::Down | gdk::Key::Tab => Step::Next,
        gdk::Key::Left | gdk::Key::Up | gdk::Key::ISO_Left_Tab => Step::Previous,
        gdk::Key::Home => Step::First,
        gdk::Key::End => Step::Last,
        _ => return None,
    })
}

/// Where the focus goes among `len` buttons from `at` (none: the one that had it is gone), round the ends.
pub fn roving(len: usize, at: Option<usize>, step: Step) -> Option<usize> {
    let last = len.checked_sub(1)?;
    Some(match (step, at.filter(|&at| at <= last)) {
        (Step::First, _) | (Step::Next, None) => 0,
        (Step::Last, _) | (Step::Previous, None) => last,
        (Step::Next, Some(at)) => (at + 1) % len,
        (Step::Previous, Some(at)) => (at + last) % len,
    })
}

/// The kind of part a widget is, from its class.
fn kind_of(widget: &Widget) -> Option<String> {
    widget.css_classes().iter().find_map(|class| class.strip_prefix("zohara-part-").map(str::to_owned))
}

fn children(widget: &Widget) -> impl Iterator<Item = Widget> {
    std::iter::successors(widget.first_child(), Widget::next_sibling)
}

/// The buttons of the group's parts under `widget`, in the order they stand, each with its part's kind. Popovers are
/// not looked into.
fn buttons(widget: &Widget, group: BarGroup, part: Option<&str>, found: &mut Vec<(String, Button)>) {
    if widget.is::<Popover>() || !widget.is_visible() || !widget.is_child_visible() {
        return;
    }
    let own = kind_of(widget).filter(|kind| group_of(kind) == Some(group));
    let part = own.as_deref().or(part);
    if let (Some(part), Some(button)) = (part, widget.downcast_ref::<Button>()) {
        if button.is_sensitive() {
            found.push((part.to_owned(), button.clone()));
        }
        return;
    }
    for child in children(widget) {
        buttons(&child, group, part, found);
    }
}

/// Whether the bar has a part of this group at all.
pub(crate) fn has_group(widget: &Widget, group: BarGroup) -> bool {
    kind_of(widget).is_some_and(|kind| group_of(&kind) == Some(group))
        || children(widget).any(|child| has_group(&child, group))
}

/// A menu or card open anywhere under `widget`.
fn open_popover(widget: &Widget) -> Option<Popover> {
    widget
        .downcast_ref::<Popover>()
        .filter(|p| p.is_visible())
        .cloned()
        .or_else(|| children(widget).find_map(|c| open_popover(&c)))
}

/// The bar while it has the keys. `stop` ends it.
pub(crate) struct KeyMode {
    win: glib::WeakRef<ApplicationWindow>,
    pub(crate) group: BarGroup,
    on_event: Option<SurfaceEventCallback>,
    /// Lets a hiding bar go again.
    let_go: Rc<dyn Fn()>,
    started: Cell<bool>,
    over: Cell<bool>,
    /// The buttons made focusable, and what they were before.
    changed: RefCell<Vec<(glib::WeakRef<Button>, bool)>>,
    keys: EventControllerKey,
    watch: RefCell<Option<glib::SignalHandlerId>>,
}

impl KeyMode {
    pub(crate) fn start(
        win: &ApplicationWindow,
        group: BarGroup,
        on_event: Option<SurfaceEventCallback>,
        let_go: Rc<dyn Fn()>,
    ) -> Rc<Self> {
        let keys = EventControllerKey::new();
        keys.set_propagation_phase(PropagationPhase::Capture);
        let this = Rc::new(Self {
            win: win.downgrade(),
            group,
            on_event,
            let_go,
            started: Cell::new(false),
            over: Cell::new(false),
            changed: RefCell::default(),
            keys: keys.clone(),
            watch: RefCell::default(),
        });
        let weak = Rc::downgrade(&this);
        keys.connect_key_pressed(move |_, key, _, state| match weak.upgrade() {
            Some(this) => this.key(key, state),
            None => glib::Propagation::Proceed,
        });
        win.add_controller(keys);
        let weak = Rc::downgrade(&this);
        let watch = win.connect_is_active_notify(move |win| {
            let Some(this) = weak.upgrade() else { return };
            if win.is_active() {
                this.take();
            } else if this.started.get() {
                Self::leave_if_away(&Rc::downgrade(&this));
            }
        });
        *this.watch.borrow_mut() = Some(watch);
        win.set_keyboard_mode(KeyboardMode::Exclusive);
        // the change reaches the compositor with the next frame
        win.queue_draw();
        let weak = Rc::downgrade(&this);
        glib::timeout_add_local_once(WAIT, move || {
            if let Some(this) = weak.upgrade().filter(|this| !this.started.get()) {
                this.stop();
            }
        });
        if win.is_active() {
            this.take();
        }
        this
    }

    fn event(&self, what: &str) {
        if let Some(cb) = &self.on_event {
            cb(what);
        }
    }

    fn list(&self) -> Vec<(String, Button)> {
        let mut found = Vec::new();
        if let Some(content) = self.win.upgrade().and_then(|win| win.child()) {
            buttons(&content, self.group, None, &mut found);
        }
        found
    }

    /// The keyboard has arrived.
    fn take(&self) {
        if self.over.get() || self.started.replace(true) {
            return;
        }
        let Some(win) = self.win.upgrade() else { return };
        win.set_keyboard_mode(KeyboardMode::OnDemand);
        win.add_css_class("keys");
        win.queue_draw();
        self.event(&format!("bar-keys:on:{}", self.group.word()));
        let list = self.list();
        let at = list.iter().position(|(_, b)| b.has_css_class("zohara-task-btn")).unwrap_or(0);
        self.focus(&list, at);
    }

    fn focus(&self, list: &[(String, Button)], at: usize) {
        let Some((part, button)) = list.get(at) else { return };
        if !button.is_focusable() {
            self.changed.borrow_mut().push((button.downgrade(), false));
            button.set_focusable(true);
        }
        button.grab_focus();
        self.event(&format!("bar-keys:focus:{part}:{at}"));
    }

    fn focused(&self, list: &[(String, Button)]) -> Option<usize> {
        let focus = self.win.upgrade().and_then(|win| RootExt::focus(&win))?;
        list.iter().position(|(_, b)| focus == *b.upcast_ref::<Widget>() || focus.is_ancestor(b))
    }

    fn key(self: &Rc<Self>, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
        let Some(win) = self.win.upgrade() else { return glib::Propagation::Proceed };
        // an open menu has its keys itself
        if RootExt::focus(&win).is_some_and(|f| f.ancestor(Popover::static_type()).is_some()) {
            return glib::Propagation::Proceed;
        }
        let list = self.list();
        let at = self.focused(&list);
        if let Some(step) = step_for(key, win.direction() == TextDirection::Rtl) {
            if let Some(to) = roving(list.len(), at, step) {
                self.focus(&list, to);
            }
            return glib::Propagation::Stop;
        }
        let button = at.and_then(|at| list.get(at)).map(|(_, b)| b.clone());
        match key {
            gdk::Key::Escape => self.stop(),
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space => {
                if let Some(button) = button {
                    let part = at.and_then(|at| list.get(at)).map_or("", |(part, _)| part.as_str());
                    self.press(part, &button);
                }
            }
            gdk::Key::Menu => self.menu(button),
            gdk::Key::F10 if state.contains(gdk::ModifierType::SHIFT_MASK) => self.menu(button),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    }

    /// Enter or Space on a button of a part of kind `part`.
    fn press(&self, part: &str, button: &Button) {
        // a group's button opens its list, which keeps the keys
        if button.has_css_class("zohara-task-group") {
            button.emit_clicked();
            return;
        }
        // everything else gives them back first, so that what it opens can take them. The start menu holds a hiding bar
        // itself, so the bar is let go before it opens
        if part == "launcher-button" {
            self.stop();
            button.emit_clicked();
            return;
        }
        // a card that hangs from the bar (drives, the tray's) cannot open on a bar already hidden again
        self.give_back();
        button.emit_clicked();
        let card = self.win.upgrade().and_then(|win| open_popover(win.upcast_ref()));
        match card {
            Some(card) => {
                let let_go = Rc::clone(&self.let_go);
                let closed: Rc<RefCell<Option<glib::SignalHandlerId>>> = Rc::default();
                let mine = Rc::clone(&closed);
                let id = card.connect_closed(move |card| {
                    if let Some(id) = mine.borrow_mut().take() {
                        card.disconnect(id);
                    }
                    let_go();
                });
                *closed.borrow_mut() = Some(id);
            }
            None => (self.let_go)(),
        }
    }

    /// Opens a program button's menu (`task_menu`).
    fn menu(self: &Rc<Self>, button: Option<Button>) {
        let Some(button) = button else { return };
        let menu = children(button.upcast_ref())
            .find_map(|c| c.downcast::<Popover>().ok().filter(|p| p.has_css_class("zohara-task-menu")));
        let Some(menu) = menu else { return };
        let weak = Rc::downgrade(self);
        let closed: Rc<RefCell<Option<glib::SignalHandlerId>>> = Rc::default();
        let mine = Rc::clone(&closed);
        let id = menu.connect_closed(move |menu| {
            if let Some(id) = mine.borrow_mut().take() {
                menu.disconnect(id);
            }
            Self::leave_if_away(&weak);
        });
        *closed.borrow_mut() = Some(id);
        menu.popup();
    }

    /// Ends the mode when the keyboard has gone elsewhere and no menu of the bar holds it.
    fn leave_if_away(this: &Weak<Self>) {
        let weak = this.clone();
        glib::timeout_add_local_once(SETTLE, move || {
            let Some(this) = weak.upgrade() else { return };
            let away = this.win.upgrade().is_none_or(|win| !win.is_active() && open_popover(win.upcast_ref()).is_none());
            if away {
                this.stop();
            }
        });
    }

    /// Gives the keyboard back and lets a hiding bar go. Safe to call twice.
    pub(crate) fn stop(&self) {
        if !self.over.get() {
            self.give_back();
            (self.let_go)();
        }
    }

    /// The keyboard alone: the bar stays as it is.
    fn give_back(&self) {
        if self.over.replace(true) {
            return;
        }
        for (button, was) in self.changed.borrow_mut().drain(..) {
            if let Some(button) = button.upgrade() {
                button.set_focusable(was);
            }
        }
        if let Some(win) = self.win.upgrade() {
            if let Some(watch) = self.watch.borrow_mut().take() {
                win.disconnect(watch);
            }
            win.set_keyboard_mode(KeyboardMode::None);
            win.remove_css_class("keys");
            RootExt::set_focus(&win, None::<&Widget>);
            win.queue_draw();
            // the controller goes later: one of its own keys may be being handled
            let (win, keys) = (win.downgrade(), self.keys.clone());
            glib::idle_add_local_once(move || {
                if let Some(win) = win.upgrade() {
                    win.remove_controller(&keys);
                }
            });
        }
        if self.started.get() {
            self.event("bar-keys:off");
        }
    }

    pub(crate) fn is_over(&self) -> bool {
        self.over.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_focus_goes_along_and_round() {
        assert_eq!(roving(3, Some(0), Step::Next), Some(1));
        assert_eq!(roving(3, Some(2), Step::Next), Some(0));
        assert_eq!(roving(3, Some(0), Step::Previous), Some(2));
        assert_eq!(roving(3, Some(1), Step::First), Some(0));
        assert_eq!(roving(3, Some(1), Step::Last), Some(2));
        for step in [Step::Next, Step::Previous, Step::First, Step::Last] {
            assert_eq!(roving(0, None, step), None, "an empty group");
            assert_eq!(roving(1, Some(0), step), Some(0));
        }
        assert_eq!(roving(3, None, Step::Next), Some(0), "the focused button was removed");
        assert_eq!(roving(3, Some(7), Step::Previous), Some(2), "and the last one of a shorter list");
    }

    #[test]
    fn left_and_right_follow_the_mirrored_bar() {
        use gdk::Key;
        assert_eq!(step_for(Key::Right, false), Some(Step::Next));
        assert_eq!(step_for(Key::Left, false), Some(Step::Previous));
        assert_eq!(step_for(Key::Right, true), Some(Step::Previous));
        assert_eq!(step_for(Key::Left, true), Some(Step::Next));
        for rtl in [false, true] {
            assert_eq!(step_for(Key::Tab, rtl), Some(Step::Next), "Tab keeps the order");
            assert_eq!(step_for(Key::Down, rtl), Some(Step::Next));
            assert_eq!(step_for(Key::Home, rtl), Some(Step::First));
            assert_eq!(step_for(Key::a, rtl), None);
        }
    }

    #[test]
    fn the_parts_go_to_their_end_of_the_bar() {
        for kind in ["launcher-button", "tasks", "task-view", "workspaces"] {
            assert_eq!(group_of(kind), Some(BarGroup::Tasks), "{kind}");
        }
        for kind in ["tray", "quick-settings", "clock", "notifications", "drives", "screen-share", "recording", "keyboard-layout", "show-desktop"] {
            assert_eq!(group_of(kind), Some(BarGroup::Status), "{kind}");
        }
        for kind in ["spacer", "separator", "weather", "nonsense", ""] {
            assert_eq!(group_of(kind), None, "{kind}");
        }
    }
}
