//! The accessibility page of quick settings: the keys' switches, the pointer's, the magnifier and its step, the colour
//! filter, animations and the size of all text. The compositor keeps the choices (and their next start); the page sends
//! them over the control socket and shows what the compositor's state file says.

use std::{rc::Rc, time::Duration};

use gtk4::{Box as GtkBox, Button, DropDown, Label, Orientation, Switch, glib, prelude::*};
use shell_services::control;

use super::{Now, QuickSettings, heading, sheet::Sheet, sheet::Update, text_row};

/// The labels of the switches for keys, in the order the compositor's state file lists them (`control::SWITCHES`).
const KEYS: [&str; 4] = [
    "Sticky keys: a tap holds Shift, Ctrl, Alt or Super",
    "Slow keys: a key counts only when held a moment",
    "Bounce keys: a quick repeat of a key is ignored",
    "Mouse keys: the number pad moves and clicks",
];

/// The colour filters by their labels, in the order of `control::FILTERS`.
const FILTER_LABELS: [&str; 6] = [
    "Off",
    "Invert colours",
    "Greyscale",
    "Red weakness (protanopia)",
    "Green weakness (deuteranopia)",
    "Blue weakness (tritanopia)",
];

/// The compositor is given a moment to write its state file back after it was asked for a change.
fn told(sent: bool) -> bool {
    std::thread::sleep(Duration::from_millis(80));
    sent
}

/// What the page shows, as the compositor's state and the text size say it now: a change in it draws the page again.
pub(super) fn access_key(now: &Now) -> String {
    format!("{:?}{:?}", now.access, now.text)
}

/// The same as `access_key`, read now (off the thread that draws).
pub(super) fn access_now() -> String {
    format!("{:?}{:?}", control::access(), control::text_size())
}

impl QuickSettings {
    /// The page: back, then the groups. Without a compositor to say what is on, only the way back is drawn.
    pub(super) fn draw_access(self: &Rc<Self>, sheet: &mut Sheet, now: &Now) {
        *self.access_key.borrow_mut() = access_key(now);
        sheet.still("head", "", || Self::head(&self.back(), "Accessibility"));
        let Some(access) = &now.access else {
            sheet.still("silent", "", || {
                let label = Label::new(Some("The compositor does not say what is on, so nothing can be changed here."));
                label.set_wrap(true);
                label.set_xalign(0.0);
                label
            });
            return;
        };
        // the tests read what the page was last given to show
        self.event(&format!(
            "quick:access switches={} magnifier={} filter={} animations={}",
            access.switches.map(|on| if on { '1' } else { '0' }).iter().collect::<String>(),
            access.magnifier,
            access.colour_filter,
            u8::from(access.animations),
        ));

        sheet.still("keys", "", || heading("Keys"));
        for (index, label) in KEYS.iter().enumerate() {
            self.switch_part(sheet, control::SWITCHES[index], label, move |now| now.switches[index]);
        }
        sheet.still("pointer", "", || heading("Pointer"));
        self.switch_part(sheet, "locate-pointer", "Find the pointer: press Ctrl alone", |a| a.switches[4]);
        self.switch_part(sheet, "shake-pointer", "Larger pointer when it is shaken", |a| a.switches[5]);

        sheet.still("screen", "", || heading("Screen"));
        sheet.live("magnifier", "", || self.magnifier_row());
        sheet.live("filter", "", || self.filter_row());
        self.switch_part(sheet, "animations", "Animations: windows and menus move", |a| a.animations);

        // the size of all text, as the other places of the panel show it
        if now.text.is_some() {
            sheet.still("text-size", "", || heading("Text size"));
            sheet.live("text", "", || text_row(now));
        }
        self.note_part(sheet);
    }

    /// A label and a switch, named `qs-acc-ID` for the tests. `id` is a switch of the control socket, or `animations`.
    fn switch_part(
        self: &Rc<Self>,
        sheet: &mut Sheet,
        id: &'static str,
        label: &str,
        on: impl Fn(&control::Access) -> bool + 'static,
    ) {
        sheet.live(id, "", || {
            let row = GtkBox::new(Orientation::Horizontal, 8);
            let text = Label::new(Some(label));
            text.set_hexpand(true);
            text.set_xalign(0.0);
            text.set_wrap(true);
            row.append(&text);
            let switch = Switch::new();
            switch.set_valign(gtk4::Align::Center);
            switch.set_widget_name(&format!("qs-acc-{id}"));
            let weak = Rc::downgrade(self);
            let handler = switch.connect_state_set(move |_, wanted| {
                if let Some(this) = weak.upgrade() {
                    this.then_refresh(
                        move || {
                            told(if id == "animations" {
                                control::set_animations(wanted)
                            } else {
                                control::set_switch(id, wanted)
                            })
                        },
                        "Could not change that setting",
                    );
                }
                glib::Propagation::Proceed
            });
            row.append(&switch);
            let update: Update = Box::new(move |now: &Now| {
                let Some(access) = &now.access else { return };
                let value = on(access);
                // blocked: showing a setting is no choice of it
                switch.block_signal(&handler);
                switch.set_active(value);
                switch.set_state(value);
                switch.unblock_signal(&handler);
            });
            (row.upcast(), update)
        });
    }

    /// The magnifier: its step, one larger, one smaller, or off.
    fn magnifier_row(self: &Rc<Self>) -> (gtk4::Widget, Update) {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let label = Label::new(None);
        label.set_hexpand(true);
        label.set_xalign(0.0);
        row.append(&label);
        let buttons = [
            (Button::from_icon_name("zoom-out-symbolic"), "Smaller", "out"),
            (Button::from_icon_name("zoom-in-symbolic"), "Larger", "in"),
            (Button::with_label("Off"), "Magnifier off", "off"),
        ];
        for (button, tip, word) in buttons {
            button.set_tooltip_text(Some(tip));
            button.set_widget_name(&format!("qs-acc-magnifier-{word}"));
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.then_refresh(move || told(control::set_magnifier(word)), "Could not change the magnifier");
                }
            });
            row.append(&button);
        }
        let update: Update = Box::new(move |now: &Now| {
            let step = now.access.as_ref().map_or(0, |a| a.magnifier);
            label.set_text(&if step == 0 {
                "Magnifier: off".to_owned()
            } else {
                format!("Magnifier: step {step} of {}", control::MAGNIFIER_STEPS)
            });
        });
        (row.upcast(), update)
    }

    /// The colour filter, as a choice from a drop-down; the one in use is shown.
    fn filter_row(self: &Rc<Self>) -> (gtk4::Widget, Update) {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let label = Label::new(Some("Colour filter"));
        label.set_hexpand(true);
        label.set_xalign(0.0);
        row.append(&label);
        let pick = DropDown::from_strings(&FILTER_LABELS);
        pick.set_widget_name("qs-acc-filter");
        let weak = Rc::downgrade(self);
        let handler = pick.connect_selected_notify(move |dropdown| {
            let Some(&wanted) = control::FILTERS.get(dropdown.selected() as usize) else {
                return;
            };
            if let Some(this) = weak.upgrade() {
                this.then_refresh(move || told(control::set_colour_filter(wanted)), "Could not change the colour filter");
            }
        });
        row.append(&pick);
        let update: Update = Box::new(move |now: &Now| {
            let Some(access) = &now.access else { return };
            let at = control::FILTERS.iter().position(|f| *f == access.colour_filter).unwrap_or(0) as u32;
            if pick.selected() != at {
                pick.block_signal(&handler);
                pick.set_selected(at);
                pick.unblock_signal(&handler);
            }
        });
        (row.upcast(), update)
    }

    /// Whether the compositor's choices or the text size changed since the page was drawn.
    pub(super) fn access_changed(&self, now: &str) -> bool {
        now != *self.access_key.borrow()
    }
}
