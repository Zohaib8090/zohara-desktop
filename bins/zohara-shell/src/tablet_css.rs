//! Tablet mode in the shell: the taskbar's and quick settings' targets are larger while the compositor says it is on.
//! Only styles are added, so everything goes back as it was when they are taken away.

use std::{cell::Cell, rc::Rc, time::Duration};

use gtk4::{CssProvider, gdk, glib};

/// How often the compositor's file is looked at.
const POLL: Duration = Duration::from_millis(500);

/// A finger's targets: the taskbar's buttons and everything that is pressed in quick settings.
const CSS: &str = "button.zohara-task-btn, button.zohara-launcher-btn, button.zohara-show-desktop, \
    button.zohara-notifications, .zohara-workspaces button { min-width: 48px; min-height: 48px; } \
    window.zohara-quick button { min-width: 48px; min-height: 48px; } \
    window.zohara-quick scale slider { min-width: 28px; min-height: 28px; }";

/// Watches for tablet mode for as long as the shell runs.
pub fn watch() {
    let Some(display) = gdk::Display::default() else { return };
    let css = CssProvider::new();
    css.load_from_string(CSS);
    let shown = Rc::new(Cell::new(false));
    glib::timeout_add_local(POLL, move || {
        let on = shell_services::control::tablet().is_some_and(|t| t.on);
        if shown.replace(on) != on {
            if on {
                // over the bar's own styles
                gtk4::style_context_add_provider_for_display(&display, &css, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
            } else {
                gtk4::style_context_remove_provider_for_display(&display, &css);
            }
        }
        glib::ControlFlow::Continue
    });
}
