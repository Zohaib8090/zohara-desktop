//! The small card that shows the volume or the screen's light for a moment after a key.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, CssProvider, Image, Label, Orientation,
    ProgressBar, gdk, glib, prelude::*,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

/// How long the card stays after the last key.
const SHOWN_FOR: Duration = Duration::from_millis(1500);
/// How far above the bottom edge it stands (clear of the bar).
const ABOVE_BOTTOM: i32 = 80;

pub struct Osd {
    win: ApplicationWindow,
    icon: Image,
    bar: ProgressBar,
    number: Label,
    /// Under the bar: the output a volume is of, when one is named.
    detail: Label,
    hide: RefCell<Option<glib::SourceId>>,
    /// The card now names the held modifiers, so that letting them go may take it away.
    held: Cell<bool>,
    /// The card of a locked modifier (icon and words), put back when another card has had its moment.
    locked: RefCell<Option<(String, String)>>,
}

impl Osd {
    pub fn new(app: &Application) -> Rc<Self> {
        let win = ApplicationWindow::builder().application(app).build();
        win.init_layer_shell();
        win.set_namespace(Some("zohara-osd"));
        win.set_layer(Layer::Overlay);
        win.set_anchor(Edge::Bottom, true);
        win.set_margin(Edge::Bottom, ABOVE_BOTTOM);
        win.set_keyboard_mode(KeyboardMode::None);
        win.add_css_class("zohara-osd");

        let css = CssProvider::new();
        css.load_from_string(
            "window.zohara-osd { background: transparent; } \
             box.zohara-osd-card { background: rgba(32, 32, 40, 0.94); color: #ffffff; \
             border-radius: 12px; padding: 12px 18px; border: 1px solid rgba(255, 255, 255, 0.10); } \
             box.zohara-osd-card progressbar trough, box.zohara-osd-card progressbar progress \
             { min-height: 6px; border-radius: 3px; }",
        );
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &css,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }

        let card = GtkBox::new(Orientation::Horizontal, 12);
        card.add_css_class("zohara-osd-card");
        let icon = Image::new();
        icon.set_pixel_size(20);
        let bar = ProgressBar::new();
        bar.set_width_request(160);
        bar.set_valign(Align::Center);
        let number = Label::new(None);
        number.set_width_chars(4);
        number.set_xalign(1.0);
        let detail = Label::new(None);
        detail.set_xalign(0.0);
        detail.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        detail.set_max_width_chars(24);
        detail.set_visible(false);
        let column = GtkBox::new(Orientation::Vertical, 2);
        column.append(&bar);
        column.append(&detail);
        card.append(&icon);
        card.append(&column);
        card.append(&number);
        win.set_child(Some(&card));

        Rc::new(Self {
            win,
            icon,
            bar,
            number,
            detail,
            hide: RefCell::new(None),
            held: Cell::new(false),
            locked: RefCell::default(),
        })
    }

    /// Shows `percent` with a named icon, and hides again after a moment.
    pub fn show(self: &Rc<Self>, icon: &str, percent: u8) {
        self.show_with_output(icon, percent, None);
    }

    /// Shows `percent` and, when given, the name of the output it is of (a device's name, cut by the caller).
    pub fn show_with_output(self: &Rc<Self>, icon: &str, percent: u8, output: Option<&str>) {
        self.icon.set_icon_name(Some(icon));
        self.bar.set_fraction(f64::from(percent.min(100)) / 100.0);
        self.number.set_ellipsize(gtk4::pango::EllipsizeMode::None);
        self.number.set_max_width_chars(-1);
        self.number.set_text(&format!("{percent}%"));
        self.number.set_width_chars(4);
        self.bar.set_visible(true);
        self.held.set(false);
        // set as text, never as markup: the name comes from a device
        self.detail.set_text(output.unwrap_or_default());
        self.detail.set_visible(output.is_some_and(|o| !o.is_empty()));
        self.appear();
    }

    /// Shows a few words with a named icon, and no bar.
    pub fn show_text(self: &Rc<Self>, icon: &str, text: &str) {
        self.words(icon, text);
        self.appear();
    }

    /// Puts the words on the card.
    fn words(&self, icon: &str, text: &str) {
        // a long title is cut with dots, never a card as wide as the screen
        self.number.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        self.number.set_max_width_chars(48);
        self.icon.set_icon_name(Some(icon));
        self.number.set_text(text);
        self.number.set_width_chars(-1);
        self.bar.set_visible(false);
        self.held.set(false);
        self.detail.set_visible(false);
    }

    /// Names the modifiers sticky keys holds. A locked one keeps the card up: it goes only when they are let go.
    pub fn show_held(self: &Rc<Self>, icon: &str, text: &str, locked: bool) {
        *self.locked.borrow_mut() = locked.then(|| (icon.to_owned(), text.to_owned()));
        self.show_text(icon, text);
        self.held.set(true);
        if locked && let Some(timer) = self.hide.borrow_mut().take() {
            timer.remove();
        }
    }

    /// Takes away the card of held modifiers, if it is the one up: another card stays.
    pub fn hide_held(&self) {
        self.locked.borrow_mut().take();
        if self.held.replace(false) {
            if let Some(timer) = self.hide.borrow_mut().take() {
                timer.remove();
            }
            self.win.set_visible(false);
        }
    }

    fn appear(self: &Rc<Self>) {
        self.win.present();
        if let Some(old) = self.hide.borrow_mut().take() {
            old.remove();
        }
        let this = Rc::downgrade(self);
        let timer = glib::timeout_add_local_once(SHOWN_FOR, move || {
            if let Some(osd) = this.upgrade() {
                osd.hide.borrow_mut().take();
                let locked = osd.locked.borrow().clone();
                match locked {
                    Some((icon, text)) => {
                        osd.words(&icon, &text);
                        osd.held.set(true);
                    }
                    None => osd.win.set_visible(false),
                }
            }
        });
        *self.hide.borrow_mut() = Some(timer);
    }
}
