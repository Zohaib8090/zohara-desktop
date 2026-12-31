//! Layer-shell bar surfaces constructed from `shell_model::preset::BarConfig`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk4::glib::{self, SourceId};
use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, CssProvider, EventControllerMotion, Orientation,
    gdk,
};
use gtk4_layer_shell::{Edge as LayerEdge, Layer, LayerShell};
use shell_adapter::AppsService;
use shell_model::choices::BarWheel;
use shell_model::marks::TaskMarks;
use shell_model::preset::{
    BarAlign, BarConfig, BarLength, BarScreen, BarVisibility, Edge, LookConfig, PART_NAMES, with_drive_button, with_record_sign, with_share_sign,
    centred, without_hidden, with_task_view,
};

use crate::apply_kwin_blur;
use crate::bar_keys::{self, BarGroup, KeyMode};
use shell_model::{SurfaceRect, WindowId, WindowInfo, WorkspaceId, WorkspaceInfo};
use shell_parts::{PartContext, build_part_with_context, part_type_name};

pub type SurfaceEventCallback = Rc<dyn Fn(&str)>;
/// A list of `Rc<dyn Fn()>` callbacks, shared via `Rc<RefCell<…>>`.
type HookList = Rc<RefCell<Vec<Rc<dyn Fn()>>>>;
/// Return value of `setup_autohide`: (trigger_window, hide_fn, reveal_fn).
type AutohideResult = (ApplicationWindow, Rc<dyn Fn()>, Rc<dyn Fn()>);

/// The click of the notifications button, and the number it shows.
type NotificationsHook = (Rc<dyn Fn()>, Rc<Cell<usize>>);

/// Live GTK4 layer-shell surface(s) for a single `BarConfig` (bar window + optional auto-hide trigger).
pub struct BarSurface {
    bar_win: ApplicationWindow,
    trigger_win: Option<ApplicationWindow>,
}

impl BarSurface {
    /// Destroy the GTK windows associated with this bar surface.
    pub fn close(&self) {
        if let Some(trig) = &self.trigger_win {
            trig.destroy();
        }
        // destroy, not close: closing a window that was never shown (a hidden bar) leaves it and its timers behind
        self.bar_win.destroy();
    }

    /// Borrow the underlying bar `ApplicationWindow` (e.g. to attach parts in S3+).
    pub fn window(&self) -> &ApplicationWindow {
        &self.bar_win
    }
}

/// Manages all bar surfaces for a preset across current and hotplugged monitors.
pub struct SurfaceManager {
    app: Application,
    bars: Vec<BarConfig>,
    look: LookConfig,
    css_provider: CssProvider,
    on_event: Option<SurfaceEventCallback>,
    on_launcher: Option<Rc<dyn Fn()>>,
    active: Rc<RefCell<Vec<BarSurface>>>,
    /// Hide-hooks from the last rebuild, used for S5 bar coordination.
    hide_hooks: HookList,
    /// Reveal callbacks (bar_win + set_visible + emit event) for auto-hide bars.
    reveal_hooks: HookList,
    /// Shared live window list for Tasks parts (S7+).
    windows: Rc<RefCell<Vec<WindowInfo>>>,
    /// The marks on the task buttons: badges, progress and attention (from the launcher and the compositor).
    task_marks: Rc<RefCell<TaskMarks>>,
    /// The virtual desktops, for Workspaces parts, and what a click on one does.
    desktops: Rc<RefCell<Vec<WorkspaceInfo>>>,
    on_desktop_click: Option<Rc<dyn Fn(WorkspaceId)>>,
    /// Optional window activation callback for Tasks parts.
    on_window_click: Option<Rc<dyn Fn(WindowId)>>,
    /// Minimises a window whose task button is clicked while it is in use.
    on_window_minimise: Option<Rc<dyn Fn(WindowId)>>,
    /// Pins or unpins a program from a task button's menu, and what was changed that way since `bars` was read.
    on_pin: Option<Rc<dyn Fn(&str, bool)>>,
    pin_changes: Rc<RefCell<Vec<(String, bool)>>>,
    /// Optional close callback for the windows listed by a grouped task button.
    on_window_close: Option<Rc<dyn Fn(WindowId)>>,
    /// The window pictures for the task buttons' cards (`None`: no cards).
    thumbs: Option<Rc<shell_parts::thumbs_bus::ThumbBus>>,
    /// Told where a window's button is on the screens.
    on_window_button: Option<Rc<dyn Fn(WindowId, SurfaceRect)>>,
    /// Fixed clock text for `--test-mode` (S7 / P5).
    fixed_clock: Option<String>,
    /// Where task and dock icons come from.
    apps: Option<Rc<dyn AppsService>>,
    /// What the notifications button does, and the number it shows.
    notifications: Option<NotificationsHook>,
    /// What the Wi-Fi, sound and battery button does.
    quick_settings: Option<Rc<dyn Fn()>>,
    /// What a click on the clock does: the card with the month and the focus timer.
    clock_card: Option<Rc<dyn Fn()>>,
    /// Set while something (the Start menu) needs the hiding bars to stay.
    held: Rc<Cell<bool>>,
    /// The size of all text, as a factor of the usual one.
    text: f64,
    /// The bar that has the keyboard (Super+T, Super+B), while one has.
    keys: RefCell<Option<Rc<KeyMode>>>,
}

impl SurfaceManager {
    /// Build and present all bar surfaces for `bars` using `look`, and watch for monitor changes.
    pub fn new(
        app: Application,
        bars: Vec<BarConfig>,
        look: LookConfig,
        on_event: Option<SurfaceEventCallback>,
    ) -> Rc<RefCell<Self>> {
        Self::new_with_launcher(app, bars, look, on_event, None)
    }

    /// Build and present all bar surfaces with an optional launcher-button click callback.
    pub fn new_with_launcher(
        app: Application,
        bars: Vec<BarConfig>,
        look: LookConfig,
        on_event: Option<SurfaceEventCallback>,
        on_launcher: Option<Rc<dyn Fn()>>,
    ) -> Rc<RefCell<Self>> {
        let css_provider = CssProvider::new();
        update_bar_css(&css_provider, &look, &bars);
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &css_provider,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }

        let mgr = Rc::new(RefCell::new(Self {
            app,
            bars,
            look,
            css_provider,
            on_event,
            on_launcher,
            keys: RefCell::default(),
            active: Rc::new(RefCell::new(Vec::new())),
            hide_hooks: Rc::new(RefCell::new(Vec::new())),
            reveal_hooks: Rc::new(RefCell::new(Vec::new())),
            windows: Rc::new(RefCell::new(Vec::new())),
            task_marks: Rc::new(RefCell::new(TaskMarks::default())),
            desktops: Rc::new(RefCell::new(Vec::new())),
            on_desktop_click: None,
            on_window_click: None,
            on_window_minimise: None,
            on_pin: None,
            pin_changes: Rc::new(RefCell::new(Vec::new())),
            on_window_close: None,
            thumbs: None,
            on_window_button: None,
            fixed_clock: None,
            apps: None,
            notifications: None,
            quick_settings: None,
            clock_card: None,
            held: Rc::new(Cell::new(false)),
            text: 1.0,
        }));

        mgr.borrow().rebuild();

        if let Some(display) = gdk::Display::default() {
            let monitors = display.monitors();
            let mgr_weak = Rc::downgrade(&mgr);
            monitors.connect_items_changed(move |_, _, _, _| {
                if let Some(m) = mgr_weak.upgrade() {
                    m.borrow().rebuild();
                }
            });
        }

        mgr
    }

    /// Replace all active bar surfaces from the current `bars` and `look`.
    pub fn update(&mut self, bars: Vec<BarConfig>, look: LookConfig) {
        self.bars = bars;
        // the new list of pins has what was changed before
        self.pin_changes.borrow_mut().clear();
        self.look = look;
        update_bar_css(&self.css_provider, &self.look, &self.bars);
        self.rebuild();
    }

    /// The size of all text changed: bars are made again with room for it.
    pub fn set_text_factor(&mut self, factor: f64) {
        if factor != self.text {
            self.text = factor;
            self.rebuild();
        }
    }

    /// Return the ordered list of part type names (kebab-case) across all bars.
    /// Used for the parts-dump file in tests and tooling.
    pub fn part_names(&self) -> Vec<String> {
        self.bars
            .iter()
            .flat_map(|b| b.part.iter().map(|p| part_type_name(p).to_owned()))
            .collect()
    }

    /// The marks on the task buttons, as the launcher and the compositor report them now.
    pub fn set_task_marks(&self, marks: TaskMarks) {
        *self.task_marks.borrow_mut() = marks;
    }

    /// Update the live window list shown in `Tasks` parts (S7+).
    pub fn set_windows(&self, windows: Vec<WindowInfo>) {
        *self.windows.borrow_mut() = windows;
    }

    /// The virtual desktops as they are now.
    pub fn set_desktops(&self, desktops: Vec<WorkspaceInfo>) {
        *self.desktops.borrow_mut() = desktops;
    }

    pub fn set_on_desktop_click(&mut self, cb: Rc<dyn Fn(WorkspaceId)>) {
        self.on_desktop_click = Some(cb);
        self.rebuild();
    }

    /// Give the bars the program list their icons come from.
    pub fn set_apps(&mut self, apps: Rc<dyn AppsService>) {
        self.apps = Some(apps);
        self.rebuild();
    }

    /// Wire the notifications button: its click and the number on it.
    pub fn set_notifications(&mut self, click: Rc<dyn Fn()>, count: Rc<Cell<usize>>) {
        self.notifications = Some((click, count));
        self.rebuild();
    }

    /// Wire the Wi-Fi, sound and battery button.
    pub fn set_quick_settings(&mut self, click: Rc<dyn Fn()>) {
        self.quick_settings = Some(click);
        self.rebuild();
    }

    /// Wire the clock: a click opens its card.
    pub fn set_clock_card(&mut self, click: Rc<dyn Fn()>) {
        self.clock_card = Some(click);
        self.rebuild();
    }

    /// Set a fixed clock string for `--test-mode` (rebuilds bars if changed).
    pub fn set_fixed_clock(&mut self, clock: Option<String>) {
        self.fixed_clock = clock;
        self.rebuild();
    }

    /// Set the callback invoked when a window button in `Tasks` is clicked.
    pub fn set_on_window_click(&mut self, cb: Option<Rc<dyn Fn(WindowId)>>) {
        self.on_window_click = cb;
        self.rebuild();
    }

    /// Set what minimises a window when its task button is clicked while it is in use. Bars made from now on have it.
    pub fn set_on_window_minimise(&mut self, cb: Rc<dyn Fn(WindowId)>) {
        self.on_window_minimise = Some(cb);
    }

    /// Set what pins and unpins programs. It says that it was done with `pin_changed`. Bars made from now on have it.
    pub fn set_on_pin(&mut self, cb: Rc<dyn Fn(&str, bool)>) {
        self.on_pin = Some(cb);
    }

    /// A program was pinned or unpinned: the bars show it without being made again.
    pub fn pin_changed(&self, app: &str, pinned: bool) {
        self.pin_changes.borrow_mut().push((app.to_owned(), pinned));
    }

    /// Set the callback invoked when a window is closed from a grouped task button's list.
    /// The source of the window pictures for the task buttons' cards.
    pub fn set_thumbs(&mut self, thumbs: Option<Rc<shell_parts::thumbs_bus::ThumbBus>>) {
        self.thumbs = thumbs;
    }

    pub fn set_on_window_close(&mut self, cb: Option<Rc<dyn Fn(WindowId)>>) {
        self.on_window_close = cb;
        self.rebuild();
    }

    /// Set the callback told where each window's button is on the screens.
    pub fn set_on_window_button(&mut self, cb: Option<Rc<dyn Fn(WindowId, SurfaceRect)>>) {
        self.on_window_button = cb;
        self.rebuild();
    }

    /// Dump deterministic bar, part, clock, and window geometry to `path` (`--test-mode` / S7 / P5).
    pub fn dump_geometry(&self, path: &std::path::Path) -> std::io::Result<()> {
        use std::io::Write;
        let mut f = std::fs::File::create(path)?;
        for cfg in &self.bars {
            let edge = match cfg.edge {
                Edge::Top => "top",
                Edge::Bottom => "bottom",
                Edge::Left => "left",
                Edge::Right => "right",
            };
            let parts: Vec<&str> = cfg.part.iter().map(part_type_name).collect();
            writeln!(f, "bar:{}:{edge}:{}:{}", cfg.id, cfg.size, parts.join(","))?;
        }
        if let Some(ref clk) = self.fixed_clock {
            writeln!(f, "clock:{clk}")?;
        }
        for w in self.windows.borrow().iter() {
            writeln!(f, "window:{}", w.title)?;
        }
        for (idx, surf) in self.active.borrow().iter().enumerate() {
            let w = surf.bar_win.width();
            let h = surf.bar_win.height();
            writeln!(f, "surface:{idx}:{w}x{h}")?;
        }
        Ok(())
    }

    /// Reveal all auto-hide bars immediately (called by S5 bar-menu coordination).
    pub fn reveal_all(&self) {
        self.held.set(true);
        for hook in self.reveal_hooks.borrow().iter() {
            hook();
        }
    }

    /// Allow all auto-hide bars to hide (called by S5 bar-menu coordination after menu closes).
    pub fn allow_hide_all(&self) {
        self.held.set(false);
        for hook in self.hide_hooks.borrow().iter() {
            hook();
        }
    }

    /// Gives the keyboard to the buttons of one end of the first bar that has such parts; a second time for the same
    /// end gives it back.
    pub fn focus_keys(&self, group: BarGroup) {
        let running = self.keys.borrow_mut().take().filter(|k| !k.is_over());
        if let Some(running) = running {
            running.stop();
            if running.group == group {
                return;
            }
        }
        // nothing behind the lock takes the keys
        if shell_services::control::locked() {
            return;
        }
        let win = self.active.borrow().iter().map(|s| s.bar_win.clone()).find(|win| {
            win.child().is_some_and(|content| bar_keys::has_group(&content, group))
        });
        let Some(win) = win else { return };
        self.reveal_all();
        let (held, hooks) = (Rc::clone(&self.held), Rc::clone(&self.hide_hooks));
        let let_go = Rc::new(move || {
            held.set(false);
            for hook in hooks.borrow().iter() {
                hook();
            }
        });
        *self.keys.borrow_mut() = Some(KeyMode::start(&win, group, self.on_event.clone(), let_go));
    }

    /// Takes the keyboard back from a bar: something else is opening.
    pub fn close_keys(&self) {
        let keys = self.keys.borrow_mut().take();
        if let Some(keys) = keys {
            keys.stop();
        }
    }

    /// Open (or close) the first `gtk4::Popover` under any widget with `css_class` across active bars.
    pub fn set_part_popup_visible(&self, css_class: &str, open: bool) -> bool {
        for surf in self.active.borrow().iter() {
            if let Some(pop) = find_popover_under(surf.bar_win.upcast_ref(), css_class, false) {
                if open {
                    pop.popup();
                } else {
                    pop.popdown();
                }
                return true;
            }
        }
        false
    }

    fn rebuild(&self) {
        self.close_keys();
        // Drain existing surfaces into a local Vec and drop the RefMut before closing windows,
        // preventing RefCell re-entrancy panics if GTK signals fire synchronously.
        let old_surfaces: Vec<BarSurface> = {
            let mut active = self.active.borrow_mut();
            std::mem::take(&mut *active)
        };
        for surf in old_surfaces {
            surf.close();
        }

        let monitors: Vec<gdk::Monitor> = gdk::Display::default()
            .map(|d| {
                let list = d.monitors();
                (0..list.n_items())
                    .filter_map(|i| list.item(i).and_then(|o| o.downcast::<gdk::Monitor>().ok()))
                    .collect()
            })
            .unwrap_or_default();

        let hide_hooks = Rc::clone(&self.hide_hooks);
        let reveal_hooks = Rc::clone(&self.reveal_hooks);
        hide_hooks.borrow_mut().clear();
        reveal_hooks.borrow_mut().clear();

        let part_ctx = PartContext {
            on_launcher_click: self.on_launcher.clone(),
            on_event: self.on_event.clone(),
            windows: Some(Rc::clone(&self.windows)),
            marks: Some(Rc::clone(&self.task_marks)),
            on_window_click: self.on_window_click.clone(),
            on_window_minimise: self.on_window_minimise.clone(),
            on_pin: self.on_pin.clone(),
            pin_changes: Some(Rc::clone(&self.pin_changes)),
            on_window_close: self.on_window_close.clone(),
            thumbs: self.thumbs.clone(),
            on_window_button: self.on_window_button.clone(),
            workspaces: Some(Rc::clone(&self.desktops)),
            on_workspace_click: self.on_desktop_click.clone(),
            fixed_clock: self.fixed_clock.clone(),
            apps: self.apps.clone(),
            on_notifications_click: self.notifications.as_ref().map(|n| Rc::clone(&n.0)),
            notification_count: self.notifications.as_ref().map(|n| Rc::clone(&n.1)),
            on_quick_settings_click: self.quick_settings.clone(),
            on_clock_click: self.clock_card.clone(),
            ..Default::default()
        };

        let mut new_active = Vec::new();
        let mut built = with_task_view(&with_record_sign(&with_share_sign(&with_drive_button(&self.bars))));
        // after the buttons the bar adds by itself: a switched off one stays off
        let chosen = shell_parts::choices::get().taskbar;
        built = without_hidden(&built, chosen.task_view, chosen.desktop_numbers);
        if chosen.centred {
            built = centred(&built);
        }
        for cfg in &built {
            let cfg = &grown_bar(cfg, self.text);
            match cfg.screen {
                BarScreen::Primary => {
                    let primary = monitors
                        .iter()
                        .find(|m| {
                            let g = m.geometry();
                            g.x() == 0 && g.y() == 0
                        })
                        .or_else(|| monitors.first());
                    let (surf, reveal_fn) = spawn_bar(
                        &self.app,
                        cfg,
                        &self.look,
                        primary,
                        self.on_event.clone(),
                        &part_ctx,
                        Rc::clone(&hide_hooks),
                        &self.held,
                    );
                    if let Some(rf) = reveal_fn {
                        reveal_hooks.borrow_mut().push(rf);
                    }
                    new_active.push(surf);
                }
                BarScreen::All => {
                    if monitors.is_empty() {
                        let (surf, reveal_fn) = spawn_bar(
                            &self.app,
                            cfg,
                            &self.look,
                            None,
                            self.on_event.clone(),
                            &part_ctx,
                            Rc::clone(&hide_hooks),
                            &self.held,
                        );
                        if let Some(rf) = reveal_fn {
                            reveal_hooks.borrow_mut().push(rf);
                        }
                        new_active.push(surf);
                    } else {
                        for mon in &monitors {
                            let (surf, reveal_fn) = spawn_bar(
                                &self.app,
                                cfg,
                                &self.look,
                                Some(mon),
                                self.on_event.clone(),
                                &part_ctx,
                                Rc::clone(&hide_hooks),
                                &self.held,
                            );
                            if let Some(rf) = reveal_fn {
                                reveal_hooks.borrow_mut().push(rf);
                            }
                            new_active.push(surf);
                        }
                    }
                }
            }
        }
        *self.active.borrow_mut() = new_active;
    }
}

/// With the start button and programs between two flexible spaces (`centred`), they stand in the middle of what the
/// other parts leave. The first space is widened by what the far end takes more than the near one, which puts them in
/// the middle of the bar.
fn keep_in_middle(content: &GtkBox, vertical: bool) {
    let flexes = |w: &gtk4::Widget| w.has_css_class("zohara-part-spacer") && if vertical { w.vexpands() } else { w.hexpands() };
    let mut parts = Vec::new();
    let mut child = content.first_child();
    while let Some(c) = child {
        child = c.next_sibling();
        parts.push(c);
    }
    let spaces: Vec<usize> = parts.iter().enumerate().filter(|(_, p)| flexes(p)).map(|(i, _)| i).collect();
    let [near, far] = spaces[..] else { return };
    let lead = parts[near].clone();
    lead.add_css_class(shell_parts::CENTRING);
    let spacing = content.spacing();
    let along = if vertical { gtk4::Orientation::Vertical } else { gtk4::Orientation::Horizontal };
    let content = content.downgrade();
    let balance = move || {
        let Some(_bar) = content.upgrade() else { return false };
        let taken = |parts: &[gtk4::Widget]| -> i32 {
            parts.iter().filter(|p| p.is_visible() && !p.is::<gtk4::Popover>()).map(|p| p.measure(along, -1).1 + spacing).sum()
        };
        let more = (taken(&parts[far + 1..]) - taken(&parts[..near])).max(0);
        if vertical && lead.margin_top() != more {
            lead.set_margin_top(more);
        } else if !vertical && lead.margin_start() != more {
            lead.set_margin_start(more);
        }
        true
    };
    // the clock's words and the tray's icons change while the bar stands
    gtk4::glib::timeout_add_local(std::time::Duration::from_millis(500), move || {
        if balance() { gtk4::glib::ControlFlow::Continue } else { gtk4::glib::ControlFlow::Break }
    });
}

fn find_popover_under(
    widget: &gtk4::Widget,
    target_class: &str,
    in_target: bool,
) -> Option<gtk4::Popover> {
    let now_in_target = in_target || widget.has_css_class(target_class);
    if now_in_target && let Some(pop) = widget.downcast_ref::<gtk4::Popover>() {
        return Some(pop.clone());
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        if let Some(found) = find_popover_under(&c, target_class, now_in_target) {
            return Some(found);
        }
        child = c.next_sibling();
    }
    None
}

fn to_layer_edge(edge: Edge) -> LayerEdge {
    match edge {
        Edge::Top => LayerEdge::Top,
        Edge::Bottom => LayerEdge::Bottom,
        Edge::Left => LayerEdge::Left,
        Edge::Right => LayerEdge::Right,
    }
}

fn is_horizontal(edge: Edge) -> bool {
    matches!(edge, Edge::Top | Edge::Bottom)
}

fn update_bar_css(css: &CssProvider, look: &LookConfig, bars: &[BarConfig]) {
    css.load_from_string(&bar_css(look, bars));
}

/// The style of all bars: what they share, then what each one sets for itself and for its parts.
fn bar_css(look: &LookConfig, bars: &[BarConfig]) -> String {
    let radius = if look.glass.radius > 0 {
        look.glass.radius
    } else {
        8
    };
    let alpha = look.glass.opacity.clamp(0.05, 0.98);
    let ((r, g, b), text) = match look.mode {
        shell_model::preset::ThemeMode::Dark => ((24, 26, 36), "#ffffff"),
        shell_model::preset::ThemeMode::Light => ((242, 244, 248), "#111111"),
    };
    // buttons lie flat on the bar and take no more room than their content, so the bar keeps the thickness set for it
    let mut css = format!(
        "window.zohara-bar {{ background-color: rgba({r}, {g}, {b}, {alpha:.2}); color: {text}; }} \
         window.zohara-bar.floating {{ border-radius: {radius}px; }} \
         window.zohara-bar button {{ min-height: 0; min-width: 0; padding: 2px 6px; background: transparent; \
           border-color: transparent; box-shadow: none; color: inherit; }} \
         window.zohara-bar button:hover {{ background: rgba(127, 127, 127, 0.28); }} \
         window.zohara-bar button.zohara-launcher-btn {{ padding: 2px 15px; }} \
         window.zohara-bar .zohara-part-launcher-button {{ font-size: 15pt; }} \
         window.zohara-bar .zohara-part-clock {{ padding: 0 10px; }} \
         window.vertical.zohara-bar .zohara-part-clock {{ padding: 0; }} \
         window.vertical button {{ padding: 2px; }} \
         window.vertical button.zohara-launcher-btn {{ padding: 2px; }} \
         window.zohara-autohide-trigger {{ background-color: rgba(0, 0, 0, 0.01); }} \
         popover.zohara-task-popover > contents, popover.zohara-task-popover > arrow {{ \
           background-color: rgb({r}, {g}, {b}); color: {text}; border-color: rgba(127, 127, 127, 0.35); }}"
    );
    // where the keys are, while a bar has the keyboard
    css.push_str(&format!(
        " window.zohara-bar.keys button:focus {{ outline: 2px solid {}; outline-offset: -2px; }}",
        look.accent
    ));
    // a task button's menu has the keys as soon as it opens, by mouse too: what Enter will press is always ringed
    css.push_str(&format!(
        " popover.zohara-task-menu button:focus {{ outline: 2px solid {}; outline-offset: -2px; }}",
        look.accent
    ));
    // in the card of window pictures, the window in use
    css.push_str(&format!(
        " .zohara-thumb-card.zohara-thumb-active {{ outline: 2px solid {}; outline-offset: 1px; border-radius: 6px; }}",
        look.accent
    ));
    // the desktop shown; the colour is checked when the preset is read
    css.push_str(&format!(
        " window.zohara-bar .zohara-workspaces button.active {{ background: {}; color: #ffffff; }}",
        look.accent
    ));
    // the taskbar's marks: the count, the progress line along the foot, and the attention line under a button
    css.push_str(&format!(
        " window.zohara-bar .zohara-task-badge {{ background: {accent}; color: #ffffff; border-radius: 8px; \
          min-width: 12px; padding: 0 3px; font-size: 6.75pt; font-weight: bold; }} \
          window.zohara-bar .zohara-task-progress trough {{ min-height: 3px; min-width: 0; background: rgba(127, 127, 127, 0.3); }} \
          window.zohara-bar .zohara-task-progress progress {{ min-height: 3px; min-width: 0; background: {accent}; }} \
          window.zohara-bar button.zohara-task-attention {{ box-shadow: inset 0 -3px 0 {accent}; }} \
          window.zohara-bar .zohara-task-run {{ background: {accent}; border-radius: 3px; min-width: 0; min-height: 0; }}",
        accent = look.accent
    ));
    // tray icons stand close together; one that needs attention is lined like a task button
    css.push_str(&format!(
        " window.zohara-bar .zohara-tray button {{ padding: 2px; }} \
          window.zohara-bar button.zohara-tray-attention {{ box-shadow: inset 0 -3px 0 {}; }}",
        look.accent
    ));
    // the show-desktop strip is a few pixels, not a button
    css.push_str(
        " window.zohara-bar .zohara-show-desktop { min-width: 0; min-height: 0; padding: 0; margin: 0; border-radius: 0; \
          border: none; background: rgba(127, 127, 127, 0.35); }",
    );
    for bar in bars {
        // the id is checked when the preset is read: letters, digits and dashes
        // both classes, so that what is set for one bar wins over what all bars share
        let on = format!("window.zohara-bar.zohara-bar-{}", bar.id);
        let sizes = &bar.sizes;
        if let Some(radius) = sizes.radius {
            css.push_str(&format!(" {on}.floating {{ border-radius: {radius}px; }}"));
        }
        if let Some(text) = sizes.text {
            let text = i32::from(text).min(most_text(bar, 0));
            css.push_str(&format!(" {on} {{ font-size: {}; }}", font_size(text)));
        }
        for kind in PART_NAMES {
            let Some(own) = sizes.part.get(*kind) else {
                continue;
            };
            let padding = own
                .padding
                .map_or(0, |p| i32::from(p).min((inner(bar) - 16).max(0) / 2));
            // the text and the padding of a part share the room across the bar; so does the bar's text with a padding
            let text = own.text.or(sizes.text.filter(|_| padding > 0));
            if let Some(text) = text {
                let text = i32::from(text).min(most_text(bar, padding));
                css.push_str(&format!(
                    " {on} .zohara-part-{kind} {{ font-size: {}; }}",
                    font_size(text)
                ));
            }
            if own.padding.is_some() {
                css.push_str(&format!(
                    " {on} .zohara-part-{kind} {{ padding: {padding}px; }}"
                ));
            }
        }
        // a start button that is text takes its icon size as the size of the text
        if let Some(icon) = sizes.of("launcher-button").icon {
            let icon = i32::from(icon).min(room(bar));
            css.push_str(&format!(
                " {on} .zohara-part-launcher-button {{ font-size: {}; line-height: 1; }}",
                font_size(icon)
            ));
        }
    }
    css
}

/// A text size given in pixels, written in points: at the usual 96 dots per inch it is the same size, and GTK makes
/// points (not pixels) larger with the person's text size.
pub(crate) fn font_size(px: i32) -> String {
    format!("{}pt", f64::from(px) * 0.75)
}

/// A bar at a text size: thicker above the usual size, so that the larger text has room. A smaller text keeps the bar.
fn grown_bar(bar: &BarConfig, factor: f64) -> BarConfig {
    let mut bar = bar.clone();
    bar.size = (f64::from(bar.size) * factor.clamp(1.0, 2.0)).round() as u16;
    bar
}

/// The padding inside a bar's edges: no more than leaves room for its parts, or the bar would grow past the room kept
/// for it and cover windows.
fn padding_of(bar: &BarConfig) -> i32 {
    i32::from(bar.sizes.padding.unwrap_or(0)).min((i32::from(bar.size) - 24).max(0) / 2)
}

/// What is left of the thickness inside the padding.
fn inner(bar: &BarConfig) -> i32 {
    i32::from(bar.size) - 2 * padding_of(bar)
}

/// The room across a bar for an icon: its thickness less its padding and the buttons' own.
fn room(bar: &BarConfig) -> i32 {
    (inner(bar) - 6).max(8)
}

/// The largest text whose line still fits across the bar inside this much padding of its part.
fn most_text(bar: &BarConfig, padding: i32) -> i32 {
    ((inner(bar) - 2 * padding) * 2 / 3).max(6)
}

/// Where the bar is on the screens. A layer surface is not told, so it is worked out from what it is tied to; another
/// bar's reserved room is not known here and leaves it that much off.
fn place_of(win: &ApplicationWindow) -> Option<(i32, i32)> {
    let screen = win
        .surface()
        .and_then(|s| gdk::Display::default()?.monitor_at_surface(&s))?
        .geometry();
    let along = |start, end, length, size| {
        let margin = |edge| if win.is_anchor(edge) { win.margin(edge) } else { 0 };
        place_along(
            (win.is_anchor(start), win.is_anchor(end)),
            (margin(start), margin(end)),
            length,
            size,
        )
    };
    Some((
        screen.x() + along(LayerEdge::Left, LayerEdge::Right, screen.width(), win.width()),
        screen.y() + along(LayerEdge::Top, LayerEdge::Bottom, screen.height(), win.height()),
    ))
}

/// Along one side of the screen: from the start when tied there, else from the end, else in the middle.
fn place_along(tied: (bool, bool), margin: (i32, i32), length: i32, size: i32) -> i32 {
    match tied {
        (true, _) => margin.0,
        (false, true) => length - size - margin.1,
        (false, false) => (length - size) / 2,
    }
}

#[cfg(test)]
mod place_tests {
    use super::place_along;

    #[test]
    fn a_bar_is_where_it_is_tied() {
        assert_eq!(place_along((true, true), (8, 8), 1280, 1264), 8, "full length, floating");
        assert_eq!(place_along((false, true), (0, 8), 800, 44), 748, "at the bottom, floating");
        assert_eq!(place_along((false, false), (0, 0), 1280, 320), 480, "in the middle");
    }
}

/// Keeps as much room free as the bar really takes: large text or tablet mode can make it thicker than its setting, and
/// it would then cover the edge of a maximised window.
fn reserve_real_size(win: &ApplicationWindow, horiz: bool, least: i32) {
    win.connect_realize(move |win| {
        let Some(surface) = win.surface() else { return };
        let (win, zone) = (win.downgrade(), Rc::new(Cell::new(least)));
        surface.connect_layout(move |_, width, height| {
            let real = if horiz { height } else { width }.max(least);
            if zone.replace(real) == real {
                return;
            }
            // not while the surface is being laid out
            let win = win.clone();
            glib::idle_add_local_once(move || {
                if let Some(win) = win.upgrade() {
                    win.set_exclusive_zone(real);
                }
            });
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn spawn_bar(
    app: &Application,
    cfg: &BarConfig,
    look: &LookConfig,
    monitor: Option<&gdk::Monitor>,
    on_event: Option<SurfaceEventCallback>,
    part_ctx: &PartContext,
    hide_hooks: HookList,
    held: &Rc<Cell<bool>>,
) -> (BarSurface, Option<Rc<dyn Fn()>>) {
    let horiz = is_horizontal(cfg.edge);
    let thickness = i32::from(cfg.size);

    let win = ApplicationWindow::builder()
        .application(app)
        .title(format!("zohara-bar-{}", cfg.id))
        .build();

    if horiz {
        win.set_default_height(thickness);
        if cfg.length == BarLength::Fit {
            win.set_default_width(320);
        }
    } else {
        win.set_default_width(thickness);
        if cfg.length == BarLength::Fit {
            win.set_default_height(320);
        }
    }

    win.init_layer_shell();
    win.set_namespace(Some(&format!("zohara-bar-{}", cfg.id)));
    if let Some(mon) = monitor {
        win.set_monitor(Some(mon));
    }
    win.set_layer(Layer::Top);

    let primary_edge = to_layer_edge(cfg.edge);
    win.set_anchor(primary_edge, true);

    match cfg.length {
        BarLength::Fill => {
            if horiz {
                win.set_anchor(LayerEdge::Left, true);
                win.set_anchor(LayerEdge::Right, true);
            } else {
                win.set_anchor(LayerEdge::Top, true);
                win.set_anchor(LayerEdge::Bottom, true);
            }
        }
        BarLength::Fit => match (horiz, cfg.align) {
            (true, BarAlign::Start) => win.set_anchor(LayerEdge::Left, true),
            (true, BarAlign::End) => win.set_anchor(LayerEdge::Right, true),
            (false, BarAlign::Start) => win.set_anchor(LayerEdge::Top, true),
            (false, BarAlign::End) => win.set_anchor(LayerEdge::Bottom, true),
            (_, BarAlign::Center) => {}
        },
    }

    if cfg.floating {
        let m = i32::from(cfg.margin);
        win.set_margin(primary_edge, m);
        if cfg.length == BarLength::Fill {
            if horiz {
                win.set_margin(LayerEdge::Left, m);
                win.set_margin(LayerEdge::Right, m);
            } else {
                win.set_margin(LayerEdge::Top, m);
                win.set_margin(LayerEdge::Bottom, m);
            }
        }
        win.add_css_class("floating");
    }

    // the compositor adds a floating bar's margin to the reserved room by itself
    let reserved = match cfg.visibility {
        BarVisibility::Always => thickness,
        BarVisibility::AutoHide | BarVisibility::DodgeWindows => 0,
    };
    win.set_exclusive_zone(reserved);
    if reserved > 0 {
        reserve_real_size(&win, horiz, reserved);
    }

    win.add_css_class("zohara-bar");
    win.add_css_class(&format!("zohara-bar-{}", cfg.id));
    if !horiz {
        win.add_css_class("vertical");
    }

    let content = GtkBox::new(
        if horiz {
            Orientation::Horizontal
        } else {
            Orientation::Vertical
        },
        cfg.sizes.spacing.map_or(8, i32::from),
    );
    let padding = padding_of(cfg);
    content.set_margin_top(padding);
    content.set_margin_bottom(padding);
    content.set_margin_start(padding);
    content.set_margin_end(padding);
    if horiz {
        content.set_height_request((thickness - 2 * padding).max(1));
    } else {
        content.set_width_request((thickness - 2 * padding).max(1));
    }
    win.set_child(Some(&content));
    // Populate bar content with parts from the config.
    let part_ctx = PartContext {
        sizes: cfg.sizes.clone(),
        vertical: !horiz,
        edge: Some(cfg.edge),
        room: room(cfg),
        on_window_button: part_ctx.on_window_button.clone().map(|tell| {
            let bar = win.downgrade();
            Rc::new(move |id: WindowId, at: SurfaceRect| {
                if let Some((x, y)) = bar.upgrade().and_then(|bar| place_of(&bar)) {
                    tell(id, SurfaceRect { x: at.x + x, y: at.y + y, ..at });
                }
            }) as Rc<dyn Fn(WindowId, SurfaceRect)>
        }),
        ..part_ctx.clone()
    };
    for part_spec in &cfg.part {
        let widget = build_part_with_context(part_spec, &part_ctx);
        content.append(&widget);
    }
    if shell_parts::choices::get().taskbar.centred {
        keep_in_middle(&content, !horiz);
    }

    // before the parts: the scrolled list of the task buttons takes every wheel that reaches it
    let volume = shell_parts::volume_wheel(|| shell_parts::choices::get().taskbar.wheel == BarWheel::Volume);
    volume.set_propagation_phase(gtk4::PropagationPhase::Capture);
    content.add_controller(volume);

    let blur_enabled = look.glass.blur;
    let map_cb = on_event.clone();
    let map_id = cfg.id.clone();
    win.connect_map(move |w| {
        if blur_enabled {
            apply_kwin_blur(w);
        }
        if let Some(cb) = &map_cb {
            cb(&format!("bar:mapped:{map_id}"));
        }
    });

    // what the bar menu calls when it closes with the pointer gone from an auto-hiding bar
    let menu_events = on_event.clone();
    let mut let_go: Option<std::rc::Weak<dyn Fn()>> = None;
    let (trigger_win, reveal_fn) = if cfg.visibility == BarVisibility::AutoHide {
        let (trig, hide_fn, reveal_fn) =
            setup_autohide(app, cfg, monitor, &win, on_event, Rc::clone(held));
        let_go = Some(Rc::downgrade(&hide_fn));
        hide_hooks.borrow_mut().push(hide_fn);
        (Some(trig), Some(reveal_fn))
    } else {
        let other_motion = EventControllerMotion::new();
        let hooks = Rc::clone(&hide_hooks);
        other_motion.connect_enter(move |_, _, _| {
            for hook in hooks.borrow().iter() {
                hook();
            }
        });
        win.add_controller(other_motion);
        win.present();
        (None, None)
    };
    // a right click or a held finger on the empty part of the bar opens its menu
    crate::bar_menu::attach(&content, menu_events, Rc::clone(held), let_go);

    (
        BarSurface {
            bar_win: win,
            trigger_win,
        },
        reveal_fn,
    )
}

/// How long a hiding bar stays after the pointer left it.
fn hide_after() -> Duration {
    Duration::from_millis(shell_parts::choices::get().taskbar.hide_after_ms.into())
}

fn setup_autohide(
    app: &Application,
    cfg: &BarConfig,
    monitor: Option<&gdk::Monitor>,
    bar_win: &ApplicationWindow,
    on_event: Option<SurfaceEventCallback>,
    held: Rc<Cell<bool>>,
) -> AutohideResult {
    let horiz = is_horizontal(cfg.edge);
    let trig = ApplicationWindow::builder()
        .application(app)
        .title(format!("zohara-trigger-{}", cfg.id))
        .build();

    if horiz {
        trig.set_default_height(8);
    } else {
        trig.set_default_width(8);
    }

    let trig_box = GtkBox::new(Orientation::Horizontal, 0);
    trig_box.set_hexpand(true);
    trig_box.set_vexpand(true);
    if horiz {
        trig_box.set_height_request(8);
    } else {
        trig_box.set_width_request(8);
    }
    trig.set_child(Some(&trig_box));

    trig.init_layer_shell();
    trig.set_namespace(Some(&format!("zohara-trigger-{}", cfg.id)));
    if let Some(mon) = monitor {
        trig.set_monitor(Some(mon));
    }
    trig.set_layer(Layer::Overlay);
    trig.set_exclusive_zone(0);
    trig.set_anchor(to_layer_edge(cfg.edge), true);
    if horiz {
        trig.set_anchor(LayerEdge::Left, true);
        trig.set_anchor(LayerEdge::Right, true);
    } else {
        trig.set_anchor(LayerEdge::Top, true);
        trig.set_anchor(LayerEdge::Bottom, true);
    }
    trig.add_css_class("zohara-autohide-trigger");

    // Emit event when trigger window maps so tests can wait for it.
    let trig_map_id = cfg.id.clone();
    let trig_map_cb = on_event.clone();
    trig.connect_map(move |_| {
        if let Some(cb) = &trig_map_cb {
            cb(&format!("bar:trigger-mapped:{trig_map_id}"));
        }
    });

    let held_trig = Rc::clone(&held);
    let held_bar = Rc::clone(&held);

    // Start hidden until pointer hits the edge trigger.
    bar_win.set_visible(false);
    trig.present();

    let hide_timer: Rc<RefCell<Option<SourceId>>> = Rc::new(RefCell::new(None));
    let revealed = Rc::new(Cell::new(false));

    // Trigger enter -> reveal bar immediately; Trigger leave -> schedule hide if not over bar
    let trig_motion = EventControllerMotion::new();
    trig_motion.set_propagation_phase(gtk4::PropagationPhase::Capture);
    {
        let bar = bar_win.clone();
        let timer = Rc::clone(&hide_timer);
        let rev = Rc::clone(&revealed);
        let cb = on_event.clone();
        let id = cfg.id.clone();
        trig_motion.connect_enter(move |_, _, _| {
            if let Some(src) = timer.borrow_mut().take() {
                src.remove();
            }
            if !rev.get() {
                let (bar, rev, cb, id, waiting) = (bar.clone(), Rc::clone(&rev), cb.clone(), id.clone(), Rc::clone(&timer));
                let reveal = move || {
                    rev.set(true);
                    bar.set_visible(true);
                    bar.present();
                    if let Some(cb) = &cb {
                        cb(&format!("bar:revealed:{id}"));
                    }
                };
                match shell_parts::choices::get().taskbar.show_after_ms {
                    0 => reveal(),
                    // leaving the edge before that takes the timer away
                    ms => {
                        *timer.borrow_mut() = Some(glib::timeout_add_local_once(Duration::from_millis(ms.into()), move || {
                            *waiting.borrow_mut() = None;
                            reveal();
                        }));
                    }
                }
            }
        });
    }
    {
        let bar = bar_win.clone();
        let timer = Rc::clone(&hide_timer);
        let rev = Rc::clone(&revealed);
        let cb = on_event.clone();
        let id = cfg.id.clone();
        trig_motion.connect_leave(move |_| {
            if let Some(src) = timer.borrow_mut().take() {
                src.remove();
            }
            let bar2 = bar.clone();
            let rev2 = Rc::clone(&rev);
            let cb2 = cb.clone();
            let id2 = id.clone();
            let timer2 = Rc::clone(&timer);
            let held2 = Rc::clone(&held_trig);
            let src = glib::timeout_add_local_once(hide_after(), move || {
                *timer2.borrow_mut() = None;
                if rev2.get() && !held2.get() {
                    rev2.set(false);
                    bar2.set_visible(false);
                    if let Some(cb) = &cb2 {
                        cb(&format!("bar:hiding:{id2}"));
                        cb(&format!("hidden:{id2}"));
                    }
                }
            });
            *timer.borrow_mut() = Some(src);
        });
    }
    // something dragged sends no pointer motion, only its own: the bar comes and goes the same way for it
    let trig_drag = gtk4::DropControllerMotion::new();
    {
        let motion = trig_motion.downgrade();
        trig_drag.connect_enter(move |_, x, y| {
            if let Some(motion) = motion.upgrade() {
                motion.emit_by_name::<()>("enter", &[&x, &y]);
            }
        });
        let motion = trig_motion.downgrade();
        trig_drag.connect_leave(move |_| {
            if let Some(motion) = motion.upgrade() {
                motion.emit_by_name::<()>("leave", &[]);
            }
        });
    }
    trig_box.add_controller(trig_drag);
    trig_box.add_controller(trig_motion);

    // Bar enter -> cancel hide; Bar leave -> schedule hide
    let bar_motion = EventControllerMotion::new();
    bar_motion.set_propagation_phase(gtk4::PropagationPhase::Capture);
    {
        let timer = Rc::clone(&hide_timer);
        bar_motion.connect_enter(move |_, _, _| {
            if let Some(src) = timer.borrow_mut().take() {
                src.remove();
            }
        });
    }
    {
        // weakly: the window's own controller would otherwise keep it, and its parts' timers, after a rebuild
        let bar = bar_win.downgrade();
        let timer = Rc::clone(&hide_timer);
        let rev = Rc::clone(&revealed);
        let cb = on_event.clone();
        let id = cfg.id.clone();
        bar_motion.connect_leave(move |_| {
            if let Some(src) = timer.borrow_mut().take() {
                src.remove();
            }
            let Some(bar2) = bar.upgrade() else { return };
            let rev2 = Rc::clone(&rev);
            let cb2 = cb.clone();
            let id2 = id.clone();
            let timer2 = Rc::clone(&timer);
            let held2 = Rc::clone(&held_bar);
            let src = glib::timeout_add_local_once(hide_after(), move || {
                *timer2.borrow_mut() = None;
                if rev2.get() && !held2.get() {
                    rev2.set(false);
                    bar2.set_visible(false);
                    if let Some(cb) = &cb2 {
                        cb(&format!("bar:hiding:{id2}"));
                        cb(&format!("hidden:{id2}"));
                    }
                }
            });
            *timer.borrow_mut() = Some(src);
        });
    }
    let bar_drag = gtk4::DropControllerMotion::new();
    {
        let motion = bar_motion.downgrade();
        bar_drag.connect_enter(move |_, x, y| {
            if let Some(motion) = motion.upgrade() {
                motion.emit_by_name::<()>("enter", &[&x, &y]);
            }
        });
        let motion = bar_motion.downgrade();
        bar_drag.connect_leave(move |_| {
            if let Some(motion) = motion.upgrade() {
                motion.emit_by_name::<()>("leave", &[]);
            }
        });
    }
    bar_win.add_controller(bar_drag);
    bar_win.add_controller(bar_motion);

    let bar_for_hook = bar_win.clone();
    let timer_for_hook = Rc::clone(&hide_timer);
    let rev_for_hook = Rc::clone(&revealed);
    let id_for_hook = cfg.id.clone();
    // Clone on_event for reveal_fn before moving it into hide_fn.
    let reveal_cb = on_event.clone();
    let hide_fn: Rc<dyn Fn()> = Rc::new(move || {
        if let Some(src) = timer_for_hook.borrow_mut().take() {
            src.remove();
        }
        if rev_for_hook.get() && !held.get() {
            rev_for_hook.set(false);
            bar_for_hook.set_visible(false);
            if let Some(cb) = &on_event {
                cb(&format!("bar:hiding:{id_for_hook}"));
                cb(&format!("hidden:{id_for_hook}"));
            }
        }
    });

    // Reveal fn: programmatically reveal the bar (used by S5 bar-menu coordination).
    let bar_for_reveal = bar_win.clone();
    let rev_for_reveal = Rc::clone(&revealed);
    let timer_for_reveal = Rc::clone(&hide_timer);
    let reveal_id = cfg.id.clone();
    let reveal_fn: Rc<dyn Fn()> = Rc::new(move || {
        if let Some(src) = timer_for_reveal.borrow_mut().take() {
            src.remove();
        }
        if !rev_for_reveal.get() {
            rev_for_reveal.set(true);
            bar_for_reveal.set_visible(true);
            bar_for_reveal.present();
            if let Some(cb) = &reveal_cb {
                cb(&format!("bar:revealed:{reveal_id}"));
            }
        }
    });

    (trig, hide_fn, reveal_fn)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preset() -> shell_model::preset::Preset {
        preset::parse(
            r##"
schema = 1
[meta]
id = "t"
name = "T"
author = "T"
description = "T"
[look]
mode = "dark"
accent = "#4c8dff"
icons = "x"
motion = 1.0
[look.font]
family = "x"
size = 10
[look.glass]
opacity = 0.5
blur = false
radius = 14
[windows]
buttons = "right"
button_style = "round"
corner_radius = 10
open_animation = "scale"
minimize_animation = "squash"
tiling = "off"
gap = 8
[launcher]
style = "grid"
width = 720
recommended = true
[[bar]]
id = "low"
screen = "primary"
edge = "bottom"
size = 40
length = "fill"
align = "center"
floating = true
margin = 8
visibility = "always"
[bar.sizes]
text = 13
radius = 20
padding = 6
icon = 90
[bar.sizes.part.clock]
text = 18
padding = 3
[[bar]]
id = "side"
screen = "primary"
edge = "left"
size = 64
length = "fill"
align = "center"
floating = false
margin = 0
visibility = "always"
"##,
        )
        .unwrap()
    }

    #[test]
    fn a_bar_grows_with_a_larger_text_and_keeps_its_size_for_a_smaller_one() {
        let mut bar = preset().bar.remove(0);
        bar.size = 40;
        assert_eq!(grown_bar(&bar, 1.0).size, 40);
        assert_eq!(grown_bar(&bar, 1.5).size, 60);
        assert_eq!(grown_bar(&bar, 2.0).size, 80);
        assert_eq!(grown_bar(&bar, 0.8).size, 40);
    }

    #[test]
    fn text_sizes_are_written_in_points_so_that_they_follow_the_text_size() {
        assert_eq!(font_size(20), "15pt");
        assert_eq!(font_size(13), "9.75pt");
    }

    #[test]
    fn each_bar_gets_only_its_own_sizes() {
        let p = preset();
        let css = bar_css(&p.look, &p.bar);
        assert!(
            css.contains("window.zohara-bar.zohara-bar-low { font-size: 9.75pt; }"),
            "{css}"
        );
        assert!(css.contains("window.zohara-bar.zohara-bar-low.floating { border-radius: 20px; }"));
        // 18 asked for; the bar's and the part's padding leave room for 14
        assert!(
            css.contains(
                "window.zohara-bar.zohara-bar-low .zohara-part-clock { font-size: 10.5pt; }"
            )
        );
        assert!(
            css.contains("window.zohara-bar.zohara-bar-low .zohara-part-clock { padding: 3px; }")
        );
        assert!(
            !css.contains("zohara-bar-side ") && !css.contains("zohara-bar-side {"),
            "{css}"
        );
    }

    #[test]
    fn no_size_makes_a_bar_thicker_than_it_is() {
        let mut p = preset();
        let bar = &mut p.bar[0];
        (bar.size, bar.sizes.padding, bar.sizes.text) = (24, Some(32), Some(48));
        assert_eq!(
            (padding_of(bar), inner(bar), room(bar), most_text(bar, 0)),
            (0, 24, 18, 16)
        );
        let css = bar_css(&p.look, &p.bar);
        assert!(
            css.contains("window.zohara-bar.zohara-bar-low { font-size: 12pt; }"),
            "{css}"
        );
        assert!(css.contains(".zohara-part-clock { padding: 3px; }"));
        // 40 across, a part padded by 12: its text may be 10 at most, also when the bar's text is what is set
        let mut p = preset();
        p.bar[0].size = 40;
        p.bar[0].sizes.padding = Some(0);
        p.bar[0].sizes.text = Some(30);
        let clock = p.bar[0].sizes.part.get_mut("clock").unwrap();
        (clock.padding, clock.text) = (Some(12), None);
        let css = bar_css(&p.look, &p.bar);
        assert!(
            css.contains(".zohara-part-clock { font-size: 7.5pt; }"),
            "{css}"
        );
    }

    #[test]
    fn the_task_menu_rings_what_enter_will_press() {
        let p = preset();
        let ring = format!("popover.zohara-task-menu button:focus {{ outline: 2px solid {};", p.look.accent);
        assert!(bar_css(&p.look, &p.bar).contains(&ring));
    }

    #[test]
    fn the_long_pill_is_the_only_mark_of_the_window_in_use() {
        let p = preset();
        let css = bar_css(&p.look, &p.bar);
        assert!(css.contains(".zohara-task-run {"), "{css}");
        assert!(!css.contains("zohara-task-active"), "{css}");
    }

    #[test]
    fn an_icon_is_never_larger_than_the_room_inside_its_bar() {
        let p = preset();
        // 40 thick, 6 padding on both sides, 6 for the button
        assert_eq!(room(&p.bar[0]), 22);
        assert!(
            bar_css(&p.look, &p.bar).contains(".zohara-part-launcher-button { font-size: 16.5pt;")
        );
    }
}

#[cfg(test)]
mod progress_style_tests {
    use super::*;

    #[test]
    #[ignore = "needs a display (xvfb in the build container)"]
    fn a_progress_line_takes_no_room_of_its_own() {
        gtk4::init().expect("a display");
        let preset = preset::parse(include_str!("../../../compositor/vm/guest/session.toml"))
            .expect("the test preset");
        let css = CssProvider::new();
        css.load_from_string(&bar_css(&preset.look, &preset.bar));
        gtk4::style_context_add_provider_for_display(
            &gtk4::gdk::Display::default().expect("a display"),
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        let window = gtk4::Window::new();
        window.add_css_class("zohara-bar");
        let line = gtk4::ProgressBar::new();
        line.add_css_class("zohara-task-progress");
        window.set_child(Some(&line));
        let least = line.measure(gtk4::Orientation::Horizontal, -1).0;
        assert!(least <= 16, "the line asks for {least} points and would spill over its button");
    }
}
