//! The keyboard layout in use, as two letters ("EN", "UR") on the bar. A click takes the next layout: the compositor makes
//! the change, as Super+Space does. Hidden while there is one layout, or no compositor says what the layouts are. The
//! tooltip gives the full name.

use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Button, Label, Widget};
use shell_services::control::{self, KeyboardLayout};

use crate::PartContext;

/// How often the state file is read again; a click also reads it shortly after.
const EVERY: Duration = Duration::from_millis(500);
/// After a click the compositor has a moment to change the layout and write the file.
const AFTER_CLICK: Duration = Duration::from_millis(120);

/// The part shows only when there is a choice: two or more layouts.
fn visible_for(layout: Option<&KeyboardLayout>) -> bool {
    layout.is_some_and(|l| l.count > 1)
}

/// The tooltip: the full name of the layout in use, and what a click does.
fn tooltip_for(layout: &KeyboardLayout) -> String {
    format!("{}\nClick for the next layout", layout.name)
}

pub fn build(_ctx: &PartContext) -> Widget {
    let label = Label::new(None);
    label.add_css_class("zohara-keyboard-layout-text");
    let button = Button::new();
    button.add_css_class("zohara-keyboard-layout");
    button.set_focusable(false);
    button.set_child(Some(&label));
    show(&button, &label, control::keyboard_layout());

    button.connect_clicked(|button| {
        control::next_keyboard_layout();
        let weak = button.downgrade();
        glib::timeout_add_local_once(AFTER_CLICK, move || {
            if let Some(button) = weak.upgrade() {
                refresh(&button);
            }
        });
    });

    let weak = button.downgrade();
    glib::timeout_add_local(EVERY, move || {
        let Some(button) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        refresh(&button);
        glib::ControlFlow::Continue
    });
    button.upcast()
}

/// Reads the state file again and shows what it says.
fn refresh(button: &Button) {
    let Some(label) = button.child().and_then(|c| c.downcast::<Label>().ok()) else {
        return;
    };
    show(button, &label, control::keyboard_layout());
}

/// Sets the mark, the tooltip and the visibility; the text is set only when it changes.
fn show(button: &Button, label: &Label, layout: Option<KeyboardLayout>) {
    let visible = visible_for(layout.as_ref());
    button.set_visible(visible);
    let Some(layout) = layout.filter(|_| visible) else {
        return;
    };
    if label.text() != layout.mark {
        label.set_text(&layout.mark);
    }
    let tip = tooltip_for(&layout);
    if button.tooltip_text().as_deref() != Some(tip.as_str()) {
        button.set_tooltip_text(Some(&tip));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(count: usize) -> KeyboardLayout {
        KeyboardLayout {
            count,
            mark: "EN".into(),
            name: "English (US)".into(),
        }
    }

    #[test]
    fn the_part_shows_only_with_two_layouts() {
        assert!(!visible_for(None), "no compositor: nothing to show");
        assert!(!visible_for(Some(&layout(1))), "one layout: hidden");
        assert!(visible_for(Some(&layout(2))));
        assert!(visible_for(Some(&layout(3))));
    }

    #[test]
    fn the_tooltip_gives_the_full_name() {
        assert_eq!(
            tooltip_for(&layout(2)),
            "English (US)\nClick for the next layout"
        );
    }
}
