//! The power menu (Super+X): programs and the power entries in one small panel by the bar. Sign out, restart and shut
//! down ask first, with Cancel as the default. Entries for programs that are not installed are left out. What an entry
//! does is sent as an event (the same words the start menu sends); the shell acts on them.

use std::{
    cell::RefCell,
    rc::Rc,
    time::Duration,
};

use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, EventControllerKey, GestureClick, Label,
    Orientation, gdk, glib, prelude::*,
};
use gtk4_layer_shell::{Edge as LayerEdge, KeyboardMode, Layer, LayerShell};
use shell_model::preset::{Edge, LookConfig, ThemeMode};
use shell_services::apps::{command_exists_in_path, find_terminal};

use crate::SurfaceEventCallback;

/// How long the confirming button waits, longer than a double click.
const CONFIRM_AFTER: Duration = Duration::from_millis(600);

/// Task managers, the first one installed is the entry.
const TASK_MANAGERS: [&str; 4] = ["plasma-systemmonitor", "gnome-system-monitor", "missioncenter", "xfce4-taskmanager"];

/// What is installed, as far as the entries go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Have {
    pub settings: bool,
    pub terminal: bool,
    pub files: bool,
    pub tasks: bool,
    pub lock: bool,
}

/// One entry: its label, the event it sends, and whether it asks first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    pub label: &'static str,
    pub event: &'static str,
    pub ask: bool,
}

/// The entries that are there, top to bottom.
pub fn items(have: Have) -> Vec<Item> {
    let item = |label, event, ask| Item { label, event, ask };
    let mut out = Vec::new();
    if have.settings {
        out.push(item("Settings", "settings:open", false));
    }
    if have.terminal {
        out.push(item("Terminal", "terminal:open", false));
    }
    if have.files {
        out.push(item("Files", "files:open", false));
    }
    if have.tasks {
        out.push(item("Task manager", "tasks:open", false));
    }
    out.push(item("Run...", "run:open", false));
    if have.lock {
        out.push(item("Lock", "power:lock", false));
    }
    out.push(item("Sleep", "power:sleep", false));
    out.push(item("Sign out", "power:logout", true));
    out.push(item("Restart", "power:restart", true));
    out.push(item("Shut down", "power:shutdown", true));
    out
}

/// What is installed now.
pub fn have_now() -> Have {
    let path = std::env::var_os("PATH");
    let on_path = |cmd: &str| command_exists_in_path(cmd, path.as_deref());
    Have {
        settings: on_path("zohara-settings"),
        terminal: find_terminal(std::env::var("ZOHARA_TERMINAL").ok().as_deref(), path.as_deref()).is_ok(),
        files: on_path("xdg-open"),
        tasks: task_manager().is_some(),
        lock: on_path("zohara-lock"),
    }
}

/// The task manager that is installed, if any.
pub fn task_manager() -> Option<&'static str> {
    let path = std::env::var_os("PATH");
    TASK_MANAGERS.into_iter().find(|t| command_exists_in_path(t, path.as_deref()))
}

fn css(look: &LookConfig) -> String {
    let (r, g, b, fg) = match look.mode {
        ThemeMode::Dark => (28, 30, 40, "#ffffff"),
        ThemeMode::Light => (242, 244, 248, "#111111"),
    };
    format!(
        "window.zohara-power {{ background-color: rgba(0, 0, 0, 0.01); }} \
         box.zohara-power-card {{ background-color: rgba({r}, {g}, {b}, 0.97); color: {fg}; \
           border-radius: 12px; padding: 10px; border: 1px solid rgba(127, 127, 127, 0.30); }} \
         box.zohara-power-card button {{ background: rgba(127, 127, 127, 0.16); color: inherit; \
           border-color: transparent; box-shadow: none; border-radius: 8px; }} \
         box.zohara-power-card button:hover {{ background: rgba(127, 127, 127, 0.32); }} \
         box.zohara-power-card button.on {{ background: {accent}; color: #ffffff; }}",
        accent = look.accent
    )
}

fn clear(card: &GtkBox) {
    while let Some(child) = card.first_child() {
        card.remove(&child);
    }
}

pub struct PowerMenu {
    win: ApplicationWindow,
    card: GtkBox,
    css: CssProvider,
    on_event: Option<SurfaceEventCallback>,
    /// The entries as they are shown.
    shown: RefCell<Vec<Item>>,
}

impl PowerMenu {
    pub fn new(
        app: &Application,
        look: &LookConfig,
        bar_edge: Edge,
        on_event: Option<SurfaceEventCallback>,
    ) -> Rc<Self> {
        let win = ApplicationWindow::builder().application(app).build();
        win.init_layer_shell();
        win.set_namespace(Some("zohara-power-menu"));
        win.set_layer(Layer::Overlay);
        for edge in [LayerEdge::Top, LayerEdge::Bottom, LayerEdge::Left, LayerEdge::Right] {
            win.set_anchor(edge, true);
        }
        win.set_keyboard_mode(KeyboardMode::OnDemand);
        win.add_css_class("zohara-power");

        let provider = CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(&display, &provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }

        let card = GtkBox::new(Orientation::Vertical, 6);
        card.add_css_class("zohara-power-card");
        card.set_width_request(220);
        // without this the card stays at the top of the screen, wherever the bar is
        card.set_vexpand(true);
        let backdrop = GtkBox::new(Orientation::Vertical, 0);
        backdrop.append(&card);
        win.set_child(Some(&backdrop));

        let this = Rc::new(Self { win, card, css: provider, on_event, shown: RefCell::default() });
        this.apply(look, bar_edge);

        // a click outside the card, or Escape, closes it
        let outside = GestureClick::new();
        {
            let weak = Rc::downgrade(&this);
            let backdrop = backdrop.clone();
            outside.connect_pressed(move |_, _, x, y| {
                let Some(this) = weak.upgrade() else { return };
                let inside = this
                    .card
                    .compute_bounds(&backdrop)
                    .is_some_and(|b| b.contains_point(&gtk4::graphene::Point::new(x as f32, y as f32)));
                if !inside {
                    this.close();
                }
            });
        }
        backdrop.add_controller(outside);
        let keys = EventControllerKey::new();
        {
            let weak = Rc::downgrade(&this);
            keys.connect_key_pressed(move |_, key, _, _| match weak.upgrade() {
                Some(this) if key == gdk::Key::Escape => {
                    this.close();
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            });
        }
        this.win.add_controller(keys);
        this
    }

    /// Takes on the look of the preset, and stands by the bar.
    pub fn apply(&self, look: &LookConfig, bar_edge: Edge) {
        self.css.load_from_string(&css(look));
        self.card.set_halign(Align::Start);
        self.card.set_valign(if matches!(bar_edge, Edge::Top) { Align::Start } else { Align::End });
        self.card.set_margin_top(8);
        self.card.set_margin_bottom(8);
        self.card.set_margin_start(8);
        self.card.set_margin_end(8);
    }

    fn event(&self, what: &str) {
        if let Some(cb) = &self.on_event {
            cb(what);
        }
    }

    pub fn toggle(self: &Rc<Self>) {
        if self.win.is_visible() {
            self.close();
        } else {
            self.open();
        }
    }

    pub fn open(self: &Rc<Self>) {
        *self.shown.borrow_mut() = items(have_now());
        self.list();
        self.win.present();
        self.event("power-menu:opened");
    }

    pub fn close(&self) {
        if self.win.is_visible() {
            self.win.set_visible(false);
            self.event("power-menu:closed");
        }
    }

    /// The entries, as buttons.
    fn list(self: &Rc<Self>) {
        clear(&self.card);
        let shown = self.shown.borrow().clone();
        for (i, item) in shown.iter().enumerate() {
            // words from the left, as in a menu
            let label = Label::new(Some(item.label));
            label.set_xalign(0.0);
            let button = Button::new();
            button.set_child(Some(&label));
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.chosen(i);
                }
            });
            self.card.append(&button);
        }
    }

    fn chosen(self: &Rc<Self>, i: usize) {
        let Some(item) = self.shown.borrow().get(i).copied() else { return };
        if item.ask {
            self.ask(item);
        } else {
            self.run(item);
        }
    }

    /// Asks before the entry acts. Cancel is the one with the focus, so Enter gives up.
    fn ask(self: &Rc<Self>, item: Item) {
        clear(&self.card);
        self.card.append(&Label::new(Some(&format!("{}?", item.label))));
        let cancel = Button::with_label("Cancel");
        let weak = Rc::downgrade(self);
        cancel.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.list();
            }
        });
        let yes = Button::with_label(item.label);
        let weak = Rc::downgrade(self);
        yes.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.run(item);
            }
        });
        self.card.append(&cancel);
        self.card.append(&yes);
        cancel.grab_focus();
        // by a bar at the bottom this button can lie where the entry was: the second click of a double click must not
        // count
        yes.set_sensitive(false);
        glib::timeout_add_local_once(CONFIRM_AFTER, move || yes.set_sensitive(true));
    }

    /// The panel goes first, so that a lock or a sleep does not find it still open.
    fn run(&self, item: Item) {
        self.close();
        self.event(item.event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_installed_leaves_the_program_entries_out() {
        let labels: Vec<&str> = items(Have::default()).iter().map(|i| i.label).collect();
        assert_eq!(labels, ["Run...", "Sleep", "Sign out", "Restart", "Shut down"]);
    }

    #[test]
    fn the_entries_are_in_order_and_the_last_three_power_ones_ask() {
        let all = items(Have { settings: true, terminal: true, files: true, tasks: true, lock: true });
        let labels: Vec<&str> = all.iter().map(|i| i.label).collect();
        assert_eq!(
            labels,
            ["Settings", "Terminal", "Files", "Task manager", "Run...", "Lock", "Sleep", "Sign out", "Restart", "Shut down"]
        );
        let asks: Vec<&str> = all.iter().filter(|i| i.ask).map(|i| i.label).collect();
        assert_eq!(asks, ["Sign out", "Restart", "Shut down"]);
        assert!(all.iter().filter(|i| !i.ask).all(|i| i.label != "Restart"));
    }

    #[test]
    fn every_entry_sends_a_word_the_shell_knows() {
        let all = items(Have { settings: true, terminal: true, files: true, tasks: true, lock: true });
        for item in all {
            let known = ["settings:open", "terminal:open", "files:open", "tasks:open", "run:open", "power:"];
            assert!(known.iter().any(|k| item.event.starts_with(k)), "{}", item.event);
        }
    }
}
