//! Emoji picker: a search field and a grid of emoji, in a card in the middle of the screen. Choosing one copies it
//! to the clipboard, closes the card and shows a short notice. The recently used ones come first, for this session only.

use std::{cell::RefCell, rc::Rc};

use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, EventControllerKey, FlowBox,
    GestureClick, Label, Orientation, PolicyType, PropagationPhase, ScrolledWindow, SearchEntry,
    SelectionMode, gdk, glib, prelude::*,
};
use shell_model::{
    emoji::{self, Emoji, Recent},
    preset::LookConfig,
};

use crate::{Osd, SurfaceEventCallback, panel};

const NAME: &str = "emoji";
/// Emoji in a row of the grid.
const PER_ROW: u32 = 8;

pub struct EmojiPanel {
    win: ApplicationWindow,
    card: GtkBox,
    css: gtk4::CssProvider,
    search: SearchEntry,
    grid: FlowBox,
    osd: Rc<Osd>,
    on_event: Option<SurfaceEventCallback>,
    /// The emoji used in this session. It is not written anywhere.
    recent: RefCell<Recent>,
}

impl EmojiPanel {
    pub fn new(
        app: &Application,
        look: &LookConfig,
        osd: Rc<Osd>,
        on_event: Option<SurfaceEventCallback>,
    ) -> Rc<Self> {
        let win = panel::window(app, NAME);
        let backdrop = GtkBox::new(Orientation::Vertical, 0);
        backdrop.set_halign(Align::Fill);
        backdrop.set_valign(Align::Fill);
        let card = GtkBox::new(Orientation::Vertical, 10);
        card.add_css_class(&format!("zohara-{NAME}-card"));
        card.set_width_request(380);
        card.set_halign(Align::Center);
        card.set_valign(Align::Center);
        card.set_margin_top(8);
        card.set_margin_bottom(8);
        card.set_margin_start(8);
        card.set_margin_end(8);

        let search = SearchEntry::new();
        search.set_placeholder_text(Some("Search emoji"));
        let grid = FlowBox::new();
        grid.set_selection_mode(SelectionMode::None);
        grid.set_homogeneous(true);
        grid.set_min_children_per_line(PER_ROW);
        grid.set_max_children_per_line(PER_ROW);
        let scroll = ScrolledWindow::new();
        scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
        scroll.set_min_content_height(240);
        scroll.set_max_content_height(360);
        scroll.set_propagate_natural_height(true);
        scroll.set_child(Some(&grid));
        card.append(&search);
        card.append(&scroll);
        backdrop.append(&card);
        win.set_child(Some(&backdrop));

        let this = Rc::new(Self {
            win,
            card,
            css: panel::provider(),
            search,
            grid,
            osd,
            on_event,
            recent: RefCell::new(Recent::default()),
        });
        this.apply(look);
        this.wire(&backdrop);
        this
    }

    /// Takes on the look of the preset.
    pub fn apply(&self, look: &LookConfig) {
        self.css.load_from_string(&panel::css(look, NAME));
    }

    fn wire(self: &Rc<Self>, backdrop: &GtkBox) {
        let outside = GestureClick::new();
        {
            let weak = Rc::downgrade(self);
            let card = self.card.clone();
            let backdrop = backdrop.clone();
            outside.connect_pressed(move |_, _, x, y| {
                let Some(this) = weak.upgrade() else {
                    return;
                };
                let inside = card.compute_bounds(&backdrop).is_some_and(|b| {
                    b.contains_point(&gtk4::graphene::Point::new(x as f32, y as f32))
                });
                if !inside {
                    this.close();
                }
            });
        }
        backdrop.add_controller(outside);

        // capture: Escape closes even while the search field has the focus
        let keys = EventControllerKey::new();
        keys.set_propagation_phase(PropagationPhase::Capture);
        {
            let weak = Rc::downgrade(self);
            keys.connect_key_pressed(move |_, key, _, _| match weak.upgrade() {
                Some(this) if key == gdk::Key::Escape => {
                    this.close();
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            });
        }
        self.win.add_controller(keys);

        {
            let weak = Rc::downgrade(self);
            self.search.connect_search_changed(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.fill();
                }
            });
        }
        // Enter in the search field chooses the first emoji shown
        {
            let weak = Rc::downgrade(self);
            self.search.connect_activate(move |_| {
                let Some(this) = weak.upgrade() else {
                    return;
                };
                let first = emoji::shown(&this.search.text(), &this.recent.borrow())
                    .first()
                    .copied();
                if let Some(first) = first {
                    this.pick(first);
                }
            });
        }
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
        self.search.set_text("");
        self.win.present();
        self.event("emoji:opened");
        self.fill();
        self.search.grab_focus();
    }

    pub fn close(&self) {
        if !self.win.is_visible() {
            return;
        }
        self.win.set_visible(false);
        self.event("emoji:closed");
    }

    /// Fills the grid with what the search field asks for.
    fn fill(self: &Rc<Self>) {
        while let Some(child) = self.grid.first_child() {
            self.grid.remove(&child);
        }
        for e in emoji::shown(&self.search.text(), &self.recent.borrow()) {
            let glyph = gtk4::Label::new(None);
            glyph.set_markup(&format!("<span size=\"x-large\">{}</span>", e.glyph));
            let button = Button::new();
            button.set_child(Some(&glyph));
            button.set_tooltip_text(Some(e.name));
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.pick(e);
                }
            });
            self.grid.append(&button);
        }
        if self.grid.first_child().is_none() {
            self.grid.append(&Label::new(Some("No emoji match")));
        }
    }

    /// Copies the emoji, remembers it, closes the card and says so.
    fn pick(&self, e: &'static Emoji) {
        if let Some(display) = gdk::Display::default() {
            display.clipboard().set_text(e.glyph);
        }
        self.recent.borrow_mut().push(e);
        self.close();
        self.osd
            .show_text("edit-copy-symbolic", &format!("Copied {}", e.glyph));
    }
}
