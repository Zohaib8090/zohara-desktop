//! The small card that shows the volume or the screen's light for a moment after a key.

use std::{cell::RefCell, rc::Rc, time::Duration};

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
    hide: RefCell<Option<glib::SourceId>>,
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
        card.append(&icon);
        card.append(&bar);
        card.append(&number);
        win.set_child(Some(&card));

        Rc::new(Self {
            win,
            icon,
            bar,
            number,
            hide: RefCell::new(None),
        })
    }

    /// Shows `percent` with a named icon, and hides again after a moment.
    pub fn show(self: &Rc<Self>, icon: &str, percent: u8) {
        self.icon.set_icon_name(Some(icon));
        self.bar.set_fraction(f64::from(percent.min(100)) / 100.0);
        self.number.set_text(&format!("{percent}%"));
        self.number.set_width_chars(4);
        self.bar.set_visible(true);
        self.appear();
    }

    /// Shows a few words with a named icon, and no bar.
    pub fn show_text(self: &Rc<Self>, icon: &str, text: &str) {
        self.icon.set_icon_name(Some(icon));
        self.number.set_text(text);
        self.number.set_width_chars(-1);
        self.bar.set_visible(false);
        self.appear();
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
                osd.win.set_visible(false);
            }
        });
        *self.hide.borrow_mut() = Some(timer);
    }
}
