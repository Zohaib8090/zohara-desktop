//! The list of the shortcuts (Super+slash or Super+F1): all of them as they are now, the person's own included, in the
//! middle of the screen, with a box to find one. The compositor writes the list (`shell_services::control::shortcuts`).

use std::rc::Rc;

use gtk4::{
    Align, Application, Box as GtkBox, Label, Orientation, PolicyType, ScrolledWindow, SearchEntry, gdk, pango, prelude::*,
};
use shell_model::{
    preset::LookConfig,
    shortcuts::{self, Group},
};

use crate::{SurfaceEventCallback, card::{Card, clear}};

const NAME: &str = "shortcuts";
const WIDTH: i32 = 860;
const HEIGHT: i32 = 560;
/// The room left free round the card on a small screen.
const ROUND: i32 = 48;

const MORE_CSS: &str = "box.zohara-shortcuts-card label.keys { background: rgba(127, 127, 127, 0.22); border-radius: 6px; padding: 2px 8px; } \
     box.zohara-shortcuts-card label.group { font-weight: bold; margin-top: 8px; }";

pub struct ShortcutsPanel {
    card: Rc<Card>,
    find: SearchEntry,
    lists: GtkBox,
    scroll: ScrolledWindow,
    on_event: Option<SurfaceEventCallback>,
}

impl ShortcutsPanel {
    pub fn new(app: &Application, look: &LookConfig, on_event: Option<SurfaceEventCallback>) -> Rc<Self> {
        let card = Card::new(app, NAME);
        card.card.set_halign(Align::Center);
        card.card.set_valign(Align::Center);
        let title = Label::new(Some("Keyboard shortcuts"));
        title.add_css_class("title-4");
        title.set_xalign(0.0);
        let find = SearchEntry::new();
        find.set_placeholder_text(Some("Find a shortcut"));
        let lists = GtkBox::new(Orientation::Horizontal, 24);
        lists.set_homogeneous(true);
        let scroll = ScrolledWindow::new();
        scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
        scroll.set_vexpand(true);
        scroll.set_child(Some(&lists));
        card.card.append(&title);
        card.card.append(&find);
        card.card.append(&scroll);

        let this = Rc::new(Self { card, find, lists, scroll, on_event });
        this.apply(look);
        let weak = Rc::downgrade(&this);
        this.card.on_leave(move || {
            if let Some(this) = weak.upgrade() {
                this.close();
            }
        });
        let weak = Rc::downgrade(&this);
        this.find.connect_search_changed(move |_| {
            if let Some(this) = weak.upgrade() {
                this.draw();
            }
        });
        this
    }

    pub fn apply(&self, look: &LookConfig) {
        self.card.look(look, MORE_CSS);
    }

    fn event(&self, what: &str) {
        if let Some(cb) = &self.on_event {
            cb(what);
        }
    }

    pub fn toggle(&self) {
        if self.card.win.is_visible() { self.close() } else { self.open() }
    }

    pub fn open(&self) {
        // no larger than the screen has room for
        let screen = gdk::Display::default()
            .and_then(|d| d.monitors().item(0))
            .and_then(|m| m.downcast::<gdk::Monitor>().ok())
            .map_or((WIDTH + ROUND, HEIGHT + ROUND), |m| (m.geometry().width(), m.geometry().height()));
        self.card.card.set_size_request(WIDTH.min(screen.0 - ROUND).max(280), HEIGHT.min(screen.1 - ROUND).max(200));
        self.find.set_text("");
        self.draw();
        self.scroll.vadjustment().set_value(0.0);
        self.card.win.present();
        self.find.grab_focus();
        self.event("shortcuts:opened");
    }

    pub fn close(&self) {
        if self.card.win.is_visible() {
            self.card.win.set_visible(false);
            self.event("shortcuts:closed");
        }
    }

    /// Read again each time: the settings file may have changed.
    fn draw(&self) {
        clear(&self.lists);
        let text = shell_services::control::shortcuts();
        let all = shortcuts::parse(text.as_deref().unwrap_or_default());
        let shown = shortcuts::matching(&all, &self.find.text());
        let rows: usize = shown.iter().map(|g| g.rows.len()).sum();
        self.event(&format!("shortcuts:rows:{rows}"));
        if shown.is_empty() {
            let none = if all.is_empty() { "The shortcuts can be listed in the Zohara session only." } else { "No shortcut has these words." };
            self.lists.append(&Label::new(Some(none)));
            return;
        }
        let (left, right) = shown.split_at(shortcuts::columns(&shown));
        self.lists.append(&column(left));
        self.lists.append(&column(right));
    }
}

fn column(groups: &[Group]) -> GtkBox {
    let out = GtkBox::new(Orientation::Vertical, 6);
    out.set_valign(Align::Start);
    for group in groups {
        let name = Label::new(Some(&group.name));
        name.add_css_class("group");
        name.set_xalign(0.0);
        out.append(&name);
        for row in &group.rows {
            let line = GtkBox::new(Orientation::Horizontal, 8);
            let words = Label::new(Some(&row.words));
            words.set_xalign(0.0);
            words.set_hexpand(true);
            words.set_wrap(true);
            words.set_wrap_mode(pango::WrapMode::WordChar);
            line.append(&words);
            for keys in &row.keys {
                let label = Label::new(Some(keys));
                label.add_css_class("keys");
                label.set_valign(Align::Center);
                line.append(&label);
            }
            out.append(&line);
        }
    }
    out
}
