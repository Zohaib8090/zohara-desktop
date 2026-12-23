//! Shell bar parts: build GTK4 widgets from `shell_model::preset::PartSpec`.
//!
//! Each part is a plain GTK4 widget returned as `gtk4::Widget`, carrying the class `zohara-part-<kind>` so that its
//! text and padding can be set on their own. The caller appends it to the bar's content `Box`.

pub mod icons;
pub mod start_menu;
mod status;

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
    /// Opens or closes the list of notifications.
    pub on_notifications_click: Option<Rc<dyn Fn()>>,
    /// Opens or closes quick settings.
    pub on_quick_settings_click: Option<Rc<dyn Fn()>>,
    /// How many notifications are kept.
    pub notification_count: Option<Rc<Cell<usize>>>,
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
        PartSpec::Notifications { show_count } => build_notifications(*show_count, ctx),
        PartSpec::QuickSettings { .. } => status::build(status::Shown::all(), ctx),
        PartSpec::Volume { .. } => status::build(status::Shown::volume(), ctx),
        PartSpec::Network { .. } => status::build(status::Shown::network(), ctx),
        PartSpec::Battery { .. } => status::build(status::Shown::battery(), ctx),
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
    calendar_on_click(&label);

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

/// A click on the clock opens this month, a second one (or a click elsewhere) closes it.
fn calendar_on_click(label: &Label) {
    let calendar = gtk4::Calendar::new();
    let popover = gtk4::Popover::new();
    popover.add_css_class("zohara-calendar");
    popover.set_child(Some(&calendar));
    popover.set_parent(label);
    let click = gtk4::GestureClick::new();
    {
        let popover = popover.clone();
        click.connect_released(move |_, _, _, _| {
            if popover.is_visible() {
                popover.popdown();
                return;
            }
            // always today's month first, whatever was looked at before
            if let Ok(now) = glib::DateTime::now_local() {
                calendar.select_day(&now);
            }
            popover.popup();
        });
    }
    label.add_controller(click);
    // the popover is not the label's child to GTK, so it is let go of here
    label.connect_destroy(move |_| popover.unparent());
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

/// A title longer than this is cut; no bar shows more.
const MOST_TITLE: usize = 200;
/// How soon after reading the program list it is read again.
const RESCAN_AFTER: std::time::Duration = std::time::Duration::from_secs(3);

/// A window's title as one line of plain text: a program chooses it, and line breaks in it would make the bar grow.
fn one_line(title: &str) -> String {
    title
        .chars()
        .map(|c| {
            if c.is_control() || c == '\u{2028}' || c == '\u{2029}' {
                ' '
            } else {
                c
            }
        })
        .take(MOST_TITLE)
        .collect()
}

/// One window's button, kept as long as the window is there, so that a changing title does not take it from under the
/// pointer.
struct Task {
    id: String,
    shown: (String, String),
    button: gtk4::Button,
    content: GtkBox,
    name: Option<Label>,
}

/// The programs found, and when they were last looked for.
#[derive(Default)]
struct Known {
    apps: Vec<AppEntry>,
    missed: HashSet<String>,
    read: Option<std::time::Instant>,
}

impl Known {
    /// Reads the program list again for a program not seen in it, but not more than once in a while.
    fn look_for(&mut self, app_id: &str, ctx: &PartContext) {
        if icons::find(&self.apps, app_id).is_some() || self.missed.contains(app_id) {
            return;
        }
        if self.read.is_some_and(|at| at.elapsed() < RESCAN_AFTER) {
            return;
        }
        self.apps = ctx.list_apps();
        self.read = Some(std::time::Instant::now());
        if icons::find(&self.apps, app_id).is_none() {
            // names no program has do not pile up for ever
            if self.missed.len() >= 256 {
                self.missed.clear();
            }
            self.missed.insert(app_id.to_owned());
        }
    }
}

/// Live task list synced from `ctx.windows` (or `[Tasks]` placeholder if no adapter wired). With more windows than
/// the bar has room for, the list scrolls; it never pushes the rest of the bar off the screen.
fn build_task_list(ctx: &PartContext) -> Widget {
    let spacing = ctx.sizes.spacing.map_or(4, i32::from);
    let bx = GtkBox::new(ctx.direction(), spacing);
    bx.add_css_class("zohara-tasks");

    let Some(windows_ref) = ctx.windows.clone() else {
        let lbl = Label::new(Some("[Tasks]"));
        bx.append(&lbl);
        return bx.upcast();
    };

    let ctx = ctx.clone();
    let vertical = ctx.vertical;
    let tasks: RefCell<Vec<Task>> = RefCell::default();
    let known: RefCell<Known> = RefCell::default();
    let last: RefCell<Option<Vec<(String, String)>>> = RefCell::default();

    let sync_box = move |target: &GtkBox| {
        let current: Vec<WindowInfo> = windows_ref.borrow().clone();
        let sig: Vec<(String, String)> = current
            .iter()
            .map(|w| (w.id.0.clone(), w.title.clone()))
            .collect();
        if last.borrow().as_ref() == Some(&sig) {
            return;
        }
        *last.borrow_mut() = Some(sig);

        let size = ctx.icon("tasks", ICON);
        let mut tasks = tasks.borrow_mut();
        tasks.retain(|task| {
            let there = current.iter().any(|w| w.id.0 == task.id);
            if !there {
                target.remove(&task.button);
            }
            there
        });
        let mut before: Option<gtk4::Button> = None;
        for w in &current {
            let app_id = w.app_id.as_ref().map_or("", |a| a.0.as_str());
            let title = one_line(match (w.title.as_str(), app_id) {
                ("", "") => "window",
                ("", id) => id,
                (title, _) => title,
            });
            let at = match tasks.iter().position(|t| t.id == w.id.0) {
                Some(at) => at,
                None => {
                    let content = GtkBox::new(Orientation::Horizontal, 6);
                    // a side bar has room for the picture only
                    let name = (!vertical).then(|| {
                        let name = Label::new(None);
                        name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                        name.set_single_line_mode(true);
                        name.set_max_width_chars(24);
                        name
                    });
                    let button = gtk4::Button::new();
                    button.set_child(Some(&content));
                    button.add_css_class("zohara-task-btn");
                    if let Some(ref click_cb) = ctx.on_window_click {
                        let cb = Rc::clone(click_cb);
                        let wid = w.id.clone();
                        button.connect_clicked(move |_| cb(wid.clone()));
                    }
                    target.append(&button);
                    tasks.push(Task {
                        id: w.id.0.clone(),
                        shown: (String::new(), String::new()),
                        button,
                        content,
                        name,
                    });
                    tasks.len() - 1
                }
            };
            let task = &mut tasks[at];
            known.borrow_mut().look_for(app_id, &ctx);
            let icon = icons::find(&known.borrow().apps, app_id).and_then(|a| a.icon.clone());
            let picture = format!("{app_id}\n{}", icon.as_deref().unwrap_or_default());
            if task.shown.1 != picture {
                while let Some(child) = task.content.first_child() {
                    task.content.remove(&child);
                }
                task.content
                    .append(&icons::image(icon.as_deref(), app_id, size));
                if let Some(name) = &task.name {
                    task.content.append(name);
                }
                task.shown.1 = picture;
            }
            if task.shown.0 != title {
                if let Some(name) = &task.name {
                    name.set_text(&title);
                }
                task.button.set_tooltip_text(Some(&title));
                task.shown.0 = title;
                if let Some(ref emit) = ctx.on_event {
                    emit(&format!("window:{}", w.title));
                }
            }
            // the buttons stand in the windows' order
            target.reorder_child_after(&task.button, before.as_ref());
            before = Some(task.button.clone());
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

    let scroll = gtk4::ScrolledWindow::new();
    // as long as its buttons where there is room, shorter and scrolling where there is not
    let (along, never) = (gtk4::PolicyType::External, gtk4::PolicyType::Never);
    if vertical {
        scroll.set_policy(never, along);
        scroll.set_propagate_natural_height(true);
    } else {
        scroll.set_policy(along, never);
        scroll.set_propagate_natural_width(true);
    }
    scroll.set_child(Some(&bx));
    scroll.upcast()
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

/// The button that opens the list of notifications, with how many are in it.
fn build_notifications(show_count: bool, ctx: &PartContext) -> Widget {
    let content = GtkBox::new(ctx.direction(), 4);
    let name = "preferences-system-notifications-symbolic";
    let themed = gtk4::gdk::Display::default()
        .is_some_and(|d| gtk4::IconTheme::for_display(&d).has_icon(name));
    if themed {
        let icon = gtk4::Image::from_icon_name(name);
        icon.set_pixel_size(ctx.icon("notifications", ICON));
        content.append(&icon);
    } else {
        content.append(&Label::new(Some("🔔")));
    }
    let number = Label::new(None);
    number.set_visible(false);
    content.append(&number);

    let button = gtk4::Button::new();
    button.add_css_class("zohara-notifications");
    button.set_tooltip_text(Some("Notifications"));
    button.set_child(Some(&content));
    if let Some(click) = ctx.on_notifications_click.clone() {
        button.connect_clicked(move |_| click());
    }
    if show_count && let Some(count) = ctx.notification_count.clone() {
        let show = move |label: &Label| {
            let n = count.get();
            if n > 0 && label.text() != n.to_string() {
                label.set_text(&n.to_string());
            }
            label.set_visible(n > 0);
        };
        show(&number);
        let weak = number.downgrade();
        glib::timeout_add_local(std::time::Duration::from_millis(300), move || {
            let Some(label) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            show(&label);
            glib::ControlFlow::Continue
        });
    }
    button.upcast()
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
    fn a_title_is_one_short_line() {
        assert_eq!(super::one_line("a\nb\tc\u{2028}d"), "a b c d");
        assert_eq!(
            super::one_line(&"x\n".repeat(5000)).chars().count(),
            super::MOST_TITLE
        );
    }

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
