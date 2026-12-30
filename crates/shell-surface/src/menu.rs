//! Layer-shell Start menu overlay window (S4 & S5).
//!
//! Renders the `StartMenuHandle` inside a full-screen transparent layer-shell
//! window (`Layer::Overlay`, `KeyboardMode::OnDemand`, `exclusive_zone(-1)`)
//! so clicking anywhere outside the menu card closes it reliably on KWin,
//! even over empty desktop background.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, CssProvider, EventControllerKey,
    GestureClick, Orientation,
};
use gtk4_layer_shell::{Edge as LayerEdge, KeyboardMode, Layer, LayerShell};
use shell_adapter::AppsService;
use shell_model::preset::{Edge, LauncherConfig, LookConfig};
use shell_parts::{StartMenuHandle, build_start_menu};
use shell_services::start_pins::StartPins;
use ui_sizes::MenuSizes;

use crate::{SurfaceEventCallback, apply_kwin_blur};

type HookSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// Where the menu opens and how large it is (`launcher.style`). A name not known here is the corner, as before there
/// were others.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Style {
    Corner,
    /// In the middle of the screen, as in Windows 11.
    Centred,
    /// Over all of the screen but the bar.
    Full,
}

impl Style {
    fn of(name: &str) -> Self {
        match name {
            "centred" => Self::Centred,
            "full" => Self::Full,
            _ => Self::Corner,
        }
    }
}

/// Programs in a line of the menu that covers the screen (as many as fit, at most this).
const FULL_COLUMNS: u16 = 10;

/// Manages the Start menu layer-shell surface and coordinates open/close with bars.
pub struct StartMenuOverlay {
    win: ApplicationWindow,
    handle: StartMenuHandle,
    is_open: Rc<Cell<bool>>,
    on_event: Option<SurfaceEventCallback>,
    on_open_bar: HookSlot,
    on_closed_bar: HookSlot,
    css: CssProvider,
}

impl StartMenuOverlay {
    /// Create the Start menu overlay (initially hidden).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        app: &Application,
        launcher: &LauncherConfig,
        look: &LookConfig,
        sizes: &MenuSizes,
        bar_edge: Edge,
        bar_thickness: i32,
        apps_service: Rc<dyn AppsService>,
        pinned: Rc<StartPins>,
        on_event: Option<SurfaceEventCallback>,
    ) -> Rc<Self> {
        let css = install_menu_css(look, sizes);

        let win = ApplicationWindow::builder()
            .application(app)
            .title("zohara-start-menu")
            .build();

        win.init_layer_shell();
        win.set_namespace(Some("zohara-start-menu"));
        win.set_layer(Layer::Overlay);
        win.set_exclusive_zone(-1);
        win.set_keyboard_mode(KeyboardMode::OnDemand);
        win.set_anchor(LayerEdge::Top, true);
        win.set_anchor(LayerEdge::Bottom, true);
        win.set_anchor(LayerEdge::Left, true);
        win.set_anchor(LayerEdge::Right, true);
        win.add_css_class("zohara-menu-backdrop");

        let is_open = Rc::new(Cell::new(false));
        let on_open_bar: HookSlot = Rc::new(RefCell::new(None));
        let on_closed_bar: HookSlot = Rc::new(RefCell::new(None));

        let backdrop = GtkBox::new(Orientation::Vertical, 0);
        backdrop.set_hexpand(true);
        backdrop.set_vexpand(true);

        let close_action: HookSlot = Rc::new(RefCell::new(None));
        let close_cb: Rc<dyn Fn()> = {
            let ca = Rc::clone(&close_action);
            Rc::new(move || {
                if let Some(f) = ca.borrow().as_ref() {
                    f();
                }
            })
        };

        // never wider or taller than the screen has room for
        let screen = gdk::Display::default()
            .and_then(|d| d.monitors().item(0))
            .and_then(|m| m.downcast::<gdk::Monitor>().ok())
            .map(|m| m.geometry());
        let mut launcher = launcher.clone();
        let mut sizes = sizes.clone();
        let style = Style::of(&launcher.style);
        if style == Style::Full && let Some(screen) = &screen {
            let side = if matches!(bar_edge, Edge::Left | Edge::Right) { bar_thickness } else { 0 };
            launcher.width = u16::try_from(screen.width() - 48 - side).unwrap_or(u16::MAX);
            sizes.columns = Some(FULL_COLUMNS);
            sizes.height = u16::try_from(screen.height()).ok();
        }
        if let Some(screen) = &screen {
            let widest = u16::try_from(screen.width() - 48).unwrap_or(u16::MAX);
            launcher.width = launcher.width.min(widest.max(320));
        }
        let handle = build_start_menu(
            &launcher,
            &sizes,
            apps_service,
            pinned,
            on_event.clone(),
            Some(close_cb),
        );

        let card = handle.widget().clone();
        if let Some(screen) = &screen {
            let room = screen.height() - bar_thickness - 40;
            if card.height_request() > room {
                card.set_height_request(room.max(200));
            }
        }
        match bar_edge {
            Edge::Bottom => {
                card.set_halign(Align::Start);
                card.set_valign(Align::End);
                card.set_margin_bottom(bar_thickness + 8);
                card.set_margin_start(12);
            }
            Edge::Top => {
                card.set_halign(Align::Start);
                card.set_valign(Align::Start);
                card.set_margin_top(bar_thickness + 8);
                card.set_margin_start(12);
            }
            Edge::Left => {
                card.set_halign(Align::Start);
                card.set_valign(Align::Start);
                card.set_margin_start(bar_thickness + 8);
                card.set_margin_top(12);
            }
            Edge::Right => {
                card.set_halign(Align::End);
                card.set_valign(Align::Start);
                card.set_margin_end(bar_thickness + 8);
                card.set_margin_top(12);
            }
        }

        if style != Style::Corner {
            // in the middle of the screen, beside the bar all the same
            match bar_edge {
                Edge::Bottom | Edge::Top => {
                    card.set_halign(Align::Center);
                    card.set_margin_start(0);
                }
                Edge::Left | Edge::Right => {
                    card.set_valign(Align::Center);
                    card.set_margin_top(0);
                }
            }
        }

        // Put a flexible spacer in backdrop so card sits at the right edge
        if matches!(bar_edge, Edge::Bottom) {
            let spacer = GtkBox::new(Orientation::Vertical, 0);
            spacer.set_vexpand(true);
            backdrop.append(&spacer);
        }
        backdrop.append(&card);
        win.set_child(Some(&backdrop));

        if look.glass.blur {
            win.connect_map(|w| {
                apply_kwin_blur(w);
            });
        }

        let overlay = Rc::new(Self {
            win: win.clone(),
            handle: handle.clone(),
            is_open: Rc::clone(&is_open),
            on_event: on_event.clone(),
            on_open_bar: Rc::clone(&on_open_bar),
            on_closed_bar: Rc::clone(&on_closed_bar),
            css,
        });

        {
            let ov = Rc::downgrade(&overlay);
            *close_action.borrow_mut() = Some(Rc::new(move || {
                if let Some(o) = ov.upgrade() {
                    o.close();
                }
            }));
        }

        // Click outside the menu card closes the menu.
        let outside_click = GestureClick::new();
        {
            let ov = Rc::downgrade(&overlay);
            let card_ref = card.clone();
            let bd_ref = backdrop.clone();
            outside_click.connect_pressed(move |_, _, x, y| {
                if let Some(bounds) = card_ref.compute_bounds(&bd_ref) {
                    let fx = x as f32;
                    let fy = y as f32;
                    if fx >= bounds.x()
                        && fx <= bounds.x() + bounds.width()
                        && fy >= bounds.y()
                        && fy <= bounds.y() + bounds.height()
                    {
                        return;
                    }
                }
                if let Some(o) = ov.upgrade() {
                    o.close();
                }
            });
        }
        backdrop.add_controller(outside_click);

        // Escape key closes the menu.
        let key_ctl = EventControllerKey::new();
        {
            let ov = Rc::downgrade(&overlay);
            key_ctl.connect_key_pressed(move |_, key, _, _| {
                if key == gdk::Key::Escape {
                    if let Some(o) = ov.upgrade() {
                        o.close();
                    }
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
        }
        win.add_controller(key_ctl);
        // the search box takes Escape for itself and only says that searching stopped
        {
            let ov = Rc::downgrade(&overlay);
            handle.search_entry().connect_stop_search(move |_| {
                if let Some(o) = ov.upgrade() {
                    o.close();
                }
            });
        }

        overlay
    }

    /// Register callbacks so auto-hide bars reveal before menu opens and hide after menu closes (S5).
    pub fn set_bar_coordination(
        &self,
        reveal_bar: Option<Rc<dyn Fn()>>,
        allow_bar_hide: Option<Rc<dyn Fn()>>,
    ) {
        *self.on_open_bar.borrow_mut() = reveal_bar;
        *self.on_closed_bar.borrow_mut() = allow_bar_hide;
    }

    /// Return whether the Start menu is currently visible.
    pub fn is_open(&self) -> bool {
        self.is_open.get()
    }

    /// Borrow the underlying `StartMenuHandle`.
    pub fn handle(&self) -> &StartMenuHandle {
        &self.handle
    }

    /// Open the Start menu (revealing an auto-hide bar first if registered).
    pub fn open(&self) {
        if self.is_open.get() {
            return;
        }
        if let Some(reveal) = self.on_open_bar.borrow().as_ref() {
            reveal();
        }
        if let Some(cb) = &self.on_event {
            cb("menu:opening");
        }
        self.is_open.set(true);
        self.handle.reset();
        self.win.set_visible(true);
        self.win.present();
        self.handle.focus_search();
        if let Some(cb) = &self.on_event {
            cb("menu:opened");
        }
    }

    /// Close the Start menu (allowing an auto-hide bar to hide only after menu is gone).
    pub fn close(&self) {
        if !self.is_open.get() {
            return;
        }
        if let Some(cb) = &self.on_event {
            cb("menu:closing");
        }
        self.is_open.set(false);
        self.win.set_visible(false);
        if let Some(cb) = &self.on_event {
            cb("menu:closed");
        }
        if let Some(allow_hide) = self.on_closed_bar.borrow().as_ref() {
            allow_hide();
        }
    }

    /// Toggle open/close.
    pub fn toggle(&self) {
        if self.is_open.get() {
            self.close();
        } else {
            self.open();
        }
    }

    /// Destroy the overlay window.
    pub fn destroy(&self) {
        // an open menu holds the hiding bars: they are let go first
        self.close();
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_remove_provider_for_display(&display, &self.css);
        }
        self.win.destroy();
    }
}

fn install_menu_css(look: &LookConfig, sizes: &MenuSizes) -> CssProvider {
    let radius = sizes.radius.unwrap_or(if look.glass.radius > 0 {
        look.glass.radius
    } else {
        12
    });
    let text = sizes
        .text
        .map(|t| format!("box.zohara-start-menu {{ font-size: {}; }} ", crate::bar::font_size(i32::from(t))))
        .unwrap_or_default();
    // Nearly solid when blur is off; translucent when blur is on.
    let alpha = if look.glass.blur {
        look.glass.opacity.clamp(0.45, 0.85)
    } else {
        0.95
    };
    let (r, g, b, fg) = match look.mode {
        shell_model::preset::ThemeMode::Dark => (24, 26, 36, "#ffffff"),
        shell_model::preset::ThemeMode::Light => (242, 244, 248, "#111111"),
    };
    let css_str = format!(
        "{text}window.zohara-menu-backdrop {{ background-color: rgba(0, 0, 0, 0.01); }} \
         box.zohara-start-menu {{ background-color: rgba({r}, {g}, {b}, {alpha:.2}); \
           color: {fg}; border-radius: {radius}px; padding: 14px; \
           border: 1px solid rgba(255, 255, 255, 0.14); }} \
         label.zohara-menu-section {{ font-weight: bold; margin-top: 6px; }} \
         box.zohara-start-menu button {{ background: rgba(127, 127, 127, 0.14); color: inherit; \
           border-color: transparent; box-shadow: none; }} \
         box.zohara-start-menu button:hover {{ background: rgba(127, 127, 127, 0.32); }} \
         box.zohara-start-menu entry {{ background: rgba(127, 127, 127, 0.16); color: inherit; }} \
         box.zohara-folder-tile {{ background-color: rgba(255, 255, 255, 0.06); \
           border-radius: 8px; padding: 6px; }} \
         box.zohara-start-menu popover > contents, box.zohara-start-menu popover > arrow {{ \
           background-color: rgb({r}, {g}, {b}); color: {fg}; \
           border: 1px solid rgba(127, 127, 127, 0.35); }}"
    );

    let css = CssProvider::new();
    css.load_from_string(&css_str);
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
    css
}
