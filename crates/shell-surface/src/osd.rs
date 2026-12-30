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
use shell_model::choices::OsdPlace;

/// How long the card stays after the last key.
fn shown_for() -> Duration {
    Duration::from_millis(shell_parts::choices::get().osd.shown_ms.into())
}
/// How far from the top or bottom edge it stands (clear of the bar).
const FROM_EDGE: i32 = 80;

/// How full the bar is, out of `most` percent: the bar keeps its size, so above 100 it stands for more.
fn share(percent: u8, most: u8) -> f64 {
    f64::from(percent.min(most)) / f64::from(most.max(1))
}

/// The characters of room a card of words asks for: all of the text, to the same length it is cut at.
fn word_room(text: &str) -> i32 {
    i32::try_from(text.chars().count().min(48)).unwrap_or(48)
}

/// Puts the card where the person wants it: at an edge, or without one in the middle.
fn place(win: &ApplicationWindow) {
    let wanted = shell_parts::choices::get().osd.place;
    win.set_anchor(Edge::Bottom, wanted == OsdPlace::Bottom);
    win.set_anchor(Edge::Top, wanted == OsdPlace::Top);
}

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
    /// The battery warning (icon and words): up until the compositor takes it away, apart from the modifiers' card, so
    /// that neither takes the other away.
    battery: RefCell<Option<(String, String)>>,
}

impl Osd {
    pub fn new(app: &Application) -> Rc<Self> {
        let win = ApplicationWindow::builder().application(app).build();
        win.init_layer_shell();
        win.set_namespace(Some("zohara-osd"));
        win.set_layer(Layer::Overlay);
        for edge in [Edge::Bottom, Edge::Top] {
            win.set_margin(edge, FROM_EDGE);
        }
        place(&win);
        win.set_keyboard_mode(KeyboardMode::None);
        win.add_css_class("zohara-osd");

        let css = CssProvider::new();
        css.load_from_string(
            "window.zohara-osd { background: transparent; } \
             box.zohara-osd-card { background: rgba(32, 32, 40, 0.94); color: #ffffff; \
             border-radius: 12px; padding: 12px 18px; border: 1px solid rgba(255, 255, 255, 0.10); } \
             box.zohara-osd-card progressbar trough, box.zohara-osd-card progressbar progress \
             { min-height: 6px; border-radius: 3px; } \
             box.zohara-osd-card label.loud { color: #ff6b6b; font-weight: bold; }",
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
            battery: RefCell::default(),
        })
    }

    /// Shows `percent` with a named icon, and hides again after a moment.
    pub fn show(self: &Rc<Self>, icon: &str, percent: u8) {
        self.show_with_output(icon, percent, 100, None);
    }

    /// Shows `percent` and, when given, the name of the output it is of (a device's name, cut by the caller).
    /// `most` is the end of the bar: 150 while the volume may go above 100. Above 100 the number is red.
    pub fn show_with_output(self: &Rc<Self>, icon: &str, percent: u8, most: u8, output: Option<&str>) {
        self.icon.set_icon_name(Some(icon));
        self.bar.set_fraction(share(percent, most));
        if percent > 100 {
            self.number.add_css_class("loud");
        } else {
            self.number.remove_css_class("loud");
        }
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
        // room for all of it: a text that may be cut asks for next to no width, and the card came out too narrow
        self.number.set_width_chars(word_room(text));
        self.number.remove_css_class("loud");
        self.bar.set_visible(false);
        self.held.set(false);
        self.detail.set_visible(false);
    }

    /// Names the modifiers sticky keys holds. A locked one keeps the card up: it goes only when they are let go.
    pub fn show_held(self: &Rc<Self>, icon: &str, text: &str, locked: bool) {
        *self.locked.borrow_mut() = locked.then(|| (icon.to_owned(), text.to_owned()));
        self.show_text(icon, text);
        self.held.set(true);
        // under the battery warning the card has its moment only: the warning comes back after it
        if locked && self.battery.borrow().is_none() && let Some(timer) = self.hide.borrow_mut().take() {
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
            self.rest();
        }
    }

    /// The battery warning: it stays up, and comes back after any other card has had its moment.
    pub fn show_battery(self: &Rc<Self>, icon: &str, text: &str) {
        *self.battery.borrow_mut() = Some((icon.to_owned(), text.to_owned()));
        self.show_text(icon, text);
        if let Some(timer) = self.hide.borrow_mut().take() {
            timer.remove();
        }
    }

    /// Takes the battery warning away. Another card that is having its moment stays for the rest of it.
    pub fn hide_battery(&self) {
        // no timer: the warning is what is on the screen now
        if self.battery.borrow_mut().take().is_some() && self.hide.borrow().is_none() {
            self.rest();
        }
    }

    /// What stays on the screen with no passing card: the battery warning, else a locked modifier's card, else nothing.
    fn rest(&self) {
        let battery = self.battery.borrow().clone();
        let modifiers = battery.is_none();
        match battery.or_else(|| self.locked.borrow().clone()) {
            Some((icon, text)) => {
                self.words(&icon, &text);
                self.held.set(modifiers);
                self.win.present();
            }
            None => self.win.set_visible(false),
        }
    }

    fn appear(self: &Rc<Self>) {
        place(&self.win);
        // as small as what is on it now: a card before it may have been wider
        self.win.set_default_size(1, 1);
        self.win.present();
        if let Some(old) = self.hide.borrow_mut().take() {
            old.remove();
        }
        let this = Rc::downgrade(self);
        let timer = glib::timeout_add_local_once(shown_for(), move || {
            if let Some(osd) = this.upgrade() {
                osd.hide.borrow_mut().take();
                osd.rest();
            }
        });
        *self.hide.borrow_mut() = Some(timer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_covers_more_when_louder_is_allowed() {
        assert_eq!(share(50, 100), 0.5);
        assert_eq!(share(75, 150), 0.5);
        assert_eq!(share(150, 150), 1.0);
        assert_eq!(share(120, 100), 1.0);
    }

    // one test function: GTK is used from one thread only
    #[test]
    #[ignore = "needs a display; run under xvfb-run"]
    fn the_battery_warning_and_the_modifiers_card_do_not_take_each_other_away() {
        gtk4::init().unwrap();
        let app = Application::builder().application_id("org.zohara.OsdTest").build();
        app.register(gtk4::gio::Cancellable::NONE).unwrap();
        let osd = Osd::new(&app);
        let pass = || {
            let end = std::time::Instant::now() + shown_for() + Duration::from_millis(200);
            while std::time::Instant::now() < end {
                glib::MainContext::default().iteration(false);
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let up = || osd.win.is_visible().then(|| osd.number.text().to_string());
        let battery = Some("battery".to_owned());
        let shift = Some("shift".to_owned());

        // a modifier pressed and let go under the warning: the warning stays
        osd.show_battery("battery-caution-symbolic", "battery");
        osd.show_held("input-keyboard-symbolic", "shift", false);
        assert_eq!(up(), shift);
        osd.hide_held();
        assert_eq!(up(), battery);
        // a locked modifier has its moment, then the warning is back
        osd.show_held("input-keyboard-symbolic", "shift", true);
        pass();
        assert_eq!(up(), battery);
        // the warning taken away: the locked modifier's card is still wanted
        osd.hide_battery();
        assert_eq!(up(), shift);
        // a warning over a locked modifier, taken away while the modifier is let go: nothing is left
        osd.show_battery("battery-caution-symbolic", "battery");
        osd.hide_held();
        assert_eq!(up(), battery);
        osd.hide_battery();
        assert_eq!(up(), None);
        // taken away while another card passes: that card has its moment, and nothing follows
        osd.show_battery("battery-caution-symbolic", "battery");
        osd.show_text("x", "other");
        osd.hide_battery();
        assert_eq!(up(), Some("other".to_owned()));
        pass();
        assert_eq!(up(), None);
    }
}
