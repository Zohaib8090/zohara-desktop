//! What the newer panels share: a full-screen layer window with a card on it, closed by a click outside the card or by
//! Escape. The look is `panel.rs`'s.

use std::rc::Rc;

use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, CssProvider, EventControllerKey, GestureClick, Orientation,
    PropagationPhase, gdk, glib, prelude::*,
};
use shell_model::preset::LookConfig;

use crate::panel;

pub struct Card {
    pub win: ApplicationWindow,
    pub card: GtkBox,
    name: &'static str,
    css: CssProvider,
}

impl Card {
    pub fn new(app: &Application, name: &'static str) -> Rc<Self> {
        let win = panel::window(app, name);
        let card = GtkBox::new(Orientation::Vertical, 10);
        card.add_css_class(&format!("zohara-{name}-card"));
        // without this the card stays at the top left, wherever it is told to be
        card.set_hexpand(true);
        card.set_vexpand(true);
        let backdrop = GtkBox::new(Orientation::Vertical, 0);
        backdrop.append(&card);
        win.set_child(Some(&backdrop));
        Rc::new(Self { win, card, name, css: panel::provider() })
    }

    pub fn look(&self, look: &LookConfig, more: &str) {
        self.css.load_from_string(&format!("{} {more}", panel::css(look, self.name)));
    }

    /// Calls `close` for a click outside the card and for Escape.
    pub fn on_leave(&self, close: impl Fn() + 'static) {
        let close = Rc::new(close);
        let Some(backdrop) = self.win.child() else { return };
        let outside = GestureClick::new();
        {
            let (close, card, around) = (Rc::clone(&close), self.card.clone(), backdrop.clone());
            outside.connect_pressed(move |_, _, x, y| {
                let inside = card
                    .compute_bounds(&around)
                    .is_some_and(|b| b.contains_point(&gtk4::graphene::Point::new(x as f32, y as f32)));
                if !inside {
                    close();
                }
            });
        }
        backdrop.add_controller(outside);
        let keys = EventControllerKey::new();
        // before a search box, which keeps Escape for itself
        keys.set_propagation_phase(PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        self.win.add_controller(keys);
    }
}

/// Takes every child out of a box.
pub fn clear(of: &GtkBox) {
    while let Some(child) = of.first_child() {
        of.remove(&child);
    }
}
