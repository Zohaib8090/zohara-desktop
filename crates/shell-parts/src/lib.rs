//! Shell bar parts: build GTK4 widgets from `shell_model::preset::PartSpec`.
//!
//! Each part is a plain GTK4 widget returned as `gtk4::Widget`, carrying the class `zohara-part-<kind>` so that its
//! text and padding can be set on their own. The caller appends it to the bar's content `Box`.

pub mod icons;
pub mod start_menu;

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Label, Orientation, Widget};
use shell_adapter::{AppEntry, AppsService};
use shell_model::preset::PartSpec;
use shell_model::{WindowId, WindowInfo};
use ui_sizes::BarSizes;

pub use start_menu::{PartEventCallback, StartMenuHandle, build_start_menu};

/// Optional event callback (same type as `SurfaceEventCallback` in shell-surface).
type PartOnEvent = Option<Rc<dyn Fn(&str)>>;

/// Context passed when building bar parts (callbacks, live window list, test-mode overrides).
#[derive(Clone, Default)]
pub struct PartContext {
    pub on_launcher_click: Option<Rc<dyn Fn()>>,
    pub on_event: PartOnEvent,
    pub windows: Option<Rc<RefCell<Vec<WindowInfo>>>>,
    pub on_window_click: Option<Rc<dyn Fn(WindowId)>>,
    pub fixed_clock: Option<String>,
    /// Where program names and icons come from.
    pub apps: Option<Rc<dyn AppsService>>,
    /// The sizes set for the bar the part is on.
    pub sizes: BarSizes,
    /// On a bar at the left or right side.
    pub vertical: bool,
    /// The room across the bar, in points; icons are never larger, so the bar keeps its thickness. 0 = unknown.
    pub room: i32,
}

/// A task or dock icon when no size is set.
const ICON: i32 = 20;

impl PartContext {
    fn icon(&self, kind: &str, usual: i32) -> i32 {
        let own = self.sizes.of(kind);
        let wanted = own.icon.map_or(usual, i32::from);
        if self.room > 0 {
            // a part's padding takes from the same room
            let padding = own.padding.map_or(0, i32::from);
            wanted.min((self.room - 2 * padding).max(8))
        } else {
            wanted
        }
    }

    fn list_apps(&self) -> Vec<AppEntry> {
        self.apps
            .as_ref()
            .map(|a| a.list_apps())
            .unwrap_or_default()
    }

    fn direction(&self) -> Orientation {
        if self.vertical {
            Orientation::Vertical
        } else {
            Orientation::Horizontal
        }
    }
}

/// Build a GTK4 widget for `spec`.
pub fn build_part(spec: &PartSpec) -> Widget {
    build_part_with_context(spec, &PartContext::default())
}

/// Build a GTK4 widget for `spec`, wiring interactive callbacks such as `LauncherButton`.
pub fn build_part_with_actions(
    spec: &PartSpec,
    on_launcher_click: Option<&Rc<dyn Fn()>>,
) -> Widget {
    build_part_full(spec, on_launcher_click, None)
}

/// Build a GTK4 widget for `spec` with launcher callback and optional event emitter.
pub fn build_part_full(
    spec: &PartSpec,
    on_launcher_click: Option<&Rc<dyn Fn()>>,
    on_event: PartOnEvent,
) -> Widget {
    let ctx = PartContext {
        on_launcher_click: on_launcher_click.cloned(),
        on_event,
        ..Default::default()
    };
    build_part_with_context(spec, &ctx)
}

/// Build a GTK4 widget for `spec` using a full `PartContext`.
pub fn build_part_with_context(spec: &PartSpec, ctx: &PartContext) -> Widget {
    let widget = match spec {
        PartSpec::Clock { use_24h, .. } => {
            build_clock(*use_24h, ctx.fixed_clock.as_deref(), ctx.vertical)
        }
        PartSpec::LauncherButton { icon } => build_launcher_button(icon.as_deref(), ctx),
        PartSpec::Tasks { .. } => build_task_list(ctx),
        PartSpec::Spacer { flex } => build_spacer(*flex, ctx.vertical),
        PartSpec::Separator => build_separator(ctx.vertical),
        PartSpec::Tray { .. } => build_tray_placeholder(ctx),
        PartSpec::Island { .. } => build_island(ctx),
        PartSpec::Dock { apps, .. } => build_dock(apps, ctx),
        // All other parts get a compact placeholder so the bar stays usable.
        _ => build_generic_placeholder(part_type_name(spec), ctx.vertical),
    };
    widget.add_css_class(&format!("zohara-part-{}", spec.kind()));
    widget
}

/// The name of a part's kind, as the TOML `type` tag writes it. Used for the parts dump, style classes and sizes.
pub fn part_type_name(spec: &PartSpec) -> &'static str {
    spec.kind()
}

// ---------------------------------------------------------------------------
// Concrete part constructors
// ---------------------------------------------------------------------------

fn now_epoch_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

/// Run a short 60 Hz animation burst (~320 ms = ~20 frames) emitting `frame:<tag>:<ms>`.
/// Keeps idle wakeups near zero when no animation is active.
fn trigger_animation_burst(widget: &impl IsA<Widget>, tag: &'static str, on_event: &PartOnEvent) {
    let Some(cb) = on_event.clone() else {
        return;
    };
    let weak = widget.upcast_ref::<Widget>().downgrade();
    let remaining = Rc::new(Cell::new(20u32));
    glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
        if weak.upgrade().is_none() || remaining.get() == 0 {
            return glib::ControlFlow::Break;
        }
        remaining.set(remaining.get() - 1);
        cb(&format!("frame:{tag}:{}", now_epoch_ms()));
        glib::ControlFlow::Continue
    });
}

/// Clock: label showing current time (or fixed test string in `--test-mode`).
fn build_clock(use_24h: bool, fixed: Option<&str>, vertical: bool) -> Widget {
    let label = Label::new(None);
    label.add_css_class("zohara-clock");
    label.set_justify(gtk4::Justification::Center);

    if let Some(fixed_text) = fixed {
        label.set_text(fixed_text);
        return label.upcast();
    }

    // a side bar is narrow: hours over minutes
    let fmt = match (vertical, use_24h) {
        (true, true) => "%H\n%M",
        (true, false) => "%I\n%M",
        (false, true) => "%H:%M:%S",
        (false, false) => "%I:%M %p",
    };

    // Set initial text immediately.
    let now = glib::DateTime::now_local()
        .unwrap_or_else(|_| glib::DateTime::from_unix_local(0).expect("epoch is valid"));
    if let Ok(text) = now.format(fmt) {
        label.set_text(&text);
    }

    // Tick every second.
    let label_weak = label.downgrade();
    glib::timeout_add_local(std::time::Duration::from_secs(1), move || {
        let Some(lbl) = label_weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        let now = glib::DateTime::now_local()
            .unwrap_or_else(|_| glib::DateTime::from_unix_local(0).expect("epoch is valid"));
        if let Ok(text) = now.format(fmt) {
            lbl.set_text(&text);
        }
        glib::ControlFlow::Continue
    });

    label.upcast()
}

/// Launcher button: a button that toggles the Start menu. Shows the preset's icon, else a grid sign.
fn build_launcher_button(icon: Option<&str>, ctx: &PartContext) -> Widget {
    let btn = gtk4::Button::new();
    match icon {
        Some(name) if icons::known(name) => {
            btn.set_child(Some(&icons::image(
                Some(name),
                name,
                ctx.icon("launcher-button", ICON),
            )));
        }
        // a sign made of text: its size follows the icon size through the bar's style
        _ => btn.set_label("⊞"),
    }
    btn.add_css_class("zohara-launcher-btn");
    if let Some(cb) = ctx.on_launcher_click.clone() {
        btn.connect_clicked(move |_| cb());
    }
    btn.upcast()
}

/// Live task list synced from `ctx.windows` (or `[Tasks]` placeholder if no adapter wired).
fn build_task_list(ctx: &PartContext) -> Widget {
    let spacing = ctx.sizes.spacing.map_or(4, i32::from);
    let bx = GtkBox::new(ctx.direction(), spacing);
    bx.add_css_class("zohara-tasks");

    let Some(windows_ref) = ctx.windows.clone() else {
        let lbl = Label::new(Some("[Tasks]"));
        bx.append(&lbl);
        return bx.upcast();
    };

    type WindowSig = Rc<RefCell<Option<Vec<(String, String)>>>>;
    let last_sig: WindowSig = Rc::new(RefCell::new(None));
    let ctx = ctx.clone();

    // the program list is read again only for a window of a program not seen in it before
    let known: RefCell<(Vec<AppEntry>, HashSet<String>)> = RefCell::default();

    let sync_box = move |target: &GtkBox| {
        let current: Vec<WindowInfo> = windows_ref.borrow().clone();
        let sig: Vec<(String, String)> = current
            .iter()
            .map(|w| (w.id.0.clone(), w.title.clone()))
            .collect();
        if last_sig.borrow().as_ref() == Some(&sig) {
            return;
        }
        *last_sig.borrow_mut() = Some(sig);

        while let Some(child) = target.first_child() {
            target.remove(&child);
        }
        let size = ctx.icon("tasks", ICON);
        for w in &current {
            let app_id = w.app_id.as_ref().map_or("", |a| a.0.as_str());
            {
                let mut known = known.borrow_mut();
                if icons::find(&known.0, app_id).is_none() && known.1.insert(app_id.to_owned()) {
                    known.0 = ctx.list_apps();
                }
            }
            let known = known.borrow();
            let title = match (w.title.as_str(), app_id) {
                ("", "") => "window",
                ("", id) => id,
                (title, _) => title,
            };
            let content = GtkBox::new(Orientation::Horizontal, 6);
            let found = icons::find(&known.0, app_id);
            content.append(&icons::image(
                found.and_then(|a| a.icon.as_deref()),
                app_id,
                size,
            ));
            // a side bar has room for the picture only
            if !ctx.vertical {
                let name = Label::new(Some(title));
                name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                name.set_max_width_chars(24);
                content.append(&name);
            }
            let btn = gtk4::Button::new();
            btn.set_child(Some(&content));
            btn.set_tooltip_text(Some(title));
            btn.add_css_class("zohara-task-btn");
            if let Some(ref click_cb) = ctx.on_window_click {
                let cb = Rc::clone(click_cb);
                let wid = w.id.clone();
                btn.connect_clicked(move |_| cb(wid.clone()));
            }
            target.append(&btn);
            if let Some(ref emit) = ctx.on_event {
                emit(&format!("window:{}", w.title));
            }
        }
    };

    sync_box(&bx);

    let bx_weak = bx.downgrade();
    glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
        let Some(target) = bx_weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        sync_box(&target);
        glib::ControlFlow::Continue
    });

    bx.upcast()
}

/// Flexible or fixed spacer, along the bar.
fn build_spacer(flex: bool, vertical: bool) -> Widget {
    let spacer = gtk4::Separator::new(Orientation::Horizontal);
    spacer.add_css_class("zohara-spacer");
    spacer.set_opacity(0.0); // invisible
    if flex {
        spacer.set_hexpand(!vertical);
        spacer.set_vexpand(vertical);
    }
    spacer.upcast()
}

/// Visual separator (thin rule) across the bar.
fn build_separator(vertical: bool) -> Widget {
    let across = if vertical {
        Orientation::Horizontal
    } else {
        Orientation::Vertical
    };
    let sep = gtk4::Separator::new(across);
    sep.add_css_class("zohara-separator");
    sep.upcast()
}

/// Tray placeholder: labelled box; real tray service wired in A8+.
fn build_tray_placeholder(ctx: &PartContext) -> Widget {
    let bx = GtkBox::new(ctx.direction(), 4);
    bx.add_css_class("zohara-tray");
    bx.append(&build_generic_placeholder("Tray", ctx.vertical));
    bx.upcast()
}

/// Dynamic island prototype (S6): pill-shaped widget with popup and 1 Hz idle heartbeat + 60 Hz animation burst.
fn build_island(ctx: &PartContext) -> Widget {
    let on_event = ctx.on_event.clone();
    let container = GtkBox::new(Orientation::Horizontal, 4);
    container.add_css_class("zohara-island");
    if !ctx.vertical {
        container.set_width_request(80);
        container.set_height_request(if ctx.room > 0 { 28.min(ctx.room) } else { 28 });
    }

    let label = Label::new(Some(if ctx.vertical { "●" } else { "● Island" }));
    label.add_css_class("zohara-island-label");
    container.append(&label);

    let popover = gtk4::Popover::new();
    let pop_lbl = Label::new(Some("Island\n(prototype)"));
    popover.set_child(Some(&pop_lbl));
    popover.set_parent(&container);

    {
        let pop_unparent = popover.clone();
        container.connect_destroy(move |_| {
            pop_unparent.unparent();
        });
    }

    {
        let cb = on_event.clone();
        // weakly: the popover must not keep its own parent alive
        let c_ref = container.downgrade();
        popover.connect_show(move |_| {
            if let Some(ref emit) = cb {
                emit("island:popup-opened");
            }
            if let Some(c) = c_ref.upgrade() {
                trigger_animation_burst(&c, "island", &cb);
            }
        });
    }
    {
        let cb = on_event.clone();
        popover.connect_closed(move |_| {
            if let Some(ref emit) = cb {
                emit("island:popup-closed");
            }
        });
    }

    let pop = popover.downgrade();
    let gesture = gtk4::GestureClick::new();
    gesture.connect_pressed(move |_, _, _, _| {
        if let Some(p) = pop.upgrade() {
            p.popup();
        }
    });
    container.add_controller(gesture);

    // 1 Hz idle heartbeat (keeps idle wakeups <= 1/s per widget).
    let container_weak = container.downgrade();
    glib::timeout_add_local(std::time::Duration::from_secs(1), move || {
        if container_weak.upgrade().is_none() {
            return glib::ControlFlow::Break;
        }
        if let Some(ref cb) = on_event {
            cb(&format!("idle:island:{}", now_epoch_ms()));
        }
        glib::ControlFlow::Continue
    });

    container.upcast()
}

/// macOS-style dock prototype (S6): a row of program icons with popups and 1 Hz idle heartbeat.
fn build_dock(wanted: &[String], ctx: &PartContext) -> Widget {
    let on_event = ctx.on_event.clone();
    let container = GtkBox::new(ctx.direction(), ctx.sizes.spacing.map_or(6, i32::from));
    container.add_css_class("zohara-dock");

    let apps = ctx.list_apps();
    let size = ctx.icon("dock", 24);
    let slot_count = wanted.len().clamp(3, 8);
    for i in 0..slot_count {
        let btn = gtk4::Button::new();
        btn.add_css_class("zohara-dock-icon");
        match wanted.get(i) {
            Some(id) => {
                let found = icons::find(&apps, id);
                btn.set_child(Some(&icons::image(
                    found.and_then(|a| a.icon.as_deref()),
                    id,
                    size,
                )));
                btn.set_tooltip_text(Some(found.map_or(id.as_str(), |a| a.name.as_str())));
            }
            // an empty slot of the prototype
            None => btn.set_child(Some(&icons::image(None, "", size))),
        }

        let popover = gtk4::Popover::new();
        let pop_lbl = Label::new(Some("Dock icon\n(prototype)"));
        popover.set_child(Some(&pop_lbl));
        popover.set_parent(&btn);

        {
            let pop_unparent = popover.clone();
            btn.connect_destroy(move |_| {
                pop_unparent.unparent();
            });
        }

        {
            let cb = on_event.clone();
            let b_ref = btn.downgrade();
            popover.connect_show(move |_| {
                if let Some(ref emit) = cb {
                    emit("dock:popup-opened");
                }
                if let Some(b) = b_ref.upgrade() {
                    trigger_animation_burst(&b, "dock", &cb);
                }
            });
        }
        {
            let cb = on_event.clone();
            popover.connect_closed(move |_| {
                if let Some(ref emit) = cb {
                    emit("dock:popup-closed");
                }
            });
        }

        let pop = popover.downgrade();
        btn.connect_clicked(move |_| {
            if let Some(p) = pop.upgrade() {
                p.popup();
            }
        });

        container.append(&btn);
    }

    // 1 Hz idle heartbeat (keeps idle wakeups <= 1/s per widget).
    let container_weak = container.downgrade();
    glib::timeout_add_local(std::time::Duration::from_secs(1), move || {
        if container_weak.upgrade().is_none() {
            return glib::ControlFlow::Break;
        }
        if let Some(ref cb) = on_event {
            cb(&format!("idle:dock:{}", now_epoch_ms()));
        }
        glib::ControlFlow::Continue
    });

    container.upcast()
}

/// Fallback placeholder for parts not yet implemented.
fn build_generic_placeholder(name: &str, vertical: bool) -> Widget {
    let lbl = Label::new(Some(&format!("[{name}]")));
    lbl.add_css_class("zohara-placeholder");
    if vertical {
        lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        lbl.set_max_width_chars(3);
    }
    lbl.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;
    use shell_model::preset::PartSpec;

    #[test]
    fn part_type_names_are_stable() {
        assert_eq!(
            part_type_name(&PartSpec::Clock {
                show_date: true,
                use_24h: true
            }),
            "clock"
        );
        assert_eq!(part_type_name(&PartSpec::Spacer { flex: true }), "spacer");
        assert_eq!(
            part_type_name(&PartSpec::LauncherButton { icon: None }),
            "launcher-button"
        );
        assert_eq!(
            part_type_name(&PartSpec::Tray { max_visible: None }),
            "tray"
        );
        assert_eq!(part_type_name(&PartSpec::Separator), "separator");
        assert_eq!(
            part_type_name(&PartSpec::Island {
                expand_on_hover: true
            }),
            "island"
        );
        assert_eq!(
            part_type_name(&PartSpec::Dock {
                apps: vec![],
                magnify: true
            }),
            "dock"
        );
        assert_eq!(
            part_type_name(&PartSpec::Search { placeholder: None }),
            "search"
        );
        assert_eq!(
            part_type_name(&PartSpec::DockFolder {
                name: "Tools".into(),
                apps: vec![]
            }),
            "dock-folder"
        );
        assert_eq!(
            part_type_name(&PartSpec::Weather {
                unit: shell_model::preset::WeatherUnit::Celsius
            }),
            "weather"
        );
        assert_eq!(
            part_type_name(&PartSpec::SystemMonitor {
                show_cpu: true,
                show_memory: true
            }),
            "system-monitor"
        );
    }
}
