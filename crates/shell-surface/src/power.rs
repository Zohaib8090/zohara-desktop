//! The power menu (Super+X): programs and the power entries in one small panel by the bar. Sign out, restart and shut
//! down ask first, with Cancel as the default. Entries for programs that are not installed are left out. What an entry
//! does is sent as an event (the same words the start menu sends); the shell acts on them.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, EventControllerKey, GestureClick, Label,
    Orientation, ScrolledWindow, gdk, glib, prelude::*,
};
use gtk4_layer_shell::{Edge as LayerEdge, KeyboardMode, Layer, LayerShell};
use shell_model::preset::{Edge, LookConfig, ThemeMode};
use shell_services::apps::{command_exists_in_path, find_terminal};

use crate::SurfaceEventCallback;

/// How long the confirming button waits, longer than a double click.
const CONFIRM_AFTER: Duration = Duration::from_millis(600);

/// Between the rows, and between them where the screen is too low for that.
const SPACING: i32 = 6;
const TIGHT_SPACING: i32 = 2;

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
    /// More than one person can sign in.
    pub switch: bool,
    /// `logind` says it can hibernate, and restart into the firmware's settings.
    pub hibernate: bool,
    pub firmware: bool,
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
        // pages first: what stands below keeps its place at the foot of the panel
        out.push(item("Apps", "settings:page:Apps", false));
        out.push(item("Display", "settings:page:Display", false));
        out.push(item("Sound", "settings:page:Sound", false));
        out.push(item("Network", "settings:page:Network & internet", false));
        out.push(item("Bluetooth", "settings:page:Bluetooth & devices", false));
        out.push(item("Power", "settings:page:Power & battery", false));
        out.push(item("About", "settings:page:About", false));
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
    if have.switch {
        out.push(item("Switch user", "power:switch-user", false));
    }
    out.push(item("Sleep", "power:sleep", false));
    if have.hibernate {
        out.push(item("Hibernate", "power:hibernate", false));
    }
    out.push(item("Sign out", "power:logout", true));
    // above Restart, so the last two rows keep their places
    if have.firmware {
        out.push(item("Restart to firmware settings", "power:restart-firmware", true));
    }
    out.push(item("Restart", "power:restart", true));
    out.push(item("Shut down", "power:shutdown", true));
    out
}

/// The entry a typed letter goes to: the next one after `at` whose name starts with it, round the end. None for a
/// letter no entry starts with.
pub fn by_letter(items: &[Item], at: Option<usize>, letter: char) -> Option<usize> {
    let letter = letter.to_ascii_lowercase();
    let from = at.map_or(0, |at| at + 1);
    (0..items.len())
        .map(|n| (from + n) % items.len())
        .find(|&i| items[i].label.chars().next().is_some_and(|c| c.to_ascii_lowercase() == letter))
}

/// What is installed now.
pub fn have_now() -> Have {
    let path = std::env::var_os("PATH");
    let on_path = |cmd: &str| command_exists_in_path(cmd, path.as_deref());
    let can = shell_services::logind::can();
    Have {
        hibernate: can.hibernate,
        firmware: can.firmware,
        settings: on_path("zohara-settings"),
        terminal: find_terminal(std::env::var("ZOHARA_TERMINAL").ok().as_deref(), path.as_deref()).is_ok(),
        files: on_path("xdg-open"),
        tasks: task_manager().is_some(),
        lock: on_path("zohara-lock"),
        switch: on_path("zohara-lock") && shell_services::logind::can_switch_user(),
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
         window.zohara-power.dialog {{ background-color: rgba(0, 0, 0, 0.45); }} \
         box.zohara-power-card.dialog {{ border-radius: 18px; padding: 20px; }} \
         box.zohara-power-card.dialog button {{ min-height: 40px; }} \
         box.zohara-power-card .zohara-power-title {{ font-size: 1.35em; font-weight: bold; }} \
         box.zohara-power-card .zohara-power-note {{ opacity: 0.7; margin-bottom: 10px; }} \
         box.zohara-power-card {{ background-color: rgba({r}, {g}, {b}, 0.97); color: {fg}; \
           border-radius: 12px; padding: 10px; border: 1px solid rgba(127, 127, 127, 0.30); }} \
         box.zohara-power-card button {{ background: rgba(127, 127, 127, 0.16); color: inherit; \
           border-color: transparent; box-shadow: none; border-radius: 8px; }} \
         box.zohara-power-card button:hover {{ background: rgba(127, 127, 127, 0.32); }} \
         box.zohara-power-card button:focus {{ outline: 2px solid {accent}; outline-offset: -2px; }} \
         box.zohara-power-card button.on {{ background: {accent}; color: #ffffff; }} \
         box.zohara-power-card.tight button {{ min-height: 26px; padding-top: 2px; padding-bottom: 2px; }}",
        accent = look.accent
    )
}

fn shortcut_keys() -> gdk::ModifierType {
    gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SUPER_MASK
}

fn clear(card: &GtkBox) {
    while let Some(child) = card.first_child() {
        card.remove(&child);
    }
}

pub struct PowerMenu {
    win: ApplicationWindow,
    card: GtkBox,
    /// The card scrolls where the screen is too low for every entry.
    scroll: ScrolledWindow,
    /// A question is shown, not the entries.
    asking: Cell<bool>,
    /// The question stands alone in the middle of the screen (the start menu asked for it): Cancel closes it.
    dialog: Cell<bool>,
    /// Where the panel stands when it is the menu.
    edge: Cell<Edge>,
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

        let card = GtkBox::new(Orientation::Vertical, SPACING);
        card.add_css_class("zohara-power-card");
        card.set_width_request(220);
        let scroll = ScrolledWindow::new();
        scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        scroll.set_propagate_natural_height(true);
        scroll.set_propagate_natural_width(true);
        scroll.set_child(Some(&card));
        // without this the card stays at the top of the screen, wherever the bar is
        scroll.set_vexpand(true);
        let backdrop = GtkBox::new(Orientation::Vertical, 0);
        backdrop.append(&scroll);
        win.set_child(Some(&backdrop));

        let this = Rc::new(Self { win, card, scroll, asking: Cell::new(false), dialog: Cell::new(false), edge: Cell::new(bar_edge), css: provider, on_event, shown: RefCell::default() });
        this.apply(look, bar_edge);

        // where the entries do not all fit (hibernate and the firmware restart on a low screen), the rows close up, so
        // that Shut down is not below the edge when the panel opens
        {
            let weak = Rc::downgrade(&this);
            this.scroll.vadjustment().connect_changed(move |a| {
                if a.page_size() > 0.0 && a.upper() > a.page_size() + 0.5 {
                    let weak = weak.clone();
                    // not from inside the layout that told us
                    glib::idle_add_local_once(move || {
                        if let Some(this) = weak.upgrade() {
                            this.tight(true);
                        }
                    });
                }
            });
        }

        // a click outside the card, or Escape, closes it
        let outside = GestureClick::new();
        {
            let weak = Rc::downgrade(&this);
            let backdrop = backdrop.clone();
            outside.connect_pressed(move |_, _, x, y| {
                let Some(this) = weak.upgrade() else { return };
                // the scroll area and not the card: where the card scrolls, a press on the scrollbar is not outside
                let inside = this
                    .scroll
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
            keys.connect_key_pressed(move |_, key, _, state| match weak.upgrade() {
                Some(this) if key == gdk::Key::Escape => {
                    this.close();
                    glib::Propagation::Stop
                }
                Some(this) if !this.asking.get() && !state.intersects(shortcut_keys()) => {
                    if key.to_unicode().is_some_and(|c| this.go_to_letter(c)) {
                        glib::Propagation::Stop
                    } else {
                        glib::Propagation::Proceed
                    }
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
        self.edge.set(bar_edge);
        self.place();
        self.scroll.set_margin_top(8);
        self.scroll.set_margin_bottom(8);
        self.scroll.set_margin_start(8);
        self.scroll.set_margin_end(8);
    }

    /// By the bar as a menu, in the middle of a darkened screen as a dialog.
    fn place(&self) {
        let dialog = self.dialog.get();
        self.scroll.set_halign(if dialog { Align::Center } else { Align::Start });
        self.scroll.set_valign(match (dialog, self.edge.get()) {
            (true, _) => Align::Center,
            (false, Edge::Top) => Align::Start,
            (false, _) => Align::End,
        });
        self.card.set_width_request(if dialog { 340 } else { 220 });
        if dialog {
            self.win.add_css_class("dialog");
            self.card.add_css_class("dialog");
        } else {
            self.win.remove_css_class("dialog");
            self.card.remove_css_class("dialog");
        }
    }

    /// Asks "Shut down?" (restart, sign out) in the middle of the screen. `action` is the word after `power:`.
    pub fn confirm(self: &Rc<Self>, action: &str) {
        let event = format!("power:{action}");
        let have = Have { firmware: true, hibernate: true, ..have_now() };
        let Some(item) = items(have).into_iter().find(|i| i.ask && i.event == event) else { return };
        *self.shown.borrow_mut() = vec![item];
        self.dialog.set(true);
        self.tight(false);
        self.place();
        self.win.present();
        self.ask(item);
        self.event("power-menu:asked");
    }

    fn event(&self, what: &str) {
        if let Some(cb) = &self.on_event {
            cb(what);
        }
    }

    pub fn toggle(self: &Rc<Self>) {
        if self.win.is_visible() && !self.dialog.get() {
            self.close();
        } else {
            self.open();
        }
    }

    pub fn open(self: &Rc<Self>) {
        *self.shown.borrow_mut() = items(have_now());
        self.dialog.set(false);
        self.place();
        self.tight(false);
        self.list();
        self.win.present();
        self.focus_first();
        self.event("power-menu:opened");
        let labels: Vec<&str> = self.shown.borrow().iter().map(|i| i.label).collect();
        self.event(&format!("power-menu:entries {}", labels.join("|")));
    }

    pub fn close(&self) {
        if self.win.is_visible() {
            self.win.set_visible(false);
            self.event("power-menu:closed");
        }
    }

    fn tight(&self, on: bool) {
        self.card.set_spacing(if on { TIGHT_SPACING } else { SPACING });
        if on {
            self.card.add_css_class("tight");
        } else {
            self.card.remove_css_class("tight");
        }
    }

    fn focus_first(&self) {
        if let Some(first) = self.card.first_child() {
            first.grab_focus();
        }
    }

    /// Moves the focus to the next entry starting with `letter`; false when there is none.
    fn go_to_letter(&self, letter: char) -> bool {
        let mut buttons = Vec::new();
        let mut child = self.card.first_child();
        while let Some(c) = child {
            child = c.next_sibling();
            buttons.push(c);
        }
        let at = buttons.iter().position(gtk4::prelude::WidgetExt::has_focus);
        let to = by_letter(&self.shown.borrow(), at, letter);
        to.and_then(|to| buttons.get(to)).is_some_and(WidgetExt::grab_focus)
    }

    /// The entries, as buttons.
    fn list(self: &Rc<Self>) {
        self.asking.set(false);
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
        self.asking.set(true);
        clear(&self.card);
        let dialog = self.dialog.get();
        let title = Label::new(Some(&format!("{}?", item.label)));
        self.card.append(&title);
        if dialog {
            title.add_css_class("zohara-power-title");
            let note = Label::new(Some("Open programs are asked to close first."));
            note.add_css_class("zohara-power-note");
            note.set_wrap(true);
            self.card.append(&note);
        }
        let cancel = Button::with_label("Cancel");
        let weak = Rc::downgrade(self);
        cancel.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                if this.dialog.get() {
                    this.close();
                } else {
                    this.list();
                    this.focus_first();
                }
            }
        });
        let yes = Button::with_label(item.label);
        yes.add_css_class("on");
        let weak = Rc::downgrade(self);
        yes.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.run(item);
            }
        });
        if dialog {
            let row = GtkBox::new(Orientation::Horizontal, SPACING);
            row.set_homogeneous(true);
            row.append(&cancel);
            row.append(&yes);
            self.card.append(&row);
        } else {
            self.card.append(&cancel);
            self.card.append(&yes);
        }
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
        let all = items(Have { settings: true, terminal: true, files: true, tasks: true, lock: true, ..Have::default() });
        let labels: Vec<&str> = all.iter().map(|i| i.label).collect();
        assert_eq!(
            labels,
            ["Apps", "Display", "Sound", "Network", "Bluetooth", "Power", "About", "Settings", "Terminal", "Files",
                "Task manager", "Run...", "Lock", "Sleep", "Sign out", "Restart", "Shut down"]
        );
        let asks: Vec<&str> = all.iter().filter(|i| i.ask).map(|i| i.label).collect();
        assert_eq!(asks, ["Sign out", "Restart", "Shut down"]);
        assert!(all.iter().filter(|i| !i.ask).all(|i| i.label != "Restart"));
    }

    #[test]
    fn switch_user_stands_under_lock() {
        let labels: Vec<&str> = items(Have { lock: true, switch: true, ..Have::default() }).iter().map(|i| i.label).collect();
        assert_eq!(labels, ["Run...", "Lock", "Switch user", "Sleep", "Sign out", "Restart", "Shut down"]);
    }

    #[test]
    fn every_entry_sends_a_word_the_shell_knows() {
        let all = items(Have { settings: true, terminal: true, files: true, tasks: true, lock: true, ..Have::default() });
        for item in all {
            if let Some(page) = item.event.strip_prefix("settings:page:") {
                assert!(shell_model::settings_pages::is_page(page), "{page}");
                continue;
            }
            let known = ["settings:open", "terminal:open", "files:open", "tasks:open", "run:open", "power:"];
            assert!(known.iter().any(|k| item.event.starts_with(k)), "{}", item.event);
        }
    }

    #[test]
    fn hibernate_and_firmware_show_only_where_the_machine_has_them() {
        let labels = |have| items(have).iter().map(|i| i.label).collect::<Vec<_>>();
        assert_eq!(
            labels(Have { hibernate: true, firmware: true, ..Have::default() }),
            ["Run...", "Sleep", "Hibernate", "Sign out", "Restart to firmware settings", "Restart", "Shut down"]
        );
        assert_eq!(labels(Have { hibernate: true, ..Have::default() }), ["Run...", "Sleep", "Hibernate", "Sign out", "Restart", "Shut down"]);
        let firmware = items(Have { firmware: true, ..Have::default() });
        assert!(firmware.iter().any(|i| i.event == "power:restart-firmware" && i.ask));
        assert!(!firmware.iter().any(|i| i.label == "Hibernate"));
    }

    #[test]
    fn a_letter_goes_round_the_entries_that_start_with_it() {
        let all = items(Have { settings: true, terminal: true, files: true, tasks: true, lock: true, ..Have::default() });
        let at = |label: &str| all.iter().position(|i| i.label == label).unwrap();
        assert_eq!(by_letter(&all, None, 's'), Some(at("Sound")));
        assert_eq!(by_letter(&all, Some(at("Sound")), 'S'), Some(at("Settings")));
        assert_eq!(by_letter(&all, Some(at("Shut down")), 's'), Some(at("Sound")), "round the end");
        assert_eq!(by_letter(&all, Some(at("Files")), 'f'), Some(at("Files")), "the only one");
        assert_eq!(by_letter(&all, None, 'z'), None);
        assert_eq!(by_letter(&[], None, 's'), None);
    }
}
