//! Shell bar parts: build GTK4 widgets from `shell_model::preset::PartSpec`.
//!
//! Each part is a plain GTK4 widget returned as `gtk4::Widget`, carrying the class `zohara-part-<kind>` so that its
//! text and padding can be set on their own. The caller appends it to the bar's content `Box`.

mod double_click;
pub mod bluez_bus;
pub mod choices;
pub mod icons;
mod keyboard_layout;
pub mod launch;
pub mod launcher_bus;
mod more_parts;
pub mod motion;
pub mod start_menu;
mod status;
pub use status::volume_wheel;
mod task_mark;
mod task_menu;
mod task_plan;
pub mod text_size;
mod tray;
mod tray_bus;
mod thumbs;
pub mod guard;
pub mod nm_bus;
pub mod polkit_bus;
pub mod thumbs_bus;
pub mod udisks_bus;
mod drives;
pub mod recording;
pub mod sharing;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Image, Label, Orientation, Overlay, Spinner, Widget};
use shell_adapter::{AppEntry, AppsService};
use shell_model::choices::{ActiveClick, BarWheel, TaskLabels};
use shell_model::preset::{Edge, PartSpec};
use shell_model::marks::{TaskMarks, attention_for, badge_for, drop_elsewhere};
use shell_model::taskbar::{self, Click};
use shell_model::{AppId, SurfaceRect, WindowId, WindowInfo, WorkspaceId, WorkspaceInfo};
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
    /// The marks on the task buttons (badges, progress, attention), as the launcher and the compositor report them.
    pub marks: Option<Rc<RefCell<TaskMarks>>>,
    /// The virtual desktops, as they are now, and what a click on one does.
    pub workspaces: Option<Rc<RefCell<Vec<WorkspaceInfo>>>>,
    pub on_workspace_click: Option<Rc<dyn Fn(WorkspaceId)>>,
    pub on_window_click: Option<Rc<dyn Fn(WindowId)>>,
    /// Minimises a window: a click on the button of the window in use. `None`: such a click shows it again.
    pub on_window_minimise: Option<Rc<dyn Fn(WindowId)>>,
    /// Pins (`true`) or unpins a program on the taskbar, by its `.desktop` name. `None`: the menus have no such item.
    pub on_pin: Option<Rc<dyn Fn(&str, bool)>>,
    /// What was pinned and unpinned since the bar's own list of pins was read.
    pub pin_changes: Option<Rc<RefCell<Vec<(String, bool)>>>>,
    /// Closes a window from its group's list in the task list.
    pub on_window_close: Option<Rc<dyn Fn(WindowId)>>,
    /// Told where a window's button is, when that changes: in points from the corner of the bar's window.
    pub on_window_button: Option<Rc<dyn Fn(WindowId, SurfaceRect)>>,
    pub fixed_clock: Option<String>,
    /// Where program names and icons come from.
    pub apps: Option<Rc<dyn AppsService>>,
    /// The sizes set for the bar the part is on.
    pub sizes: BarSizes,
    /// On a bar at the left or right side.
    pub vertical: bool,
    /// The screen edge the bar sits on: where the running pill of a task button stands. None: the bottom.
    pub edge: Option<Edge>,
    /// Opens or closes the list of notifications.
    pub on_notifications_click: Option<Rc<dyn Fn()>>,
    /// Opens or closes quick settings.
    pub on_quick_settings_click: Option<Rc<dyn Fn()>>,
    /// Opens or closes the clock's card (the month and the focus timer).
    pub on_clock_click: Option<Rc<dyn Fn()>>,
    /// How many notifications are kept.
    pub notification_count: Option<Rc<Cell<usize>>>,
    /// The room across the bar, in points; icons are never larger, so the bar keeps its thickness. 0 = unknown.
    pub room: i32,
    /// The pictures of the windows for the cards on the task buttons (`None`: no cards).
    pub thumbs: Option<Rc<thumbs_bus::ThumbBus>>,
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
        PartSpec::Clock { use_24h, zones, .. } => build_clock(
            *use_24h,
            zones,
            ctx.fixed_clock.as_deref(),
            ctx.vertical,
            ctx.on_clock_click.clone(),
        ),
        PartSpec::LauncherButton { icon } => build_launcher_button(icon.as_deref(), ctx),
        PartSpec::Tasks { group, pinned, thumbnails } => build_task_list(ctx, *group, pinned, *thumbnails),
        PartSpec::Workspaces { .. } => build_workspaces(ctx),
        PartSpec::ShowDesktop => build_show_desktop(ctx),
        PartSpec::KeyboardLayout => keyboard_layout::build(ctx),
        PartSpec::Spacer { flex } => build_spacer(*flex, ctx.vertical),
        PartSpec::Separator => build_separator(ctx.vertical),
        PartSpec::Tray { max_visible, hidden, spacing, hover } => {
            tray::build(*max_visible, hidden, *spacing, *hover, ctx)
        }
        PartSpec::Island { .. } => build_island(ctx),
        PartSpec::Notifications { show_count } => build_notifications(*show_count, ctx),
        PartSpec::Drives => drives::build(ctx),
        PartSpec::ScreenShare => sharing::build(ctx),
        PartSpec::Recording => recording::build(ctx),
        PartSpec::TaskView => build_task_view(ctx),
        PartSpec::QuickSettings { .. } => status::build(status::Shown::all(), ctx),
        PartSpec::Volume { .. } => status::build(status::Shown::volume(), ctx),
        PartSpec::Network { .. } => status::build(status::Shown::network(), ctx),
        PartSpec::Battery { .. } => status::build(status::Shown::battery(), ctx),
        PartSpec::Dock { apps, .. } => build_dock(apps, ctx),
        PartSpec::WindowTitle { max_chars } => more_parts::window_title(*max_chars, ctx),
        PartSpec::Search { placeholder } => more_parts::search(placeholder.as_deref(), ctx),
        PartSpec::Media { .. } => more_parts::now_playing(ctx),
        PartSpec::Calendar { show_week_numbers } => more_parts::date(*show_week_numbers, ctx),
        PartSpec::SystemMonitor { show_cpu, show_memory } => more_parts::system_monitor(*show_cpu, *show_memory, ctx),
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
fn build_clock(
    use_24h: bool,
    zones: &[String],
    fixed: Option<&str>,
    vertical: bool,
    on_click: Option<Rc<dyn Fn()>>,
) -> Widget {
    let label = Label::new(None);
    label.add_css_class("zohara-clock");
    label.set_justify(gtk4::Justification::Center);
    // digits of one width: otherwise everything beside the clock moves a little every second
    let even = gtk4::pango::AttrList::new();
    even.insert(gtk4::pango::AttrFontFeatures::new("tnum=1"));
    label.set_attributes(Some(&even));
    if let Some(click) = on_click {
        let gesture = gtk4::GestureClick::new();
        gesture.connect_released(move |_, _, _, _| click());
        label.add_controller(gesture);
    }
    label.set_tooltip_text(Some(&clock_tip(zones, use_24h)));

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
    // the person's own words for it win; what the clock library cannot read leaves the clock as it was
    let text_now = move |now: &glib::DateTime| {
        let own = choices::get().clock.whole(fmt).filter(|_| !vertical);
        own.and_then(|own| now.format(&own).ok()).filter(|t| !t.trim().is_empty()).or_else(|| now.format(fmt).ok())
    };

    // Set initial text immediately.
    let now = glib::DateTime::now_local()
        .unwrap_or_else(|_| glib::DateTime::from_unix_local(0).expect("epoch is valid"));
    if let Some(text) = text_now(&now) {
        label.set_text(&clock_text(&text, vertical));
    }

    // Tick every second; the tooltip follows the date at midnight.
    let label_weak = label.downgrade();
    let zones = zones.to_vec();
    glib::timeout_add_local(std::time::Duration::from_secs(1), move || {
        let Some(lbl) = label_weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        let now = glib::DateTime::now_local()
            .unwrap_or_else(|_| glib::DateTime::from_unix_local(0).expect("epoch is valid"));
        if let Some(text) = text_now(&now) {
            lbl.set_text(&clock_text(&text, vertical));
        }
        let tip = clock_tip(&zones, use_24h);
        if lbl.tooltip_text().as_deref() != Some(tip.as_str()) {
            lbl.set_tooltip_text(Some(&tip));
        }
        glib::ControlFlow::Continue
    });

    label.upcast()
}

/// How many extra time zones the tooltip shows.
const MOST_ZONES: usize = 8;

/// The clock's tooltip: the full date, then the time in each extra zone the preset names.
fn clock_tip(zones: &[String], use_24h: bool) -> String {
    let now = glib::DateTime::now_local().ok();
    let mut lines = Vec::new();
    if let Some(date) = now.as_ref().and_then(|n| n.format("%A, %-e %B %Y").ok()) {
        lines.push(date.to_string());
    }
    // a preset from elsewhere may name thousands, and each is a file looked at every second
    lines.extend(
        zones
            .iter()
            .take(MOST_ZONES)
            .filter_map(|name| zone_line(name, use_24h)),
    );
    lines.join("\n")
}

/// `Name: 14:05` for a zone that exists; `None` for a name that is not a zone file (no paths, no `..`).
fn zone_line(name: &str, use_24h: bool) -> Option<String> {
    // a leading slash would leave the zone directory altogether
    let plain = !name.is_empty()
        && !name.starts_with('/')
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '+'));
    if !plain
        || !std::path::Path::new("/usr/share/zoneinfo")
            .join(name)
            .is_file()
    {
        return None;
    }
    // an unknown name would fall back to UTC, so the zone must say it is the one asked for
    let zone = glib::TimeZone::new(Some(name));
    if zone.identifier().as_str() != name {
        return None;
    }
    let fmt = if use_24h { "%H:%M" } else { "%I:%M %p" };
    let time = glib::DateTime::now(&zone).ok()?.format(fmt).ok()?;
    Some(format!("{name}: {time}"))
}

/// The clock's text: the time, and the minutes left of a focus run beside it (under it, shorter, on a side bar).
fn clock_text(time: &str, vertical: bool) -> String {
    match shell_services::focus::seconds_left() {
        Some(left) if vertical => format!("{time}\n{}m", left.div_ceil(60)),
        Some(left) => format!("{time}  {}", shell_model::focus::minutes_text(left)),
        None => time.to_string(),
    }
}

/// The Zohara mark, `size` points square: four rounded tiles stood on a corner, one of them teal. The other three take
/// the colour of the bar's text, so that it is read on a light bar as on a dark one.
fn zohara_mark(size: i32) -> gtk4::DrawingArea {
    let area = gtk4::DrawingArea::new();
    area.add_css_class("zohara-mark");
    area.set_content_width(size);
    area.set_content_height(size);
    area.set_halign(gtk4::Align::Center);
    area.set_valign(gtk4::Align::Center);
    area.set_draw_func(|area, cr, width, height| {
        // the tiles reach 243 units from corner to corner once turned
        let by = f64::from(width.min(height)) / 250.0;
        cr.translate(f64::from(width) / 2.0, f64::from(height) / 2.0);
        cr.scale(by, by);
        cr.rotate(std::f64::consts::FRAC_PI_4);
        let ink = area.color();
        let (r, g, b) = (f64::from(ink.red()), f64::from(ink.green()), f64::from(ink.blue()));
        let tiles = [(-86.0, -86.0, 1.0), (8.0, -86.0, 0.55), (-86.0, 8.0, 0.55), (8.0, 8.0, 0.0)];
        for (x, y, alpha) in tiles {
            rounded_square(cr, x, y, 78.0, 14.0);
            if alpha > 0.0 {
                cr.set_source_rgba(r, g, b, alpha);
            } else {
                cr.set_source_rgb(95.0 / 255.0, 212.0 / 255.0, 212.0 / 255.0);
            }
            let _ = cr.fill();
        }
    });
    area
}

fn rounded_square(cr: &gtk4::cairo::Context, x: f64, y: f64, side: f64, radius: f64) {
    use std::f64::consts::{FRAC_PI_2, PI};
    cr.new_sub_path();
    cr.arc(x + side - radius, y + radius, radius, -FRAC_PI_2, 0.0);
    cr.arc(x + side - radius, y + side - radius, radius, 0.0, FRAC_PI_2);
    cr.arc(x + radius, y + side - radius, radius, FRAC_PI_2, PI);
    cr.arc(x + radius, y + radius, radius, PI, PI + FRAC_PI_2);
    cr.close_path();
}

/// Launcher button: a button that toggles the Start menu. Shows the preset's icon, else the Zohara mark.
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
        _ => btn.set_child(Some(&zohara_mark(ctx.icon("launcher-button", ICON)))),
    }
    btn.add_css_class("zohara-launcher-btn");
    if let Some(cb) = ctx.on_launcher_click.clone() {
        btn.connect_clicked(move |_| cb());
    }
    // a right click opens the Super+X menu
    if let Some(emit) = ctx.on_event.clone() {
        let right = gtk4::GestureClick::new();
        right.set_button(3);
        right.connect_pressed(move |gesture, _, _, _| {
            gesture.set_state(gtk4::EventSequenceState::Claimed);
            emit("power-menu:open");
        });
        btn.add_controller(right);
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
    /// first, so that the menu is let go of before the button (see `task_menu::Menu`)
    _menu: task_menu::Menu,
    /// the card of the program's windows, let go of before the button
    _card: Option<thumbs::Card>,
    id: String,
    shown: (String, String),
    button: gtk4::Button,
    content: GtkBox,
    mark: task_mark::Mark,
    name: Option<Label>,
    /// the program, for the button's menu (which the menu holds too)
    app: Rc<RefCell<String>>,
}

/// The button of a program whose windows share one button: its icon and a count, and a list of its windows.
struct Group {
    /// first, so that the menu is let go of before the button (see `task_menu::Menu`)
    _menu: task_menu::Menu,
    /// the card of the program's windows, let go of before the button
    _card: Option<thumbs::Card>,
    button: gtk4::Button,
    content: GtkBox,
    mark: task_mark::Mark,
    list: GtkBox,
    popover: gtk4::Popover,
    /// the windows (id and title) the list was made for
    shown: Vec<(String, String)>,
    /// each row's title, so that a changing title is written into the row and does not remake it
    titles: Vec<Label>,
    /// the program and its windows, for the button's menu
    app: Rc<RefCell<String>>,
    windows: Rc<RefCell<Vec<WindowId>>>,
}

impl Drop for Group {
    /// The list is a child of its button to GTK: it is let go of before the button is.
    fn drop(&mut self) {
        self.popover.unparent();
    }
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
/// A thin strip at the end of the bar: a click minimises every window, or brings them back (the compositor decides).
/// The Task View button: opens or closes the window overview, as Super+W does. Nothing happens behind the lock.
fn build_task_view(ctx: &PartContext) -> Widget {
    let button = gtk4::Button::new();
    button.add_css_class("zohara-task-view");
    button.set_focusable(false);
    button.set_tooltip_text(Some("Task view (Super+W)"));
    let icon = gtk4::Image::from_icon_name("view-grid-symbolic");
    icon.set_pixel_size(ctx.icon("task-view", ICON));
    button.set_child(Some(&icon));
    button.connect_clicked(|_| {
        shell_services::control::overview_toggle();
    });
    button.upcast()
}

fn build_show_desktop(ctx: &PartContext) -> Widget {
    let button = gtk4::Button::new();
    button.add_css_class("zohara-show-desktop");
    button.set_focusable(false);
    button.set_tooltip_text(Some("Show desktop"));
    // a strip: a few pixels along the bar, the length of the bar across it
    if ctx.vertical {
        button.set_size_request(-1, 8);
    } else {
        button.set_size_request(8, -1);
    }
    button.connect_clicked(|_| {
        shell_services::control::show_desktop();
    });
    button.upcast()
}

/// A numbered button for each virtual desktop, the one shown marked. Nothing where there is only one.
/// The text on a desktop's button and its tooltip: the number, and the name the compositor gives (or "Desktop N").
pub fn desktop_button(index: usize, name: &str) -> (String, String) {
    let tip = if name.trim().is_empty() { format!("Desktop {}", index + 1) } else { name.to_owned() };
    ((index + 1).to_string(), tip)
}

fn build_workspaces(ctx: &PartContext) -> Widget {
    let bx = GtkBox::new(ctx.direction(), 2);
    bx.add_css_class("zohara-workspaces");
    let Some(desktops) = ctx.workspaces.clone() else {
        return bx.upcast();
    };
    let click = ctx.on_workspace_click.clone();
    let shown: RefCell<Vec<WorkspaceInfo>> = RefCell::default();
    let sync = move |target: &GtkBox| {
        let current = desktops.borrow().clone();
        if *shown.borrow() == current {
            return;
        }
        while let Some(child) = target.first_child() {
            target.remove(&child);
        }
        for (index, desktop) in current.iter().enumerate().filter(|_| current.len() > 1) {
            let (label, tip) = desktop_button(index, &desktop.name);
            let button = gtk4::Button::with_label(&label);
            button.set_has_frame(desktop.active);
            button.set_focusable(false);
            button.set_valign(gtk4::Align::Center);
            button.set_tooltip_text(Some(&tip));
            if desktop.active {
                button.add_css_class("active");
            }
            if let Some(click) = click.clone() {
                let id = desktop.id.clone();
                button.connect_clicked(move |_| click(id.clone()));
            }
            target.append(&button);
        }
        *shown.borrow_mut() = current;
    };
    sync(&bx);
    let weak = bx.downgrade();
    glib::timeout_add_local(std::time::Duration::from_millis(150), move || match weak.upgrade() {
        Some(bx) => {
            sync(&bx);
            glib::ControlFlow::Continue
        }
        None => glib::ControlFlow::Break,
    });
    bx.upcast()
}

/// A window's title in the task list: its own, else its program's, else a word.
fn task_title(w: &WindowInfo) -> String {
    let app_id = w.app_id.as_ref().map_or("", |a| a.0.as_str());
    one_line(match (w.title.as_str(), app_id) {
        ("", "") => "window",
        ("", id) => id,
        (title, _) => title,
    })
}

/// The room the task buttons have along the bar: the bar's length less the other parts and the gaps between them.
/// `None` while the bar has no size yet.
fn room_beside(part: &Widget, vertical: bool) -> Option<i32> {
    let bar = part.parent()?;
    let total = if vertical { bar.height() } else { bar.width() };
    if total <= 0 {
        return None;
    }
    let orientation = if vertical {
        Orientation::Vertical
    } else {
        Orientation::Horizontal
    };
    let (mut used, mut others) = (0, 0);
    let mut child = bar.first_child();
    while let Some(c) = child {
        // a popover hung on the bar (its menu) takes no room on it
        if c != *part && c.is_visible() && !c.is::<gtk4::Popover>() {
            // the space that keeps the programs in the middle gives way to them
            let centring = if c.has_css_class(CENTRING) { c.margin_start() + c.margin_top() } else { 0 };
            used += c.measure(orientation, -1).1 - centring;
            others += 1;
        }
        child = c.next_sibling();
    }
    let spacing = bar.downcast_ref::<GtkBox>().map_or(0, |b| b.spacing());
    Some(total - used - spacing * others)
}

/// The mark on the space before the middle of a bar.
pub const CENTRING: &str = "zohara-centring";

/// Whether a widget stands in a box.
fn in_box(w: &Widget, target: &GtkBox) -> bool {
    w.parent()
        .is_some_and(|p| p == *target.upcast_ref::<Widget>())
}

/// A new group button: a click opens the list of its windows, and resting on it the card of their pictures (`thumbs`).
fn make_group(ctx: &PartContext, thumbs: bool, recent: &Rc<RefCell<Vec<WindowId>>>, pins: &Rc<RefCell<Vec<String>>>) -> Group {
    let content = GtkBox::new(Orientation::Horizontal, 4);
    let list = GtkBox::new(Orientation::Vertical, 2);
    list.add_css_class("zohara-task-list");
    let popover = gtk4::Popover::new();
    // the bar's style gives it the bar's colours, or its text could not be read on a light theme
    popover.add_css_class("zohara-task-popover");
    popover.set_child(Some(&list));
    let button = gtk4::Button::new();
    let mark = task_mark::wrap(&button, &content);
    button.add_css_class("zohara-task-btn");
    button.add_css_class("zohara-task-group");
    popover.set_parent(&button);
    let pop = popover.downgrade();
    button.connect_clicked(move |_| {
        if let Some(pop) = pop.upgrade() {
            pop.popup();
        }
    });
    let app = Rc::new(RefCell::new(String::new()));
    let windows = Rc::new(RefCell::new(Vec::new()));
    let menu = task_menu::attach(&button, Rc::clone(&app), Rc::clone(&windows), pins, ctx);
    let card = thumbs.then(|| thumbs::attach(&button, Rc::clone(&app), ctx)).flatten();
    // the list is not opened during a drag (its grab would be refused): the window used last comes forward
    let (recent, mine) = (Rc::clone(recent), Rc::clone(&windows));
    raise_on_drag(&button, ctx, move || shell_model::taskbar::latest(&recent.borrow(), &mine.borrow()).cloned());
    Group {
        _menu: menu,
        _card: card,
        button,
        content,
        mark,
        list,
        popover,
        shown: Vec::new(),
        titles: Vec::new(),
        app,
        windows,
    }
}

/// How long something dragged must rest on a button before its window comes forward.
const DRAG_REST: std::time::Duration = std::time::Duration::from_millis(500);

/// A file or text held over a button brings its window forward, so that it can be dropped there. `pick` names the window
/// when the time is up.
fn raise_on_drag(button: &gtk4::Button, ctx: &PartContext, pick: impl Fn() -> Option<WindowId> + 'static) {
    let Some(show) = ctx.on_window_click.clone() else {
        return;
    };
    let waiting: Rc<Cell<Option<glib::SourceId>>> = Rc::default();
    let pick = Rc::new(pick);
    let drag = gtk4::DropControllerMotion::new();
    let timer = Rc::clone(&waiting);
    drag.connect_enter(move |_, _, _| {
        if let Some(old) = timer.take() {
            old.remove();
        }
        let (show, pick, done) = (Rc::clone(&show), Rc::clone(&pick), Rc::clone(&timer));
        timer.set(Some(glib::timeout_add_local_once(DRAG_REST, move || {
            done.set(None);
            if let Some(window) = pick() {
                show(window);
            }
        })));
    });
    drag.connect_leave(move |_| {
        if let Some(old) = waiting.take() {
            old.remove();
        }
    });
    button.add_controller(drag);
}

/// Shows a group's icon, count and window list for its windows.
fn show_group(
    group: &mut Group,
    icon: Option<&str>,
    app_id: &str,
    windows: &[&WindowInfo],
    size: i32,
    ctx: &PartContext,
    marks: &TaskMarks,
) {
    let attention = windows.iter().any(|w| attention_for(marks, app_id, &w.title));
    tell_marks(ctx, group.mark.show(badge_for(marks, app_id), attention));
    let in_use = windows.iter().any(|w| w.active);
    tell_marks(ctx, group.mark.show_run(!windows.is_empty(), in_use, ctx.vertical, ctx.edge, true));
    *group.app.borrow_mut() = app_id.to_owned();
    *group.windows.borrow_mut() = windows.iter().map(|w| w.id.clone()).collect();
    while let Some(child) = group.content.first_child() {
        group.content.remove(&child);
    }
    group.content.append(&icons::image(icon, app_id, size));
    group
        .content
        .append(&Label::new(Some(&windows.len().to_string())));
    group
        .button
        .set_tooltip_text(Some(&format!("{} windows", windows.len())));

    let shown: Vec<(String, String)> = windows
        .iter()
        .map(|w| (w.id.0.clone(), w.title.clone()))
        .collect();
    if group.shown == shown {
        return;
    }
    // the same windows with other titles: the rows stay, or a title that keeps changing could never be clicked
    if group
        .shown
        .iter()
        .map(|(id, _)| id)
        .eq(shown.iter().map(|(id, _)| id))
    {
        for (label, w) in group.titles.iter().zip(windows) {
            label.set_text(&task_title(w));
        }
        group.shown = shown;
        return;
    }
    group.titles.clear();
    while let Some(child) = group.list.first_child() {
        group.list.remove(&child);
    }
    for w in windows {
        let row = GtkBox::new(Orientation::Horizontal, 4);
        let label = Label::new(Some(&task_title(w)));
        label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        label.set_max_width_chars(40);
        label.set_xalign(0.0);
        let title = gtk4::Button::new();
        title.set_child(Some(&label));
        group.titles.push(label);
        title.set_hexpand(true);
        let pick = ctx.on_window_click.clone();
        let wid = w.id.clone();
        let pop = group.popover.downgrade();
        title.connect_clicked(move |_| {
            if let Some(pop) = pop.upgrade() {
                pop.popdown();
            }
            if let Some(ref cb) = pick {
                cb(wid.clone());
            }
        });
        let close = gtk4::Button::from_icon_name("window-close-symbolic");
        close.set_tooltip_text(Some("Close"));
        close.add_css_class("zohara-task-close");
        let shut = ctx.on_window_close.clone();
        let wid = w.id.clone();
        close.connect_clicked(move |_| {
            if let Some(ref cb) = shut {
                cb(wid.clone());
            }
        });
        row.append(&title);
        row.append(&close);
        group.list.append(&row);
    }
    group.shown = shown;
}

/// Tells the shell's log what changed on a button's marks, as `badge:`, `progress:` and `attention:` words.
fn tell_marks(ctx: &PartContext, told: Vec<String>) {
    if let Some(emit) = &ctx.on_event {
        for line in &told {
            emit(line);
        }
    }
}

/// What the task list was last made from: the windows (id, title, app id, whether in use), the room there was for them,
/// the marks, the programs started here that wait for a window, and the pins changed since.
type Made = (Vec<(String, String, String, bool)>, Option<i32>, TaskMarks, Vec<String>, Vec<(String, bool)>, (TaskLabels, shell_model::choices::Indicator, bool));

/// `group`: the windows of one program may share a button when the bar is too full (the preset's `group`).
fn build_task_list(ctx: &PartContext, group: bool, pinned: &[String], thumbnails: bool) -> Widget {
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
    // the cards need a picture source, which the shell may not have (no compositor support)
    let thumbs = thumbnails && ctx.thumbs.is_some();
    let tasks: RefCell<Vec<Task>> = RefCell::default();
    let groups: RefCell<Vec<(String, Group)>> = RefCell::default();
    let known: RefCell<Known> = RefCell::default();
    let last: RefCell<Option<Made>> = RefCell::default();
    let grouped_before: Cell<Option<usize>> = Cell::new(None);
    let places: RefCell<HashMap<String, SurfaceRect>> = RefCell::default();
    // the pinned programs, each once; a button for each one that is not running, made the first time it is needed
    let pinned = pinned_programs(pinned);
    let pins: RefCell<Vec<Pin>> = RefCell::default();
    // the programs started here that no pin's button stands for: a button of their own at the end of the list
    let starts: RefCell<Vec<Starting>> = RefCell::default();

    // the windows in the order their buttons stand (the wheel), and in the order they were used (a drag on a group)
    let order: Rc<RefCell<Vec<WindowId>>> = Rc::default();
    let recent: Rc<RefCell<Vec<WindowId>>> = Rc::default();
    let (order_made, on_wheel) = (Rc::clone(&order), (Rc::clone(&windows_ref), ctx.on_window_click.clone()));
    // the pinned programs as they are now, for the buttons' menus
    let pins_now: Rc<RefCell<Vec<String>>> = Rc::default();

    let sync_box = move |target: &GtkBox| {
        let mut current: Vec<WindowInfo> = windows_ref.borrow().clone();
        let changes = ctx.pin_changes.as_ref().map(|c| c.borrow().clone()).unwrap_or_default();
        let marks: TaskMarks = ctx.marks.as_ref().map(|m| m.borrow().clone()).unwrap_or_default();
        // a program that waits for its window is answered by one on any desktop
        let waiting = launch::pending(&current);
        drop_elsewhere(&mut current, &marks.elsewhere, |w| (!w.active).then(|| (w.app_id.as_ref().map_or("", |a| a.0.as_str()), w.title.as_str())));
        // the list stands in a scrolled window (with a viewport between), and that stands on the bar beside the
        // other parts; the room changes when they do or the bar does, with the same windows
        let room = target
            .ancestor(gtk4::ScrolledWindow::static_type())
            .and_then(|part| room_beside(&part, vertical))
            .filter(|_| group);
        let labels = choices::get().taskbar.labels;
        let made: Made = (
            current
                .iter()
                .map(|w| {
                    let app_id = w.app_id.as_ref().map_or("", |a| a.0.as_str());
                    (w.id.0.clone(), w.title.clone(), app_id.to_owned(), w.active)
                })
                .collect(),
            room,
            marks.clone(),
            waiting.iter().map(|p| p.app.clone()).collect(),
            changes.clone(),
            (labels, choices::get().taskbar.indicator, choices::get().taskbar.icons),
        );
        if last.borrow().as_ref() == Some(&made) {
            // the same buttons, which may have been laid out or moved since
            if let Some(tell) = &ctx.on_window_button {
                tell_places(target, &tasks.borrow(), &groups.borrow(), &mut places.borrow_mut(), tell);
            }
            return;
        }
        *last.borrow_mut() = Some(made);
        let open: Vec<WindowId> = current.iter().map(|w| w.id.clone()).collect();
        shell_model::taskbar::note_used(&mut recent.borrow_mut(), &open, current.iter().find(|w| w.active).map(|w| &w.id));

        let size = ctx.icon("tasks", ICON);
        let mut tasks = tasks.borrow_mut();
        tasks.retain(|task| {
            let there = current.iter().any(|w| w.id.0 == task.id);
            if !there && in_box(task.button.upcast_ref(), target) {
                target.remove(&task.button);
            }
            there
        });
        // each window keeps its own button; which of them show is worked out below
        let mut index: Vec<usize> = Vec::new();
        for w in &current {
            let app_id = w.app_id.as_ref().map_or("", |a| a.0.as_str());
            let title = task_title(w);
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
                    let mark = task_mark::wrap(&button, &content);
                    button.add_css_class("zohara-task-btn");
                    if let Some(ref click_cb) = ctx.on_window_click {
                        let cb = Rc::clone(click_cb);
                        let minimise = ctx.on_window_minimise.clone();
                        let windows = Rc::clone(&windows_ref);
                        let wid = w.id.clone();
                        button.connect_clicked(move |_| {
                            let what = windows
                                .borrow()
                                .iter()
                                .find(|w| w.id == wid)
                                .map_or(Click::Show, |w| taskbar::click(w.active, w.minimized));
                            if what == Click::Minimise && choices::get().taskbar.active_click == ActiveClick::Keep {
                                return;
                            }
                            match &minimise {
                                Some(minimise) if what == Click::Minimise => minimise(wid.clone()),
                                _ => cb(wid.clone()),
                            }
                        });
                    }
                    let app = Rc::new(RefCell::new(String::new()));
                    let windows = Rc::new(RefCell::new(vec![w.id.clone()]));
                    let menu = task_menu::attach(&button, Rc::clone(&app), windows, &pins_now, &ctx);
                    let mine = w.id.clone();
                    raise_on_drag(&button, &ctx, move || Some(mine.clone()));
                    let card = thumbs.then(|| thumbs::attach(&button, Rc::clone(&app), &ctx)).flatten();
                    tasks.push(Task {
                        _menu: menu,
                        _card: card,
                        id: w.id.0.clone(),
                        shown: (String::new(), String::new()),
                        button,
                        content,
                        mark,
                        name,
                        app,
                    });
                    tasks.len() - 1
                }
            };
            index.push(at);
            let task = &mut tasks[at];
            *task.app.borrow_mut() = app_id.to_owned();
            tell_marks(&ctx, task.mark.show(badge_for(&marks, app_id), attention_for(&marks, app_id, &w.title)));
            tell_marks(&ctx, task.mark.show_run(true, w.active, vertical, ctx.edge, false));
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
            if let Some(name) = &task.name {
                let program = || icons::find(&known.borrow().apps, app_id).map(|a| one_line(&a.name)).filter(|n| !n.is_empty());
                let words = if labels == TaskLabels::Program { program().unwrap_or_else(|| title.clone()) } else { title.clone() };
                if name.text() != words {
                    name.set_text(&words);
                }
                name.set_visible(labels != TaskLabels::None);
            }
            if let Some(picture) = task.content.first_child() {
                // without words, or on a bar at the side, the picture is all there is
                picture.set_visible(vertical || labels == TaskLabels::None || choices::get().taskbar.icons);
            }
            if task.shown.0 != title {
                task.button.set_tooltip_text(Some(&title));
                task.shown.0 = title;
                if let Some(ref emit) = ctx.on_event {
                    emit(&format!("window:{}", w.title));
                }
            }
        }

        // too full for a button each: the windows of one program share one
        let apps: Vec<&str> = current
            .iter()
            .map(|w| w.app_id.as_ref().map_or("", |a| a.0.as_str()))
            .collect();
        // pins and windows are compared as programs, so a pin "firefox" is the window "org.mozilla.firefox"
        for app in pinned.iter().chain(changes.iter().map(|(app, _)| app)) {
            known.borrow_mut().look_for(app, &ctx);
        }
        let key = |app: &str| icons::program_key(&known.borrow().apps, app);
        let pinned = taskbar::with_changes(&pinned, &changes, &|a, b| key(a) == key(b));
        let pin_keys = pinned_programs(&pinned.iter().map(|a| key(a)).collect::<Vec<_>>());
        *pins_now.borrow_mut() = pin_keys.clone();
        let keys: Vec<String> = apps.iter().map(|a| key(a)).collect();
        // a pinned program that runs is shown by its windows' buttons; one that does not has a button to start it
        let (ranks, pin_buttons): (Vec<usize>, Vec<gtk4::Button>) = pin_keys
            .iter()
            .enumerate()
            .filter(|(_, app)| !keys.contains(app))
            .map(|(rank, app)| (rank, pin_button(app, &ctx, &known, &pins, &pins_now, size)))
            .unzip();
        // a program started here shows a spinner until its window does: on its pin, or on a button of its own
        let mut waiting_keys: Vec<String> = Vec::new();
        for launching in &waiting {
            known.borrow_mut().look_for(&launching.app, &ctx);
            waiting_keys.push(key(&launching.app));
        }
        for pin in pins.borrow().iter() {
            show_waiting(&pin.spinner, waiting_keys.contains(&key(&pin.app)));
        }
        // a button of its own unless a pin's button stands for it: a pinned program that already runs has none, and a
        // second window of a running program is waited for too
        let wanted: Vec<String> = waiting_keys
            .iter()
            .filter(|k: &&String| !pin_keys.contains(k) || keys.contains(k))
            .cloned()
            .collect();
        let mut placed = starts.borrow_mut();
        placed.retain(|s| wanted.contains(&s.app));
        for app in &wanted {
            if !placed.iter().any(|s| s.app == *app) {
                let (button, spinner) = starting_button(app, &known, size);
                placed.push(Starting {
                    app: app.clone(),
                    button,
                    spinner,
                });
            }
        }
        // every button is measured on the bar, where the bar's style applies; those not shown leave it again below
        for button in &pin_buttons {
            let button = button.upcast_ref::<Widget>();
            if !in_box(button, target) {
                target.append(button);
            }
        }
        for &at in &index {
            let button = tasks[at].button.upcast_ref::<Widget>();
            if !in_box(button, target) {
                target.append(button);
            }
        }
        let widths: Vec<i32> = index
            .iter()
            .map(|&at| tasks[at].button.measure(natural_side(vertical), -1).1)
            .collect();
        let pin_room: i32 = pin_buttons
            .iter()
            .map(|b| b.measure(natural_side(vertical), -1).1 + spacing)
            .sum();
        let slots = task_plan::plan(&apps, &widths, room.map_or(i32::MAX, |r| r - pin_room), spacing);
        let grouped = slots.iter().filter(|s| s.windows.len() > 1).count();
        if grouped_before.replace(Some(grouped)) != Some(grouped)
            && let Some(ref emit) = ctx.on_event
        {
            emit(&format!("tasks:groups:{grouped}"));
        }

        let mut groups = groups.borrow_mut();
        // each button with its place among the pins, so that the bar has the order Super+Alt+N counts in
        let rank_of = |window: usize| pin_keys.iter().position(|p| *p == keys[window]).unwrap_or(usize::MAX);
        let mut ranked: Vec<(usize, Widget)> = ranks
            .into_iter()
            .zip(pin_buttons.iter().map(|b| b.clone().upcast()))
            .collect();
        let mut used: Vec<String> = Vec::new();
        let mut placed_windows: Vec<(usize, Vec<WindowId>)> = Vec::new();
        for slot in &slots {
            placed_windows.push((rank_of(slot.windows[0]), slot.windows.iter().map(|&i| current[i].id.clone()).collect()));
            if let [one] = slot.windows.as_slice() {
                ranked.push((rank_of(*one), tasks[index[*one]].button.clone().upcast()));
                continue;
            }
            let app = apps[slot.windows[0]].to_owned();
            let windows: Vec<&WindowInfo> = slot.windows.iter().map(|&i| &current[i]).collect();
            let at = match groups.iter().position(|(a, _)| *a == app) {
                Some(at) => at,
                None => {
                    groups.push((app.clone(), make_group(&ctx, thumbs, &recent, &pins_now)));
                    groups.len() - 1
                }
            };
            known.borrow_mut().look_for(&app, &ctx);
            let icon = icons::find(&known.borrow().apps, &app).and_then(|a| a.icon.clone());
            let group = &mut groups[at].1;
            show_group(group, icon.as_deref(), &app, &windows, size, &ctx, &marks);
            ranked.push((rank_of(slot.windows[0]), group.button.clone().upcast()));
            used.push(app);
        }
        // groups no longer needed are dropped, which takes their lists down
        groups.retain(|(app, _)| used.contains(app));
        // the buttons of programs started here come last
        for start in placed.iter() {
            ranked.push((usize::MAX, start.button.clone().upcast()));
        }
        // stable: the pinned programs first, in their order, then the rest in their windows' order
        ranked.sort_by_key(|(rank, _)| *rank);
        placed_windows.sort_by_key(|(rank, _)| *rank);
        *order_made.borrow_mut() = placed_windows.into_iter().flat_map(|(_, windows)| windows).collect();
        let shown: Vec<Widget> = ranked.into_iter().map(|(_, w)| w).collect();

        // buttons not shown leave the bar; the others stand in the plan's order
        let mut child = target.first_child();
        while let Some(c) = child {
            child = c.next_sibling();
            if !shown.contains(&c) {
                target.remove(&c);
            }
        }
        let mut before: Option<Widget> = None;
        for w in &shown {
            if !in_box(w, target) {
                target.append(w);
            }
            target.reorder_child_after(w, before.as_ref());
            before = Some(w.clone());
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
    // the wheel goes to the next or the previous window; a list too long for the bar is scrolled as before
    let wheel = gtk4::EventControllerScroll::new(
        gtk4::EventControllerScrollFlags::VERTICAL | gtk4::EventControllerScrollFlags::DISCRETE,
    );
    wheel.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let list = scroll.downgrade();
    wheel.connect_scroll(move |wheel, _, dy| {
        if status::on_another_surface(wheel) {
            return glib::Propagation::Proceed;
        }
        let too_long = list.upgrade().is_some_and(|list| {
            let along = if vertical { list.vadjustment() } else { list.hadjustment() };
            along.upper() > along.page_size() + 0.5
        });
        match choices::get().taskbar.wheel {
            BarWheel::Windows => {}
            // the bar's own wheel makes it the volume
            BarWheel::Volume => return glib::Propagation::Proceed,
            BarWheel::Nothing => return glib::Propagation::Stop,
        }
        let (windows, Some(show)) = &on_wheel else {
            return glib::Propagation::Proceed;
        };
        if too_long || dy == 0.0 {
            return glib::Propagation::Proceed;
        }
        let active = windows.borrow().iter().find(|w| w.active).map(|w| w.id.clone());
        let next = shell_model::taskbar::next_window(&order.borrow(), active.as_ref(), dy > 0.0).cloned();
        if let Some(next) = next.filter(|next| Some(next) != active.as_ref()) {
            show(next);
        }
        glib::Propagation::Stop
    });
    scroll.add_controller(wheel);
    scroll.upcast()
}

/// The pinned programs in the preset's order, each once, without the empty names.
fn pinned_programs(pinned: &[String]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for app in pinned.iter().filter(|a| !a.is_empty()) {
        if !found.contains(app) {
            found.push(app.clone());
        }
    }
    found
}

/// A pinned program's button, kept while the bar is there.
struct Pin {
    /// first, so that the menu is let go of before the button (see `task_menu::Menu`)
    _menu: task_menu::Menu,
    app: String,
    button: gtk4::Button,
    /// shown while the program started from this pin waits for its window
    spinner: Spinner,
}

/// The button of a pinned program that is not running: its icon, its name as the tip, a click starts it, and its menu
/// is the same as a window's. It is made once and kept, so that it is the same button each time.
fn pin_button(
    app: &str,
    ctx: &PartContext,
    known: &RefCell<Known>,
    pins: &RefCell<Vec<Pin>>,
    pins_now: &Rc<RefCell<Vec<String>>>,
    size: i32,
) -> gtk4::Button {
    if let Some(pin) = pins.borrow().iter().find(|p| p.app == app) {
        return pin.button.clone();
    }
    known.borrow_mut().look_for(app, ctx);
    let (icon, name) = {
        let known = known.borrow();
        let found = icons::find(&known.apps, app);
        (
            found.and_then(|a| a.icon.clone()),
            found.map_or_else(|| app.to_owned(), |a| a.name.clone()),
        )
    };
    let button = gtk4::Button::new();
    let (picture, spinner) = with_spinner(&icons::image(icon.as_deref(), app, size), size);
    button.set_child(Some(&picture));
    button.add_css_class("zohara-task-btn");
    button.add_css_class("zohara-pin-btn");
    button.set_tooltip_text(Some(&name));
    let apps = ctx.apps.clone();
    let id = app.to_owned();
    button.connect_clicked(move |_| {
        if let Some(apps) = &apps
            && let Err(err) = launch::start(&**apps, &AppId::from(id.as_str()), false)
        {
            eprintln!("zohara-shell: taskbar: {err}");
        }
    });
    let menu = task_menu::attach(
        &button,
        Rc::new(RefCell::new(app.to_owned())),
        Rc::new(RefCell::new(Vec::new())),
        pins_now,
        ctx,
    );
    pins.borrow_mut().push(Pin {
        _menu: menu,
        app: app.to_owned(),
        button: button.clone(),
        spinner,
    });
    button
}

/// A picture with a spinner in its lower corner, hidden until something waits on it.
fn with_spinner(picture: &Image, size: i32) -> (Overlay, Spinner) {
    let overlay = Overlay::new();
    overlay.set_child(Some(picture));
    // as large as the picture and no larger: as tall as the button, the spinner would hang down on the running pill
    overlay.set_halign(Align::Center);
    overlay.set_valign(Align::Center);
    let spinner = Spinner::new();
    spinner.set_size_request(size / 2, size / 2);
    spinner.set_halign(Align::End);
    spinner.set_valign(Align::End);
    spinner.set_visible(false);
    overlay.add_overlay(&spinner);
    (overlay, spinner)
}

/// Shows the spinner while the program waits, and stops it otherwise (a spinning spinner redraws every frame).
fn show_waiting(spinner: &Spinner, waiting: bool) {
    spinner.set_visible(waiting);
    spinner.set_spinning(waiting);
}

/// The button of a program started from the shell that no pin's button stands for: its icon, a spinner, and its
/// name in the tip. It does nothing when clicked.
fn starting_button(app: &str, known: &RefCell<Known>, size: i32) -> (gtk4::Button, Spinner) {
    let (icon, name) = {
        let known = known.borrow();
        let found = icons::find(&known.apps, app);
        (
            found.and_then(|a| a.icon.clone()),
            found.map_or_else(|| app.to_owned(), |a| a.name.clone()),
        )
    };
    let button = gtk4::Button::new();
    let (picture, spinner) = with_spinner(&icons::image(icon.as_deref(), app, size), size);
    spinner.set_visible(true);
    spinner.set_spinning(true);
    button.set_child(Some(&picture));
    button.add_css_class("zohara-task-btn");
    button.add_css_class("zohara-starting-btn");
    button.set_tooltip_text(Some(&format!("Starting {name}")));
    (button, spinner)
}

/// The button of a started program that is waited for, with no pin's button. Dropping it stops its spinner.
struct Starting {
    app: String,
    button: gtk4::Button,
    spinner: Spinner,
}

impl Drop for Starting {
    fn drop(&mut self) {
        self.spinner.set_spinning(false);
    }
}

/// Tells where each window's button is, or its group's, where that is news. A window that is gone is forgotten.
fn tell_places(
    target: &GtkBox,
    tasks: &[Task],
    groups: &[(String, Group)],
    places: &mut HashMap<String, SurfaceRect>,
    tell: &Rc<dyn Fn(WindowId, SurfaceRect)>,
) {
    let Some(bar) = target.root().filter(|_| target.is_mapped()) else {
        return;
    };
    places.retain(|id, _| tasks.iter().any(|t| t.id == *id));
    for task in tasks {
        let own = task.button.upcast_ref::<Widget>();
        let button = if in_box(own, target) {
            own
        } else if let Some((_, group)) = groups.iter().find(|(_, g)| g.shown.iter().any(|(id, _)| *id == task.id)) {
            group.button.upcast_ref()
        } else {
            continue;
        };
        let Some(at) = button.compute_bounds(&bar).filter(|b| b.width() >= 1.0) else {
            continue;
        };
        let rect = SurfaceRect {
            x: at.x().round() as i32,
            y: at.y().round() as i32,
            width: at.width().round() as u32,
            height: at.height().round() as u32,
        };
        if places.insert(task.id.clone(), rect) != Some(rect) {
            tell(WindowId(task.id.clone()), rect);
        }
    }
}

/// The side the task buttons are measured along: their width, or their height on a side bar.
fn natural_side(vertical: bool) -> Orientation {
    if vertical {
        Orientation::Vertical
    } else {
        Orientation::Horizontal
    }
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
    fn a_clock_zone_must_be_a_zone_file_name() {
        let zone_line = |name| super::zone_line(name, true);
        assert_eq!(zone_line("../../etc/passwd"), None);
        assert_eq!(zone_line("/etc/localtime"), None);
        assert_eq!(zone_line("/usr/share/zoneinfo/Europe/Berlin"), None);
        assert_eq!(zone_line("Nowhere/Nothing"), None);
        assert_eq!(zone_line(""), None);
        if std::path::Path::new("/usr/share/zoneinfo/Europe/Berlin").is_file() {
            let line = zone_line("Europe/Berlin").expect("a real zone");
            assert!(
                line.starts_with("Europe/Berlin: ") && line.len() == "Europe/Berlin: 00:00".len(),
                "{line}"
            );
            let half = super::zone_line("Europe/Berlin", false).expect("a real zone");
            assert!(half.ends_with('M'), "{half}");
            let many = vec!["Europe/Berlin".to_owned(); 1000];
            assert_eq!(super::clock_tip(&many, true).lines().count(), 1 + 8);
        }
    }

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
                use_24h: true,
                zones: Vec::new(),
            }),
            "clock"
        );
        assert_eq!(part_type_name(&PartSpec::Spacer { flex: true }), "spacer");
        assert_eq!(
            part_type_name(&PartSpec::LauncherButton { icon: None }),
            "launcher-button"
        );
        assert_eq!(
            part_type_name(&PartSpec::Tray { max_visible: None, hidden: Vec::new(), spacing: None, hover: false }),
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
        assert_eq!(part_type_name(&PartSpec::KeyboardLayout), "keyboard-layout");
    }
}

#[cfg(test)]
mod desktop_button_tests {
    use super::desktop_button;

    #[test]
    fn a_button_shows_its_number_and_the_name_as_tooltip() {
        assert_eq!(desktop_button(0, "Work"), ("1".to_owned(), "Work".to_owned()));
        assert_eq!(desktop_button(1, "Desktop 2"), ("2".to_owned(), "Desktop 2".to_owned()));
        assert_eq!(desktop_button(2, "  "), ("3".to_owned(), "Desktop 3".to_owned()));
    }
}
