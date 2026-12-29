//! Layer-shell surface management and KWin backdrop blur integration.

pub mod admin;
pub mod bar;
pub mod bar_keys;
pub mod bar_menu;
mod blur_ffi;
mod card;
pub mod clipboard;
mod clipboard_watch;
pub mod clock_card;
pub mod emoji;
pub mod menu;
pub mod notifications;
pub mod osd;
pub mod osk;
mod osk_keys;
mod panel;
pub mod power;
pub mod privacy_dot;
pub mod quick;
pub mod run;
pub mod shortcuts;
pub mod share;
pub mod share_sign;
pub mod shot_card;
pub mod session_end;
pub mod shot_edit;
pub mod wallpaper;

pub use bar::{BarSurface, SurfaceEventCallback, SurfaceManager};
pub use bar_keys::BarGroup;
pub use clipboard::ClipboardPanel;
pub use clock_card::ClockCard;
pub use emoji::EmojiPanel;
pub use menu::StartMenuOverlay;
pub use notifications::NotificationsUi;
pub use privacy_dot::PrivacyDot;
pub use osd::Osd;
pub use osk::Keyboard;
pub use power::PowerMenu;
pub use quick::QuickSettings;
pub use session_end::SessionEndCard;
/// Said under a volume above 100%, on the card and in quick settings.
pub const LOUD: &str = "Above 100% can damage speakers or your hearing";
pub use shortcuts::ShortcutsPanel;
pub use share::SharePicker;
pub use share_sign::ShareSign;
pub use shot_card::ShotCard;

use gdk4_wayland::prelude::*;
use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow, CssProvider, Label, gdk};
use gtk4_layer_shell::{Edge, Layer, LayerShell};

/// Create and present a bottom-anchored full-width layer-shell bar prototype
/// with translucent CSS styling and KWin backdrop blur.
pub fn build_bar_prototype(app: &Application) -> ApplicationWindow {
    let win = ApplicationWindow::builder()
        .application(app)
        .title("zohara-bar-prototype")
        .default_height(48)
        .build();

    win.init_layer_shell();
    win.set_layer(Layer::Top);
    win.set_anchor(Edge::Bottom, true);
    win.set_anchor(Edge::Left, true);
    win.set_anchor(Edge::Right, true);
    win.set_exclusive_zone(48);

    let css = CssProvider::new();
    css.load_from_string(
        "window.zohara-bar { background-color: rgba(24, 24, 36, 0.20); color: #ffffff; }",
    );
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
    win.add_css_class("zohara-bar");

    let label = Label::new(Some("Zohara Bar Prototype"));
    win.set_child(Some(&label));

    win.connect_map(|w| {
        apply_kwin_blur(w);
    });

    win.present();
    win
}

fn apply_kwin_blur(win: &ApplicationWindow) {
    let Some(surface) = win.surface() else {
        return;
    };
    let Ok(wl_surface) = surface.downcast::<gdk4_wayland::WaylandSurface>() else {
        return;
    };
    let Ok(wl_display) = wl_surface
        .display()
        .downcast::<gdk4_wayland::WaylandDisplay>()
    else {
        return;
    };

    // SAFETY: Both pointers come from live GDK Wayland objects on the main thread.
    #[allow(unsafe_code)]
    unsafe {
        let Some(display_ptr) = wl_display.wl_display_raw() else {
            return;
        };
        let Some(surface_ptr) = wl_surface.wl_surface_raw() else {
            return;
        };
        if let Err(err) = blur_ffi::enable_kwin_blur(display_ptr.as_ptr(), surface_ptr.as_ptr()) {
            eprintln!("shell-surface: blur unavailable: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn crate_compiles() {
        assert_eq!(1 + 1, 2);
    }
}
