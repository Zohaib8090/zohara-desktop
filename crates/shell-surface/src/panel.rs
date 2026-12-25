//! What the pickers share: the look of quick settings, and a full-screen layer window that holds a card.

use gtk4::{Application, ApplicationWindow, CssProvider, gdk, prelude::*};
use gtk4_layer_shell::{Edge as LayerEdge, KeyboardMode, Layer, LayerShell};
use shell_model::preset::{LookConfig, ThemeMode};

/// The style of a picker's card, in the colours of the preset. `name` is the picker's own name, so the classes are
/// `zohara-<name>` for the window and `zohara-<name>-card` for the card.
pub fn css(look: &LookConfig, name: &str) -> String {
    let (r, g, b, fg) = match look.mode {
        ThemeMode::Dark => (28, 30, 40, "#ffffff"),
        ThemeMode::Light => (242, 244, 248, "#111111"),
    };
    format!(
        "window.zohara-{name} {{ background-color: rgba(0, 0, 0, 0.01); }} \
         box.zohara-{name}-card {{ background-color: rgba({r}, {g}, {b}, 0.97); color: {fg}; \
           border-radius: 12px; padding: 14px; border: 1px solid rgba(127, 127, 127, 0.30); }} \
         box.zohara-{name}-card button {{ background: rgba(127, 127, 127, 0.16); color: inherit; \
           border-color: transparent; box-shadow: none; border-radius: 8px; }} \
         box.zohara-{name}-card button:hover {{ background: rgba(127, 127, 127, 0.32); }} \
         box.zohara-{name}-card button:disabled, box.zohara-{name}-card entry:disabled {{ opacity: 0.45; }} \
         box.zohara-{name}-card button.on {{ background: {accent}; color: #ffffff; }} \
         box.zohara-{name}-card entry {{ background: rgba(127, 127, 127, 0.16); color: inherit; }}",
        accent = look.accent
    )
}

/// A provider for the picker's style, added to the display once. Its text is replaced when the look changes.
pub fn provider() -> CssProvider {
    let provider = CssProvider::new();
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
    provider
}

/// A full-screen layer window for a picker. The keyboard is given to it on demand, so typing and Escape reach it.
pub fn window(app: &Application, name: &str) -> ApplicationWindow {
    let win = ApplicationWindow::builder().application(app).build();
    win.init_layer_shell();
    win.set_namespace(Some(&format!("zohara-{name}")));
    win.set_layer(Layer::Overlay);
    for edge in [
        LayerEdge::Top,
        LayerEdge::Bottom,
        LayerEdge::Left,
        LayerEdge::Right,
    ] {
        win.set_anchor(edge, true);
    }
    win.set_keyboard_mode(KeyboardMode::OnDemand);
    win.add_css_class(&format!("zohara-{name}"));
    win
}

/// For the tests: the mapped widgets under `from` whose names start with `prefix`, each as `name=x,y,width,height` in
/// the window's points.
pub fn places(from: &gtk4::Widget, window: &gtk4::Widget, prefix: &str, found: &mut Vec<String>) {
    let mut child = from.first_child();
    while let Some(widget) = child {
        let name = widget.widget_name();
        if name.starts_with(prefix)
            && widget.is_mapped()
            && let Some(b) = widget.compute_bounds(window)
        {
            found.push(format!("{name}={:.0},{:.0},{:.0},{:.0}", b.x(), b.y(), b.width(), b.height()));
        }
        places(&widget, window, prefix, found);
        child = widget.next_sibling();
    }
}
