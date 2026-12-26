//! The card that waits for programs to close before the shell signs out, restarts or shuts down (Lane D, D3). It sits in a
//! corner, with no backdrop and no exclusive keyboard, so that a program's own Save question can still be answered. It is
//! on the overlay layer: the compositor hides the top layer under a full-screen window, and gives the keyboard on sight
//! only to overlay surfaces.
//! Go back has the focus (ringed, so that it is seen which button Enter presses), and Escape does the same. The rules are in `shell_model::session_end`.

use std::rc::Rc;

use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, EventControllerKey, Label, Orientation,
    gdk, glib, pango, prelude::*,
};
use gtk4_layer_shell::{Edge as LayerEdge, KeyboardMode, Layer, LayerShell};
use shell_model::preset::{LookConfig, ThemeMode};
use shell_model::session_end::Card;

/// Titles on the card are cut to this many characters on screen.
const TITLE_WIDTH: i32 = 40;

/// The card's own colours, from the look of the preset.
fn css(look: &LookConfig) -> String {
    let (r, g, b, fg) = match look.mode {
        ThemeMode::Dark => (28, 30, 40, "#ffffff"),
        ThemeMode::Light => (242, 244, 248, "#111111"),
    };
    format!(
        "window.zohara-session-end {{ background: transparent; }} \
         box.zohara-session-end-card {{ background-color: rgba({r}, {g}, {b}, 0.97); color: {fg}; \
           border-radius: 12px; padding: 12px; border: 1px solid rgba(127, 127, 127, 0.30); }} \
         box.zohara-session-end-card button {{ background: rgba(127, 127, 127, 0.16); color: inherit; \
           border-color: transparent; box-shadow: none; border-radius: 8px; }} \
         box.zohara-session-end-card button:hover {{ background: rgba(127, 127, 127, 0.32); }} \
         box.zohara-session-end-card button:focus {{ outline: 2px solid #3584e4; outline-offset: -2px; }}"
    )
}

/// The line above the programs that block the action.
pub fn blocked_heading(count: usize) -> String {
    match count {
        1 => "A program asks to wait".to_owned(),
        n => format!("{n} programs ask to wait"),
    }
}

/// The first line of the card: how many windows are still open.
pub fn heading(count: usize) -> String {
    match count {
        1 => "1 window is still open".to_owned(),
        n => format!("{n} windows are still open"),
    }
}

pub struct SessionEndCard {
    win: ApplicationWindow,
    head: Label,
    titles: GtkBox,
    anyway: Button,
    back: Button,
    css: CssProvider,
}

impl SessionEndCard {
    /// `on_back` runs for Go back and for Escape; `on_anyway` runs for the action's own button. The card is not shown
    /// until `show`.
    pub fn new(app: &Application, look: &LookConfig, on_back: Rc<dyn Fn()>, on_anyway: Rc<dyn Fn()>) -> Rc<Self> {
        let win = ApplicationWindow::builder().application(app).build();
        // without it the theme's window colour shows in the corners around the rounded card
        win.add_css_class("zohara-session-end");
        win.init_layer_shell();
        win.set_namespace(Some("zohara-session-end"));
        win.set_layer(Layer::Overlay);
        // only the corner: the surface is as big as the card, never the whole screen
        win.set_anchor(LayerEdge::Bottom, true);
        win.set_anchor(LayerEdge::Right, true);
        win.set_margin(LayerEdge::Bottom, 16);
        win.set_margin(LayerEdge::Right, 16);
        // on demand, not exclusive: the programs keep the keyboard they need
        win.set_keyboard_mode(KeyboardMode::OnDemand);

        let provider = CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(&display, &provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }

        let body = GtkBox::new(Orientation::Vertical, 8);
        body.add_css_class("zohara-session-end-card");
        body.set_width_request(300);
        body.set_halign(Align::End);
        body.set_valign(Align::End);
        let head = Label::new(None);
        head.set_xalign(0.0);
        let titles = GtkBox::new(Orientation::Vertical, 2);
        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.set_homogeneous(true);
        let back = Button::with_label("Go back");
        {
            let on_back = Rc::clone(&on_back);
            back.connect_clicked(move |_| on_back());
        }
        let anyway = Button::with_label("anyway");
        anyway.connect_clicked(move |_| on_anyway());
        row.append(&back);
        row.append(&anyway);
        body.append(&head);
        body.append(&titles);
        body.append(&row);
        win.set_child(Some(&body));
        win.set_visible(false);

        // Escape is Go back, and the card's keys stop there; every other key goes on to the program that has it
        let keys = EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                on_back();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        win.add_controller(keys);

        let this = Rc::new(Self { win, head, titles, anyway, back, css: provider });
        this.apply(look);
        this
    }

    /// Takes on the look of the preset.
    pub fn apply(&self, look: &LookConfig) {
        self.css.load_from_string(&css(look));
    }

    /// Shows the card, or refreshes it while it is up: the programs still open, by title, and the action's name.
    pub fn show(&self, card: &Card) {
        let windows = card.titles.len() + card.more;
        let blocked = !card.blockers.is_empty();
        self.head.set_label(&if blocked { blocked_heading(card.blockers.len()) } else { heading(windows) });
        while let Some(child) = self.titles.first_child() {
            self.titles.remove(&child);
        }
        let under = (blocked && windows > 0).then(|| heading(windows));
        for title in card.blockers.iter().chain(&under).chain(&card.titles) {
            let line = Label::new(Some(title));
            line.set_xalign(0.0);
            line.set_ellipsize(pango::EllipsizeMode::End);
            line.set_max_width_chars(TITLE_WIDTH);
            self.titles.append(&line);
        }
        if card.more > 0 {
            let more = Label::new(Some(&format!("and {} more", card.more)));
            more.set_xalign(0.0);
            self.titles.append(&more);
        }
        self.anyway.set_label(&format!("{} anyway", card.action.label()));
        self.win.present();
        // Go back has the focus, so that Enter gives up rather than forces the action
        self.back.grab_focus();
    }

    /// What the card says now, read from its labels: the heading, then each line under it.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![self.head.label().to_string()];
        let mut child = self.titles.first_child();
        while let Some(line) = child {
            child = line.next_sibling();
            lines.extend(line.downcast_ref::<Label>().map(|l| l.label().to_string()));
        }
        lines
    }

    /// Hides the card. Nothing else happens: the request it showed is over or was dropped.
    pub fn hide(&self) {
        self.win.set_visible(false);
    }
}
