//! The notification popups and the list of them: two layer-shell windows in the corner by the first bar.
//!
//! The texts come from other programs. They are only ever set as plain text on labels, never as markup.

use std::cell::Cell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, EventControllerKey,
    GestureClick, Image, Label, Orientation, PolicyType, ScrolledWindow, gdk, glib, pango,
};
use gtk4_layer_shell::{Edge as LayerEdge, KeyboardMode, Layer, LayerShell};
use notifications::{Center, Notification};
use shell_model::preset::{Edge, LookConfig, ThemeMode};
use ui_sizes::NotificationSizes;

use crate::{SurfaceEventCallback, apply_kwin_blur};

/// The sizes in use: what is set, else what a part does by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sizes {
    width: i32,
    icon: i32,
    text: u16,
    spacing: i32,
    padding: u16,
    radius: u16,
}

impl Sizes {
    fn new(set: &NotificationSizes, look_radius: u16, screen_width: Option<i32>) -> Self {
        let width = i32::from(set.width.unwrap_or(360));
        Self {
            // never wider than the screen
            width: screen_width.map_or(width, |w| width.min((w - 32).max(200))),
            icon: i32::from(set.icon.unwrap_or(40)),
            text: set.text.unwrap_or(13),
            spacing: i32::from(set.spacing.unwrap_or(8)),
            padding: set.padding.unwrap_or(12),
            radius: set
                .radius
                .unwrap_or(if look_radius > 0 { look_radius } else { 12 }),
        }
    }
}

fn css(look: &LookConfig, sizes: &Sizes) -> String {
    let ((r, g, b), fg) = match look.mode {
        ThemeMode::Dark => ((24, 26, 36), "#ffffff"),
        ThemeMode::Light => ((242, 244, 248), "#111111"),
    };
    let alpha = if look.glass.blur {
        look.glass.opacity.clamp(0.45, 0.85)
    } else {
        0.96
    };
    let Sizes {
        text,
        padding,
        radius,
        ..
    } = *sizes;
    let inner = radius.min(8);
    format!(
        "window.zohara-notify {{ background: transparent; color: {fg}; font-size: {text}px; }} \
         window.zohara-notify .zohara-notify-card {{ background-color: rgba({r}, {g}, {b}, {alpha:.2}); \
           color: {fg}; padding: {padding}px; border-radius: {radius}px; \
           border: 1px solid rgba(127, 127, 127, 0.35); }} \
         window.zohara-notify .zohara-notify-card.critical {{ border: 2px solid #e5484d; }} \
         window.zohara-notify .zohara-notify-summary {{ font-weight: bold; }} \
         window.zohara-notify .zohara-notify-app {{ opacity: 0.7; }} \
         window.zohara-notify button {{ min-height: 0; min-width: 0; padding: 3px 10px; color: inherit; \
           background: rgba(127, 127, 127, 0.18); border-color: transparent; box-shadow: none; \
           border-radius: {inner}px; }} \
         window.zohara-notify button:hover {{ background: rgba(127, 127, 127, 0.38); }}"
    )
}

/// A label that shows its text as it is, wraps, and never makes its card wider.
fn label(text: &str, class: &str, lines: Option<i32>) -> Label {
    let label = Label::new(None);
    label.set_text(text);
    label.add_css_class(class);
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.set_wrap(true);
    label.set_wrap_mode(pango::WrapMode::WordChar);
    label.set_max_width_chars(1);
    if let Some(lines) = lines {
        label.set_lines(lines);
        label.set_ellipsize(pango::EllipsizeMode::End);
    }
    label
}

fn card(center: &Rc<Center>, n: &Notification, sizes: &Sizes, popup: bool) -> GtkBox {
    let card = GtkBox::new(Orientation::Horizontal, sizes.spacing);
    card.add_css_class("zohara-notify-card");
    if n.critical {
        card.add_css_class("critical");
    }
    card.set_size_request(sizes.width, -1);

    let theme = gdk::Display::default().map(|d| gtk4::IconTheme::for_display(&d));
    let name = n
        .icon
        .as_deref()
        .filter(|name| theme.as_ref().is_some_and(|t| t.has_icon(name)))
        .unwrap_or("dialog-information");
    let icon = Image::from_icon_name(name);
    icon.set_pixel_size(sizes.icon);
    icon.set_valign(Align::Start);
    card.append(&icon);

    let column = GtkBox::new(Orientation::Vertical, sizes.spacing / 2);
    column.set_hexpand(true);
    let head = GtkBox::new(Orientation::Horizontal, sizes.spacing);
    head.append(&label(&n.summary, "zohara-notify-summary", Some(2)));
    let close = Button::with_label("✕");
    close.set_valign(Align::Start);
    close.set_tooltip_text(Some("Dismiss"));
    {
        let (center, id) = (Rc::clone(center), n.id);
        close.connect_clicked(move |_| center.dismiss(id));
    }
    head.append(&close);
    column.append(&head);
    if !n.app.is_empty() {
        column.append(&label(&n.app, "zohara-notify-app", Some(1)));
    }
    if !n.body.is_empty() {
        column.append(&label(&n.body, "zohara-notify-body", popup.then_some(4)));
    }
    if !n.actions.is_empty() {
        let row = gtk4::FlowBox::new();
        row.set_selection_mode(gtk4::SelectionMode::None);
        row.set_max_children_per_line(4);
        row.set_column_spacing(sizes.spacing.unsigned_abs());
        for (key, name) in &n.actions {
            let button = Button::with_label(name);
            if let Some(text) = button.child().and_downcast::<Label>() {
                text.set_ellipsize(pango::EllipsizeMode::End);
                text.set_max_width_chars(14);
            }
            let (center, id, key) = (Rc::clone(center), n.id, key.clone());
            button.connect_clicked(move |_| center.invoke(id, &key));
            row.insert(&button, -1);
        }
        column.append(&row);
    }
    card.append(&column);

    if n.has_default {
        let click = GestureClick::new();
        let (center, id) = (Rc::clone(center), n.id);
        click.connect_released(move |_, _, _, _| center.invoke(id, "default"));
        card.add_controller(click);
    }
    card
}

fn layer_window(
    app: &Application,
    title: &str,
    keyboard: KeyboardMode,
    blur: bool,
) -> ApplicationWindow {
    let win = ApplicationWindow::builder()
        .application(app)
        .title(title)
        .build();
    win.init_layer_shell();
    win.set_namespace(Some(title));
    win.set_layer(Layer::Overlay);
    // beside the bars, not over them
    win.set_exclusive_zone(0);
    win.set_keyboard_mode(keyboard);
    win.add_css_class("zohara-notify");
    if blur {
        win.connect_map(apply_kwin_blur);
    }
    win
}

fn clear_children(of: &GtkBox) {
    while let Some(child) = of.first_child() {
        of.remove(&child);
    }
}

/// The windows that show what the `Center` holds.
pub struct NotificationsUi {
    center: Rc<Center>,
    popups: ApplicationWindow,
    popup_list: GtkBox,
    panel: ApplicationWindow,
    panel_box: GtkBox,
    css: CssProvider,
    look: std::cell::RefCell<(LookConfig, NotificationSizes, Edge)>,
    open: Cell<bool>,
    queued: Cell<bool>,
    /// Popups last put on the screen, so each is reported once.
    reported: Cell<u32>,
    on_event: Option<SurfaceEventCallback>,
    /// How many are kept, for the bar's button.
    count: Rc<Cell<usize>>,
}

impl NotificationsUi {
    pub fn new(
        app: &Application,
        center: Rc<Center>,
        look: &LookConfig,
        sizes: &NotificationSizes,
        bar_edge: Edge,
        on_event: Option<SurfaceEventCallback>,
    ) -> Rc<Self> {
        let popups = layer_window(
            app,
            "zohara-notifications",
            KeyboardMode::None,
            look.glass.blur,
        );
        let popup_list = GtkBox::new(Orientation::Vertical, 0);
        popups.set_child(Some(&popup_list));

        let panel = layer_window(
            app,
            "zohara-notification-list",
            KeyboardMode::OnDemand,
            look.glass.blur,
        );
        let panel_box = GtkBox::new(Orientation::Vertical, 0);
        panel.set_child(Some(&panel_box));

        let css = CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &css,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }

        let ui = Rc::new(Self {
            center: Rc::clone(&center),
            popups,
            popup_list,
            panel: panel.clone(),
            panel_box,
            css,
            look: std::cell::RefCell::new((look.clone(), *sizes, bar_edge)),
            open: Cell::new(false),
            queued: Cell::new(false),
            reported: Cell::new(0),
            on_event,
            count: Rc::default(),
        });

        let keys = EventControllerKey::new();
        {
            let ui = Rc::downgrade(&ui);
            keys.connect_key_pressed(move |_, key, _, _| {
                if key == gdk::Key::Escape
                    && let Some(ui) = ui.upgrade()
                {
                    ui.set_open(false);
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
        }
        panel.add_controller(keys);

        {
            let weak = Rc::downgrade(&ui);
            center.set_changed(Rc::new(move || {
                if let Some(ui) = weak.upgrade() {
                    ui.count.set(ui.center.with_store(|s| s.len()));
                    ui.queue();
                }
            }));
        }
        ui.redraw();
        ui
    }

    /// Takes a changed preset: look, sizes and where the first bar is.
    pub fn apply(self: &Rc<Self>, look: &LookConfig, sizes: &NotificationSizes, bar_edge: Edge) {
        *self.look.borrow_mut() = (look.clone(), *sizes, bar_edge);
        self.redraw();
    }

    pub fn count(&self) -> Rc<Cell<usize>> {
        Rc::clone(&self.count)
    }

    pub fn toggle(self: &Rc<Self>) {
        self.set_open(!self.open.get());
    }

    pub fn set_open(self: &Rc<Self>, open: bool) {
        if self.open.replace(open) != open {
            self.event(if open {
                "notifications:opened"
            } else {
                "notifications:closed"
            });
            self.queue();
        }
    }

    fn event(&self, what: &str) {
        if let Some(cb) = &self.on_event {
            cb(what);
        }
    }

    /// Draws once when the program is next idle, however many changes came. It also keeps a button from being
    /// taken away while its own click is being handled.
    fn queue(self: &Rc<Self>) {
        if self.queued.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(ui) = weak.upgrade() {
                ui.queued.set(false);
                ui.redraw();
            }
        });
    }

    fn redraw(&self) {
        let (look, set, edge) = self.look.borrow().clone();
        let screen = gdk::Display::default()
            .and_then(|d| d.monitors().item(0))
            .and_then(|m| m.downcast::<gdk::Monitor>().ok())
            .map(|m| m.geometry());
        let sizes = Sizes::new(&set, look.glass.radius, screen.map(|s| s.width()));
        self.css.load_from_string(&css(&look, &sizes));

        // in the corner the first bar leaves: bottom right by a bottom bar, else top right
        let bottom = matches!(edge, Edge::Bottom);
        for win in [&self.popups, &self.panel] {
            win.set_anchor(LayerEdge::Right, true);
            win.set_anchor(LayerEdge::Bottom, bottom);
            win.set_anchor(LayerEdge::Top, !bottom);
            for side in [LayerEdge::Right, LayerEdge::Bottom, LayerEdge::Top] {
                win.set_margin(side, 8);
            }
        }

        clear_children(&self.popup_list);
        clear_children(&self.panel_box);
        self.popup_list.set_spacing(sizes.spacing);

        // with "do not disturb" on they are only kept in the list
        let popups: Vec<Notification> = if self.open.get() || shell_services::system::quiet() {
            Vec::new()
        } else {
            self.center.with_store(|s| s.popups().cloned().collect())
        };
        for n in &popups {
            self.popup_list.append(&card(&self.center, n, &sizes, true));
        }
        if let Some(newest) = popups.first()
            && self.reported.replace(newest.id) != newest.id
        {
            self.event(&format!("notifications:popup:{}", newest.id));
        }
        // a layer window does not shrink by itself
        self.popups.set_default_size(1, 1);
        self.popups.set_visible(!popups.is_empty());

        if self.open.get() {
            let room = screen.map_or(600, |s| (s.height() - 160).max(200));
            self.fill_panel(&sizes, room);
        }
        self.panel.set_default_size(1, 1);
        self.panel.set_visible(self.open.get());
    }

    fn fill_panel(&self, sizes: &Sizes, room: i32) {
        let all: Vec<Notification> = self.center.with_store(|s| s.list().cloned().collect());
        let panel = GtkBox::new(Orientation::Vertical, sizes.spacing);
        panel.add_css_class("zohara-notify-card");

        let head = GtkBox::new(Orientation::Horizontal, sizes.spacing);
        head.append(&label("Notifications", "zohara-notify-summary", Some(1)));
        let clear = Button::with_label("Clear all");
        clear.set_sensitive(!all.is_empty());
        {
            let center = Rc::clone(&self.center);
            clear.connect_clicked(move |_| center.clear());
        }
        head.append(&clear);
        panel.append(&head);

        if !self.center.owns_name() {
            panel.append(&label(
                "Another program is showing the notifications.",
                "zohara-notify-app",
                None,
            ));
        }
        let list = GtkBox::new(Orientation::Vertical, sizes.spacing);
        if all.is_empty() {
            list.append(&label("No notifications", "zohara-notify-app", None));
        }
        for n in &all {
            list.append(&card(&self.center, n, sizes, false));
        }
        list.set_size_request(sizes.width, -1);
        let scroll = ScrolledWindow::new();
        scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
        scroll.set_propagate_natural_height(true);
        scroll.set_max_content_height(room);
        scroll.set_child(Some(&list));
        panel.append(&scroll);
        self.panel_box.append(&panel);
        // the window is given as little room as it will take, and a scrolling area would take almost none: it is as
        // tall as what it holds, up to the screen's room
        let (_, wanted, _, _) = list.measure(Orientation::Vertical, sizes.width);
        scroll.set_min_content_height(wanted.min(room));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unset_sizes_have_defaults_and_the_width_fits_the_screen() {
        let usual = Sizes::new(&NotificationSizes::default(), 0, Some(1280));
        assert_eq!(
            (usual.width, usual.icon, usual.text, usual.radius),
            (360, 40, 13, 12)
        );
        let set = NotificationSizes {
            width: Some(640),
            radius: Some(0),
            ..Default::default()
        };
        let narrow = Sizes::new(&set, 10, Some(480));
        assert_eq!((narrow.width, narrow.radius), (448, 0));
        assert_eq!(Sizes::new(&Default::default(), 10, None).radius, 10);
    }
}
