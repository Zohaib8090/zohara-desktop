//! Start menu widget implementing START-HERE.md section 6 behaviour:
//! search at top, pinned apps, recommended apps, category folders (3 apps
//! launch straight from the tile, rest open the folder), user/settings/power
//! at bottom (power actions are reported to the callback).

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::{Rc, Weak};

use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, Button, FlowBox, GestureClick, Label, Orientation, Popover, ScrolledWindow,
    SearchEntry, SelectionMode, Widget, EventSequenceState, GestureLongPress};
use shell_adapter::{AppEntry, AppsService};
use shell_model::AppId;
use shell_model::preset::LauncherConfig;
use shell_model::{search, settings_pages};
use shell_services::app_use;
use shell_services::apps::command_exists_in_path;
use shell_services::running;
use shell_services::start_pins::StartPins;
use ui_sizes::MenuSizes;

use crate::icons;

pub type PartEventCallback = Rc<dyn Fn(&str)>;

/// Slot that holds a refresh closure; set once after widget creation.
type Slot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
/// What buttons keep of it: only a weak hold, or the menu would keep itself alive for ever.
type RefreshSlot = Weak<RefCell<Option<Rc<dyn Fn()>>>>;

fn redraw(slot: &RefreshSlot) {
    let refresh = slot.upgrade().and_then(|s| s.borrow().clone());
    if let Some(refresh) = refresh {
        refresh();
    }
}

/// The sizes the menu is drawn with, each the preset's own where set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sizes {
    icon: i32,
    columns: u32,
    spacing: i32,
    /// Category tiles on one line: more where the menu is wide enough to read their names.
    folders: u32,
}

impl From<&MenuSizes> for Sizes {
    fn from(set: &MenuSizes) -> Self {
        Self {
            icon: set.icon.map_or(32, i32::from),
            columns: set.columns.map_or(4, u32::from),
            spacing: set.spacing.map_or(10, i32::from),
            folders: 2,
        }
    }
}

/// How a program is shown: a tile (picture over name) or a row (picture beside name).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    Tile,
    Row,
}

/// Handle to control a live Start menu widget (from UI, keyboard, or test FIFO).
#[derive(Clone)]
pub struct StartMenuHandle {
    root: GtkBox,
    search_entry: SearchEntry,
    apps_service: Rc<dyn AppsService>,
    pinned: Rc<StartPins>,
    open_folder: Rc<RefCell<Option<String>>>,
    all_apps: Rc<RefCell<bool>>,
    body: GtkBox,
    scroll: ScrolledWindow,
    query: Rc<RefCell<String>>,
    on_event: Option<PartEventCallback>,
    on_close: Option<Rc<dyn Fn()>>,
    refresh_fn: Rc<dyn Fn()>,
    /// The menu's own hold on its refresh.
    _slot: Slot,
}

impl StartMenuHandle {
    /// Root GTK widget of the Start menu card.
    pub fn widget(&self) -> &GtkBox {
        &self.root
    }

    /// Focus the search entry when the menu opens.
    pub fn focus_search(&self) {
        self.search_entry.grab_focus();
    }

    /// The search box, which takes the Escape key for itself.
    pub fn search_entry(&self) -> &SearchEntry {
        &self.search_entry
    }

    /// Back to how a freshly opened menu looks: nothing searched for, no folder open.
    pub fn reset(&self) {
        self.search_entry.set_text("");
        self.query.borrow_mut().clear();
        *self.open_folder.borrow_mut() = None;
        *self.all_apps.borrow_mut() = false;
        (self.refresh_fn)();
    }

    /// Set the search query programmatically.
    pub fn set_search(&self, text: &str) {
        self.search_entry.set_text(text);
        *self.query.borrow_mut() = text.to_owned();
        if let Some(cb) = &self.on_event {
            cb(&format!("search:{text}"));
        }
        (self.refresh_fn)();
    }

    /// Toggle or ensure an app is pinned.
    pub fn pin_app(&self, app_id: &str) {
        let id = AppId::from(app_id);
        if self.pinned.set(&id, true)
            && let Some(cb) = &self.on_event
        {
            cb(&format!("pinned:{app_id}"));
        }
        (self.refresh_fn)();
    }

    /// Open a category folder view.
    pub fn open_folder(&self, category: &str) {
        *self.open_folder.borrow_mut() = Some(category.to_owned());
        *self.all_apps.borrow_mut() = false;
        if let Some(cb) = &self.on_event {
            cb(&format!("folder:{category}"));
        }
        (self.refresh_fn)();
    }

    /// Open the list of every program, A to Z.
    pub fn open_all_apps(&self) {
        *self.open_folder.borrow_mut() = None;
        *self.all_apps.borrow_mut() = true;
        if let Some(cb) = &self.on_event {
            cb("all-apps:open");
        }
        (self.refresh_fn)();
        start_of_all_apps(&self.body, Some(&self.scroll));
    }

    /// Launch an app by id via `AppsService`.
    pub fn launch_app(&self, app_id: &str) {
        launch(&*self.apps_service, &AppId::from(app_id), &self.on_event, &self.on_close);
    }

    /// Trigger a power action (`sleep`, `restart`, `shutdown`, `logout`, `lock`).
    pub fn trigger_power(&self, action: &str) {
        if let Some(cb) = &self.on_event {
            cb(&format!("power:{action}"));
        }
    }
}

/// Build the Start menu widget and return its `StartMenuHandle`. `pinned` are the pins, which outlast the menu.
pub fn build_start_menu(
    cfg: &LauncherConfig,
    set: &MenuSizes,
    apps_service: Rc<dyn AppsService>,
    pinned: Rc<StartPins>,
    on_event: Option<PartEventCallback>,
    on_close: Option<Rc<dyn Fn()>>,
) -> StartMenuHandle {
    let wanted = Sizes::from(set);
    // no more tiles on a line than fit beside each other at this width
    let fit = u32::try_from((i32::from(cfg.width) - 60) / (wanted.icon + 40))
        .unwrap_or(1)
        .max(1);
    let sizes = Sizes {
        folders: if cfg.width >= 700 { 3 } else { 2 },
        columns: wanted.columns.min(fit),
        ..wanted
    };
    let root = GtkBox::new(Orientation::Vertical, sizes.spacing);
    root.add_css_class("zohara-start-menu");
    root.set_width_request(i32::from(cfg.width.max(320)));
    root.set_height_request(set.height.map_or(520, i32::from));
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(12);
    root.set_margin_end(12);

    let search_entry = SearchEntry::new();
    search_entry.set_placeholder_text(Some("Search apps..."));
    search_entry.add_css_class("zohara-menu-search");
    root.append(&search_entry);

    let body = GtkBox::new(Orientation::Vertical, sizes.spacing);
    body.set_vexpand(true);
    let scroll = ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_child(Some(&body));
    root.append(&scroll);

    let open_folder: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let all_apps: Rc<RefCell<bool>> = Rc::new(RefCell::new(false));
    let query: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let slot: Slot = Rc::new(RefCell::new(None));
    let refresh_slot: RefreshSlot = Rc::downgrade(&slot);

    let show_recommended = cfg.recommended;
    let offer_emoji = cfg.emoji;
    let end_programs = cfg.end_programs;
    let engine = cfg.web_search.clone();
    let links: Rc<[String]> = cfg.links.as_slice().into();
    // where the programs' start counts are kept; none when the preset says not to
    let record = cfg.rank_by_use.then(app_use::default_path).flatten();
    let on_event = match record.clone() {
        Some(record) => Some(counting(record, on_event)),
        None => on_event,
    };
    // asked once when the menu is built, not at every letter
    let has_settings = command_exists_in_path("zohara-settings", std::env::var_os("PATH").as_deref());

    let refresh_fn: Rc<dyn Fn()> = {
        let body = body.clone();
        let apps_service = Rc::clone(&apps_service);
        let pinned = Rc::clone(&pinned);
        let open_folder = Rc::clone(&open_folder);
        let all_apps = Rc::clone(&all_apps);
        let scroll = scroll.downgrade();
        let query = Rc::clone(&query);
        let on_event = on_event.clone();
        let on_close = on_close.clone();
        let refresh_slot = refresh_slot.clone();
        let record = record.clone();
        let (engine, links) = (engine.clone(), Rc::clone(&links));

        Rc::new(move || {
            clear_box(&body);
            let apps = apps_service.list_apps();
            let q = query.borrow().trim().to_ascii_lowercase();
            let current_folder = open_folder.borrow().clone();
            let answer = shell_model::calc::answer(query.borrow().trim());

            if !q.is_empty() {
                if let Some(text) = &answer {
                    let row = Label::new(Some(&format!("= {text}    Enter copies it")));
                    row.set_xalign(0.0);
                    row.set_selectable(true);
                    row.add_css_class("zohara-menu-sum");
                    body.append(&row);
                }
                let typed = query.borrow().trim().to_owned();
                // a word of the person's own is what they asked for: it stands first
                let link = shell_model::links::quicklink(&links, &typed);
                let has_link = link.is_some();
                if let Some(link) = link {
                    let text = match link.rest.as_str() {
                        "" => format!("Open {}", link.word),
                        rest => format!("{}: {rest}", link.word),
                    };
                    body.append(&link_row(&text, link.url, &on_event, &on_close));
                }
                let running = match to_end(&typed) {
                    Some(name) if end_programs && !has_link => running::matching(name),
                    _ => Vec::new(),
                };
                for program in running.iter().take(END_MOST) {
                    body.append(&end_row(program, &on_event, &on_close));
                }
                let title = Label::new(Some("Search Results"));
                title.set_xalign(0.0);
                title.add_css_class("zohara-menu-section");
                body.append(&title);

                let uses = record.as_deref().map(app_use::load).unwrap_or_default();
                let filtered = found(apps, &q, &uses);
                let pages = if has_settings { settings_pages::find(&q) } else { Vec::new() };
                let pages_first = only_a_slip(&filtered, &q);
                if pages_first {
                    for page in &pages {
                        body.append(&settings_row(page, &on_event, &on_close));
                    }
                }
                body.append(&build_app_grid(
                    sizes,
                    &filtered,
                    &apps_service,
                    &pinned,
                    &on_event,
                    &on_close,
                    &refresh_slot,
                ));
                if !pages_first {
                    for page in &pages {
                        body.append(&settings_row(page, &on_event, &on_close));
                    }
                }
                let emoji = if offer_emoji { shell_model::emoji::suggest(&q, EMOJI_MOST) } else { Vec::new() };
                if filtered.is_empty()
                    && pages.is_empty()
                    && answer.is_none()
                    && !has_link
                    && running.is_empty()
                    && let Some((name, url)) = shell_model::links::search(&engine, &typed)
                {
                    body.append(&link_row(&format!("Search {name} for “{typed}”"), url, &on_event, &on_close));
                }
                if !emoji.is_empty() {
                    body.append(&emoji_row(&emoji, &on_close));
                }
                if !uses.is_empty()
                    && let Some(record) = record.clone()
                {
                    let forget = Button::with_label("Forget what I use");
                    forget.set_halign(gtk4::Align::End);
                    forget.set_has_frame(false);
                    forget.add_css_class("zohara-menu-forget");
                    let rs = refresh_slot.clone();
                    forget.connect_clicked(move |_| {
                        if let Err(err) = app_use::clear(&record) {
                            eprintln!("shell-parts: the record of use was not cleared: {err}");
                        }
                        // the button goes with the list, so only after its click is done
                        let rs = rs.clone();
                        gtk4::glib::idle_add_local_once(move || redraw(&rs));
                    });
                    body.append(&forget);
                }
                return;
            }

            if let Some(folder_name) = current_folder {
                let header = GtkBox::new(Orientation::Horizontal, 8);
                let back_btn = Button::with_label("← Back");
                let folder_ref = Rc::clone(&open_folder);
                header.append(&back_btn);
                let title = Label::new(Some(&folder_name));
                title.add_css_class("zohara-menu-section");
                header.append(&title);
                body.append(&header);

                let folder_apps: Vec<AppEntry> = apps
                    .into_iter()
                    .filter(|a| primary_category(a) == folder_name)
                    .collect();
                body.append(&build_app_grid(
                    sizes,
                    &folder_apps,
                    &apps_service,
                    &pinned,
                    &on_event,
                    &on_close,
                    &refresh_slot,
                ));

                let rs = refresh_slot.clone();
                back_btn.connect_clicked(move |_| {
                    *folder_ref.borrow_mut() = None;
                    redraw(&rs);
                });
                return;
            }

            if *all_apps.borrow() {
                render_all_apps(
                    sizes,
                    &body,
                    &scroll,
                    &apps_service,
                    &pinned,
                    &all_apps,
                    &on_event,
                    &on_close,
                    &refresh_slot,
                );
                return;
            }

            render_main_sections(
                sizes,
                &body,
                &scroll,
                &apps_service,
                &pinned,
                &open_folder,
                &all_apps,
                // `None`: no Recommended row
                show_recommended.then(|| record.as_deref().map(app_use::ranked).unwrap_or_default()),
                &on_event,
                &on_close,
                &refresh_slot,
            );
        })
    };

    *slot.borrow_mut() = Some(Rc::clone(&refresh_fn));
    (refresh_fn)();

    // Enter copies the answer to a sum, when there is one, and starts the first program found otherwise. Both are worked
    // out from what the box says now: the search itself is told of a change only a moment later, and would give the
    // answer to what was typed before
    {
        let apps_service = Rc::clone(&apps_service);
        let (on_event, on_close) = (on_event.clone(), on_close.clone());
        let record = record.clone();
        let (engine, links) = (engine.clone(), Rc::clone(&links));
        search_entry.connect_activate(move |entry| {
            let text = entry.text().trim().to_owned();
            if let Some(answer) = shell_model::calc::answer(&text) {
                if let Some(display) = gtk4::gdk::Display::default() {
                    display.clipboard().set_text(&answer);
                }
                return;
            }
            if text.is_empty() {
                return;
            }
            if let Some(link) = shell_model::links::quicklink(&links, &text) {
                open_address(&link.url, &on_event, &on_close);
                return;
            }
            // the first of the programs listed for `kill name`
            if end_programs
                && let Some(name) = to_end(&text)
                && let Some(first) = running::matching(name).first()
            {
                ask_to_end(&first.name, &on_event, &on_close);
                return;
            }
            let typed = text.to_ascii_lowercase();
            let uses = record.as_deref().map(app_use::load).unwrap_or_default();
            let apps = found(apps_service.list_apps(), &typed, &uses);
            // the first of the list as it is shown
            if has_settings && only_a_slip(&apps, &typed) && let Some(page) = settings_pages::find(&typed).first() {
                open_page(page, &on_event, &on_close);
            } else if let Some(first) = apps.first() {
                launch(&*apps_service, &first.id, &on_event, &on_close);
            } else if offer_emoji
                && settings_pages::find(&typed).is_empty()
                && let Some(first) = shell_model::emoji::suggest(&typed, 1).first()
            {
                // nothing else was found: Enter takes the first emoji
                copy_and_close(first.glyph, &on_close);
            } else if settings_pages::find(&typed).is_empty()
                && let Some((_, url)) = shell_model::links::search(&engine, &text)
            {
                open_address(&url, &on_event, &on_close);
            }
        });
    }

    // Down goes from the search box into what was found, where the arrows move and Enter starts
    {
        let down = gtk4::EventControllerKey::new();
        down.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let body = body.downgrade();
        down.connect_key_pressed(move |_, key, _, _| {
            let first = body.upgrade().and_then(|body| first_button(body.upcast_ref()));
            match first {
                Some(button) if key == gtk4::gdk::Key::Down => {
                    // in a grid the grid itself gives its first cell the focus: a cell that only grabs it leaves the
                    // grid without a place to move from, and the arrows then do nothing
                    match button.parent().and_then(|cell| cell.parent()).filter(|grid| grid.is::<FlowBox>()) {
                        Some(grid) => grid.child_focus(gtk4::DirectionType::TabForward),
                        None => button.grab_focus(),
                    };
                    gtk4::glib::Propagation::Stop
                }
                _ => gtk4::glib::Propagation::Proceed,
            }
        });
        search_entry.add_controller(down);
    }

    // Live search typing
    {
        let q_ref = Rc::clone(&query);
        let ev_ref = on_event.clone();
        let refresh = Rc::clone(&refresh_fn);
        search_entry.connect_search_changed(move |entry| {
            let text = entry.text().to_string();
            *q_ref.borrow_mut() = text.clone();
            if let Some(cb) = &ev_ref {
                cb(&format!("search:{text}"));
            }
            refresh();
        });
    }

    // Bottom footer: user, Settings, Power
    let footer = GtkBox::new(Orientation::Horizontal, 8);
    footer.add_css_class("zohara-menu-footer");

    let user = std::env::var("USER").unwrap_or_else(|_| "User".to_owned());
    let user_lbl = Label::new(Some(&user));
    user_lbl.set_hexpand(true);
    user_lbl.set_xalign(0.0);
    footer.append(&user_lbl);

    let settings_btn = Button::with_label("Settings");
    {
        let ev = on_event.clone();
        settings_btn.connect_clicked(move |_| {
            if let Some(cb) = &ev {
                cb("settings:open");
            }
        });
    }
    footer.append(&settings_btn);

    let power_btn = Button::with_label("Power");
    let power_pop = Popover::new();
    power_pop.set_parent(&power_btn);
    let power_box = GtkBox::new(Orientation::Vertical, 4);
    // shown by the button below where `logind` has them: its answer may not be in yet while the menu is built
    let mut hibernate = None;
    let mut firmware = None;
    // the first press on the firmware entry only asks; opening the list again forgets it
    let asked = Rc::new(std::cell::Cell::new(false));
    for (label, action) in [
        ("Sleep", "sleep"),
        ("Hibernate", "hibernate"),
        (FIRMWARE, "restart-firmware"),
        ("Restart", "restart"),
        ("Shut down", "shutdown"),
        ("Log out", "logout"),
        ("Lock", "lock"),
        ("Switch user", "switch-user"),
    ] {
        // only where there is someone to switch to
        if action == "switch-user" && !shell_services::logind::can_switch_user() {
            continue;
        }
        let act_btn = Button::with_label(label);
        let ev = on_event.clone();
        let pop = power_pop.clone();
        let close = on_close.clone();
        let asked = Rc::clone(&asked);
        act_btn.connect_clicked(move |button| {
            // a restart into the firmware asks first, as in the power menu: the same button, pressed once more
            if action == "restart-firmware" && !asked.replace(true) {
                button.set_label("Really restart to firmware?");
                button.set_sensitive(false);
                let button = button.clone();
                gtk4::glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
                    button.set_sensitive(true);
                    // the keyboard left a button that could not be pressed
                    button.grab_focus();
                });
                return;
            }
            asked.set(false);
            pop.popdown();
            // the menu goes first: a lock or a sleep must not find it still open afterwards
            if let Some(close) = &close {
                close();
            }
            if let Some(cb) = &ev {
                // what ends the session is asked about first, in a box of its own
                match action {
                    "restart" | "shutdown" | "logout" => cb(&format!("power-ask:{action}")),
                    _ => cb(&format!("power:{action}")),
                }
            }
        });
        power_box.append(&act_btn);
        match action {
            "hibernate" => hibernate = Some(act_btn),
            "restart-firmware" => firmware = Some(act_btn),
            _ => {}
        }
    }
    power_pop.set_child(Some(&power_box));
    power_btn.connect_clicked(move |_| {
        asked.set(false);
        let can = shell_services::logind::can();
        if let Some(button) = &hibernate {
            button.set_visible(can.hibernate);
        }
        if let Some(button) = &firmware {
            button.set_visible(can.firmware);
            button.set_label(FIRMWARE);
        }
        power_pop.popup();
    });
    footer.append(&power_btn);

    root.append(&footer);

    StartMenuHandle {
        root,
        search_entry,
        apps_service,
        pinned,
        open_folder,
        all_apps,
        body,
        scroll,
        query,
        on_event,
        on_close,
        refresh_fn,
        _slot: slot,
    }
}

const FIRMWARE: &str = "Restart to firmware settings";

/// Starts a program and closes the menu; a start that fails leaves the menu open.
fn launch(apps: &dyn AppsService, id: &AppId, on_event: &Option<PartEventCallback>, on_close: &Option<Rc<dyn Fn()>>) {
    if let Err(err) = crate::launch::start(apps, id, false) {
        eprintln!("shell-parts: launch {} failed: {err}", id.0);
        return;
    }
    if let Some(cb) = on_event {
        cb(&format!("launched:{}", id.0));
    }
    if let Some(close) = on_close {
        close();
    }
}

/// Passes events on, counting each program the menu started.
fn counting(record: std::path::PathBuf, then: Option<PartEventCallback>) -> PartEventCallback {
    Rc::new(move |event: &str| {
        if let Some(id) = event.strip_prefix("launched:")
            && let Err(err) = app_use::bump(&record, id)
        {
            eprintln!("shell-parts: the start was not recorded: {err}");
        }
        if let Some(then) = &then {
            then(event);
        }
    })
}

/// Closes the menu and asks for a page of Settings.
fn open_page(page: &str, on_event: &Option<PartEventCallback>, on_close: &Option<Rc<dyn Fn()>>) {
    if let Some(close) = on_close {
        close();
    }
    if let Some(cb) = on_event {
        cb(&format!("settings:page:{page}"));
    }
}

/// A search result that opens a page of Settings.
fn settings_row(page: &'static str, on_event: &Option<PartEventCallback>, on_close: &Option<Rc<dyn Fn()>>) -> Button {
    let text = Label::new(Some(&format!("Settings: {page}")));
    text.set_xalign(0.0);
    let row = Button::new();
    row.set_child(Some(&text));
    row.add_css_class("zohara-app-btn");
    let (on_event, on_close) = (on_event.clone(), on_close.clone());
    row.connect_clicked(move |_| open_page(page, &on_event, &on_close));
    row
}

/// Closes the menu and asks for a web address to be opened.
fn open_address(url: &str, on_event: &Option<PartEventCallback>, on_close: &Option<Rc<dyn Fn()>>) {
    if let Some(close) = on_close {
        close();
    }
    if let Some(cb) = on_event {
        cb(&format!("url:{url}"));
    }
}

/// A search result that opens a web address.
fn link_row(label: &str, url: String, on_event: &Option<PartEventCallback>, on_close: &Option<Rc<dyn Fn()>>) -> Button {
    let text = Label::new(Some(label));
    text.set_xalign(0.0);
    text.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    let row = Button::new();
    row.set_child(Some(&text));
    row.set_tooltip_text(Some(&url));
    row.add_css_class("zohara-app-btn");
    let (on_event, on_close) = (on_event.clone(), on_close.clone());
    row.connect_clicked(move |_| open_address(&url, &on_event, &on_close));
    row
}

/// The most programs listed for `kill name`.
const END_MOST: usize = 6;

/// The name in `kill name`.
fn to_end(typed: &str) -> Option<&str> {
    let (word, name) = typed.split_once(char::is_whitespace)?;
    word.eq_ignore_ascii_case("kill").then(|| name.trim()).filter(|name| !name.is_empty())
}

/// Closes the menu and asks for a program to be ended.
fn ask_to_end(name: &str, on_event: &Option<PartEventCallback>, on_close: &Option<Rc<dyn Fn()>>) {
    if let Some(close) = on_close {
        close();
    }
    if let Some(cb) = on_event {
        cb(&format!("end:{name}"));
    }
}

/// A search result that ends a running program.
fn end_row(program: &running::Program, on_event: &Option<PartEventCallback>, on_close: &Option<Rc<dyn Fn()>>) -> Button {
    let text = match program.pids.len() {
        1 => format!("End {}", program.name),
        n => format!("End {} ({n} processes)", program.name),
    };
    let text = Label::new(Some(&text));
    text.set_xalign(0.0);
    text.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    let row = Button::new();
    row.set_child(Some(&text));
    row.add_css_class("zohara-app-btn");
    let (name, on_event, on_close) = (program.name.clone(), on_event.clone(), on_close.clone());
    row.connect_clicked(move |_| ask_to_end(&name, &on_event, &on_close));
    row
}

/// Emoji offered under the search results, on one line.
const EMOJI_MOST: usize = 8;

fn copy_and_close(text: &str, on_close: &Option<Rc<dyn Fn()>>) {
    if let Some(display) = gtk4::gdk::Display::default() {
        display.clipboard().set_text(text);
    }
    if let Some(close) = on_close {
        close();
    }
}

/// The emoji found by a search: pressing one copies it.
fn emoji_row(found: &[&'static shell_model::emoji::Emoji], on_close: &Option<Rc<dyn Fn()>>) -> GtkBox {
    let column = GtkBox::new(Orientation::Vertical, 4);
    let title = Label::new(Some("Emoji (press to copy)"));
    title.set_xalign(0.0);
    title.add_css_class("zohara-menu-section");
    column.append(&title);
    let row = GtkBox::new(Orientation::Horizontal, 4);
    for emoji in found {
        let button = Button::with_label(emoji.glyph);
        button.set_has_frame(false);
        button.set_tooltip_text(Some(emoji.name));
        button.add_css_class("zohara-menu-emoji");
        let (glyph, on_close) = (emoji.glyph, on_close.clone());
        button.connect_clicked(move |_| copy_and_close(glyph, &on_close));
        row.append(&button);
    }
    column.append(&row);
    column
}

/// The first button under `widget`, in the order shown. "Forget what I use" is not one of the results: with nothing
/// found, Down and Enter must not press it.
fn first_button(widget: &Widget) -> Option<Button> {
    if let Some(button) = widget.downcast_ref::<Button>() {
        return Some(button.clone()).filter(|b| !b.has_css_class("zohara-menu-forget"));
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        if let Some(found) = first_button(&c) {
            return Some(found);
        }
        child = c.next_sibling();
    }
    None
}

/// The programs matching `query` (in small letters), the likeliest first (`search::match_rank`); among those alike the
/// ones started more often from here, and then as they came.
pub fn found(apps: Vec<AppEntry>, query: &str, uses: &HashMap<String, u32>) -> Vec<AppEntry> {
    let mut ranked: Vec<(u8, AppEntry)> =
        apps.into_iter().filter_map(|app| Some((search::match_rank(&app.name, &app.id.0, query)?, app))).collect();
    ranked.sort_by_key(|(rank, app)| search::order(*rank, uses.get(&app.id.0).copied().unwrap_or(0)));
    ranked.into_iter().map(|(_, app)| app).collect()
}

/// Whether no program matches `query` as it was typed: none at all, or only with a typing slip forgiven. A Settings page
/// that does match goes before those.
fn only_a_slip(found: &[AppEntry], query: &str) -> bool {
    found.first().and_then(|app| search::match_rank(&app.name, &app.id.0, query)).is_none_or(|rank| rank >= search::SLIPS)
}

fn clear_box(bx: &GtkBox) {
    while let Some(child) = bx.first_child() {
        bx.remove(&child);
    }
}

fn primary_category(app: &AppEntry) -> String {
    app.categories
        .first()
        .cloned()
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| "Other".to_owned())
}

/// The installed programs of these ids, in the ids' order.
fn entries_of(ids: &[AppId], apps: &[AppEntry]) -> Vec<AppEntry> {
    ids.iter()
        .filter_map(|id| apps.iter().find(|a| a.id == *id))
        .cloned()
        .collect()
}

/// What "Recommended" shows: the first `room` of the suggested programs that are installed and not pinned just above.
fn recommended(suggested: &[AppId], pinned: &[AppId], apps: &[AppEntry], room: usize) -> Vec<AppEntry> {
    let mut found = entries_of(suggested, apps);
    let mut seen: Vec<&AppId> = pinned.iter().collect();
    found.retain(|a| {
        let new = !seen.contains(&&a.id);
        if new && let Some(id) = suggested.iter().find(|id| **id == a.id) {
            seen.push(id);
        }
        new
    });
    found.truncate(room);
    found
}

#[allow(clippy::too_many_arguments)]
fn render_main_sections(
    sizes: Sizes,
    body: &GtkBox,
    scroll: &gtk4::glib::WeakRef<ScrolledWindow>,
    apps_service: &Rc<dyn AppsService>,
    pinned: &Rc<StartPins>,
    open_folder: &Rc<RefCell<Option<String>>>,
    all_apps: &Rc<RefCell<bool>>,
    used: Option<Vec<String>>,
    on_event: &Option<PartEventCallback>,
    on_close: &Option<Rc<dyn Fn()>>,
    refresh_slot: &RefreshSlot,
) {
    let apps = apps_service.list_apps();

    // Pinned section
    let pinned_title = Label::new(Some("Pinned"));
    pinned_title.set_xalign(0.0);
    pinned_title.add_css_class("zohara-menu-section");
    body.append(&pinned_title);

    let pinned_ids = pinned.list();
    let pinned_apps = entries_of(&pinned_ids, &apps);

    if pinned_apps.is_empty() {
        let empty = Label::new(Some("Right-click any app to pin"));
        empty.set_xalign(0.0);
        body.append(&empty);
    } else {
        body.append(&build_app_grid(
            sizes,
            &pinned_apps,
            apps_service,
            pinned,
            on_event,
            on_close,
            refresh_slot,
        ));
    }

    // Recommended section
    let rec_apps = match used {
        Some(used) => {
            // the programs started from the menu first, then those added to the computer last
            let mut suggested: Vec<AppId> = used.iter().map(|id| AppId::from(id.as_str())).collect();
            suggested.extend(apps_service.suggested());
            recommended(&suggested, &pinned_ids, &apps, sizes.columns as usize)
        }
        None => Vec::new(),
    };
    if !rec_apps.is_empty() {
        let rec_title = Label::new(Some("Recommended"));
        rec_title.set_xalign(0.0);
        rec_title.add_css_class("zohara-menu-section");
        body.append(&rec_title);

        body.append(&build_app_grid(
            sizes,
            &rec_apps,
            apps_service,
            pinned,
            on_event,
            on_close,
            refresh_slot,
        ));
    }

    // Category folders (3 apps start straight from tile; more opens folder)
    let all_title = Label::new(Some("All Apps"));
    all_title.set_xalign(0.0);
    all_title.set_hexpand(true);
    all_title.add_css_class("zohara-menu-section");
    let all_head = GtkBox::new(Orientation::Horizontal, 8);
    all_head.append(&all_title);
    let az = Button::with_label("A to Z");
    az.set_tooltip_text(Some("Every program, A to Z"));
    {
        let all_apps = Rc::clone(all_apps);
        let ev = on_event.clone();
        let rs = refresh_slot.clone();
        let body = body.downgrade();
        let scroll = scroll.clone();
        az.connect_clicked(move |_| {
            *all_apps.borrow_mut() = true;
            if let Some(cb) = &ev {
                cb("all-apps:open");
            }
            redraw(&rs);
            if let Some(body) = body.upgrade() {
                start_of_all_apps(&body, scroll.upgrade().as_ref());
            }
        });
    }
    all_head.append(&az);
    body.append(&all_head);

    let mut by_cat: BTreeMap<String, Vec<AppEntry>> = BTreeMap::new();
    for app in apps {
        by_cat.entry(primary_category(&app)).or_default().push(app);
    }

    let folders_flow = FlowBox::new();
    folders_flow.set_selection_mode(SelectionMode::None);
    enter_presses(&folders_flow);
    folders_flow.set_homogeneous(true);
    folders_flow.set_min_children_per_line(sizes.folders);
    folders_flow.set_max_children_per_line(sizes.folders);

    for (cat, cat_apps) in by_cat {
        let tile = GtkBox::new(Orientation::Vertical, 4);
        tile.add_css_class("zohara-folder-tile");
        let hdr = Button::with_label(&format!("{cat} ({})", cat_apps.len()));
        {
            let cat_name = cat.clone();
            let folder_ref = Rc::clone(open_folder);
            let ev = on_event.clone();
            let rs = refresh_slot.clone();
            hdr.connect_clicked(move |_| {
                *folder_ref.borrow_mut() = Some(cat_name.clone());
                if let Some(cb) = &ev {
                    cb(&format!("folder:{cat_name}"));
                }
                redraw(&rs);
            });
        }
        tile.append(&hdr);

        for app in cat_apps.iter().take(3) {
            let btn = make_app_button(
                Shape::Row,
                sizes,
                app,
                apps_service,
                pinned,
                on_event,
                on_close,
                refresh_slot,
            );
            tile.append(&btn);
        }
        folders_flow.insert(&tile, -1);
    }
    body.append(&folders_flow);
}

/// A list of every program just opened starts at its top, with the keyboard on the way back. The menu may have been
/// scrolled down to reach the button that opens it.
fn start_of_all_apps(body: &GtkBox, scroll: Option<&ScrolledWindow>) {
    if let Some(scroll) = scroll {
        scroll.vadjustment().set_value(0.0);
    }
    if let Some(back) = body.first_child().and_then(|h| h.first_child()) {
        back.grab_focus();
    }
}

/// The letter a program's name goes under, "#" when it does not start with a letter.
fn heading_of(name: &str) -> char {
    match name.trim().chars().next() {
        Some(c) if c.is_alphabetic() => c.to_uppercase().next().unwrap_or(c),
        _ => '#',
    }
}

/// The programs (indexes into `names`) under each heading, in order: "#" first, then A to Z, each name in its place.
pub fn letter_sections(names: &[&str]) -> Vec<(char, Vec<usize>)> {
    let mut order: Vec<usize> = (0..names.len()).collect();
    // by heading first: symbols sort both before and after the letters, and "#" is one heading
    order.sort_by_cached_key(|&i| {
        let letter = heading_of(names[i]);
        (letter != '#', letter, names[i].trim().to_lowercase())
    });
    let mut sections: Vec<(char, Vec<usize>)> = Vec::new();
    for i in order {
        let letter = heading_of(names[i]);
        match sections.last_mut() {
            Some((last, list)) if *last == letter => list.push(i),
            _ => sections.push((letter, vec![i])),
        }
    }
    sections
}

/// Every program, A to Z: a row of letters that jump to their heading, then the programs under each heading. The way
/// back is the first button, so that the keyboard reaches it first.
#[allow(clippy::too_many_arguments)]
fn render_all_apps(
    sizes: Sizes,
    body: &GtkBox,
    scroll: &gtk4::glib::WeakRef<ScrolledWindow>,
    apps_service: &Rc<dyn AppsService>,
    pinned: &Rc<StartPins>,
    all_apps: &Rc<RefCell<bool>>,
    on_event: &Option<PartEventCallback>,
    on_close: &Option<Rc<dyn Fn()>>,
    refresh_slot: &RefreshSlot,
) {
    let header = GtkBox::new(Orientation::Horizontal, 8);
    let back = Button::with_label("← Back");
    {
        let all_apps = Rc::clone(all_apps);
        let ev = on_event.clone();
        let rs = refresh_slot.clone();
        back.connect_clicked(move |_| {
            *all_apps.borrow_mut() = false;
            if let Some(cb) = &ev {
                cb("all-apps:closed");
            }
            redraw(&rs);
        });
    }
    header.append(&back);
    let title = Label::new(Some("All apps"));
    title.add_css_class("zohara-menu-section");
    header.append(&title);
    body.append(&header);

    let apps = apps_service.list_apps();
    let names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
    let letters = FlowBox::new();
    letters.set_selection_mode(SelectionMode::None);
    enter_presses(&letters);
    letters.set_homogeneous(true);
    letters.set_min_children_per_line(9);
    letters.set_max_children_per_line(9);
    let mut blocks: Vec<(Label, GtkBox)> = Vec::new();
    for (letter, indexes) in letter_sections(&names) {
        let heading = Label::new(Some(&letter.to_string()));
        heading.set_xalign(0.0);
        heading.add_css_class("zohara-menu-section");
        let list = GtkBox::new(Orientation::Vertical, sizes.spacing / 2);
        for i in indexes {
            list.append(&make_app_button(
                Shape::Row,
                sizes,
                &apps[i],
                apps_service,
                pinned,
                on_event,
                on_close,
                refresh_slot,
            ));
        }
        let jump = Button::with_label(&letter.to_string());
        jump.set_tooltip_text(Some(&format!("Go to {letter}")));
        {
            let body = body.downgrade();
            let scroll = scroll.clone();
            let heading = heading.clone();
            jump.connect_clicked(move |_| {
                let (Some(body), Some(scroll)) = (body.upgrade(), scroll.upgrade()) else {
                    return;
                };
                if let Some(at) = heading.compute_bounds(&body) {
                    scroll.vadjustment().set_value(f64::from(at.y()));
                }
            });
        }
        letters.insert(&jump, -1);
        blocks.push((heading, list));
    }
    body.append(&letters);
    for (heading, list) in &blocks {
        body.append(heading);
        body.append(list);
    }
}

/// Tab and the arrows stop on the cell around a grid's button, not on the button: Enter there presses it too. A folder's
/// cell holds a column with the folder's own button first.
fn enter_presses(flow: &FlowBox) {
    flow.connect_child_activated(|_, cell| {
        let button = cell.child().and_then(|child| match child.downcast::<Button>() {
            Ok(button) => Some(button),
            Err(column) => column.first_child().and_downcast::<Button>(),
        });
        if let Some(button) = button {
            button.emit_clicked();
        }
    });
}

fn build_app_grid(
    sizes: Sizes,
    apps: &[AppEntry],
    apps_service: &Rc<dyn AppsService>,
    pinned: &Rc<StartPins>,
    on_event: &Option<PartEventCallback>,
    on_close: &Option<Rc<dyn Fn()>>,
    refresh_slot: &RefreshSlot,
) -> Widget {
    let flow = FlowBox::new();
    flow.set_selection_mode(SelectionMode::None);
    flow.set_homogeneous(true);
    flow.set_min_children_per_line(sizes.columns);
    flow.set_max_children_per_line(sizes.columns);
    flow.set_row_spacing(sizes.spacing.unsigned_abs() / 2);
    flow.set_column_spacing(sizes.spacing.unsigned_abs() / 2);
    enter_presses(&flow);
    for app in apps {
        let btn = make_app_button(
            Shape::Tile,
            sizes,
            app,
            apps_service,
            pinned,
            on_event,
            on_close,
            refresh_slot,
        );
        flow.insert(&btn, -1);
    }
    flow.upcast()
}

#[allow(clippy::too_many_arguments)]
fn make_app_button(
    shape: Shape,
    sizes: Sizes,
    app: &AppEntry,
    apps_service: &Rc<dyn AppsService>,
    pinned: &Rc<StartPins>,
    on_event: &Option<PartEventCallback>,
    on_close: &Option<Rc<dyn Fn()>>,
    refresh_slot: &RefreshSlot,
) -> Button {
    // a tile (picture over name) in a grid, a row (picture beside name) in a folder's list
    let row = shape == Shape::Row;
    let content = GtkBox::new(
        if row {
            Orientation::Horizontal
        } else {
            Orientation::Vertical
        },
        6,
    );
    content.append(&icons::image(app.icon.as_deref(), &app.id.0, sizes.icon));
    let name = Label::new(Some(&app.name));
    name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    // the name asks for no width of its own, so long names cannot make the menu wider than it is set to be
    name.set_width_chars(1);
    name.set_max_width_chars(1);
    name.set_hexpand(true);
    if row {
        name.set_xalign(0.0);
    } else {
        name.set_justify(gtk4::Justification::Center);
        name.set_wrap(true);
        name.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        name.set_lines(2);
    }
    content.append(&name);
    let btn = Button::new();
    btn.set_child(Some(&content));
    btn.set_tooltip_text(Some(&app.name));
    btn.add_css_class("zohara-app-btn");

    // Left-click launches
    {
        let id = app.id.clone();
        let svc = Rc::clone(apps_service);
        let ev = on_event.clone();
        let close = on_close.clone();
        btn.connect_clicked(move |button| {
            // with Shift held a new one is always started, as on the taskbar
            let shift = button
                .display()
                .default_seat()
                .and_then(|seat| seat.keyboard())
                .is_some_and(|keys| keys.modifier_state().contains(gtk4::gdk::ModifierType::SHIFT_MASK));
            if let Err(err) = crate::launch::start(&*svc, &id, shift) {
                eprintln!("shell-parts: launch {} failed: {err}", id.0);
                return;
            }
            if let Some(cb) = &ev {
                cb(&format!("launched:{}", id.0));
            }
            if let Some(c) = &close {
                c();
            }
        });
    }

    // Right-click pins/unpins, and so does a finger held on the entry
    let pin: Rc<dyn Fn()> = {
        let id = app.id.clone();
        let pinned_ref = Rc::clone(pinned);
        let ev = on_event.clone();
        let rs = refresh_slot.clone();
        Rc::new(move || {
            let pin = !pinned_ref.has(&id);
            if pinned_ref.set(&id, pin)
                && let Some(cb) = &ev
            {
                cb(&format!("{}:{}", if pin { "pinned" } else { "unpinned" }, id.0));
            }
            redraw(&rs);
        })
    };
    let right_click = GestureClick::new();
    right_click.set_button(3);
    {
        let pin = Rc::clone(&pin);
        right_click.connect_pressed(move |_, _, _, _| pin());
    }
    btn.add_controller(right_click);
    let hold = GestureLongPress::new();
    hold.set_touch_only(true);
    hold.connect_pressed(move |gesture, _, _| {
        gesture.set_state(EventSequenceState::Claimed);
        if let Some(widget) = gesture.widget() {
            crate::task_menu::forget_clicks(&widget, None);
        }
        pin();
    });
    btn.add_controller(hold);
    btn
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str) -> AppEntry {
        AppEntry {
            id: AppId::from(id),
            name: id.to_owned(),
            icon: None,
            categories: Vec::new(),
            wm_class: None,
        }
    }

    #[test]
    fn a_start_from_the_menu_is_what_recommended_reads() {
        let dir = std::env::temp_dir().join(format!("zohara-menu-record-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let record = dir.join("app-use.tsv");
        let told = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&told);
        let on_event = counting(record.clone(), Some(Rc::new(move |e: &str| sink.borrow_mut().push(e.to_owned()))));
        for event in ["search:x", "launched:b", "launched:c", "launched:c"] {
            on_event(event);
        }
        assert_eq!(app_use::ranked(&record), ["c", "b"]);
        assert_eq!(told.borrow().len(), 4, "every event goes on");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recommended_leaves_out_what_is_pinned_or_gone_and_fits_one_row() {
        let apps = ["a", "b", "c", "d", "e"].map(app);
        let ids = |names: &[&str]| names.iter().map(|n| AppId::from(*n)).collect::<Vec<_>>();
        let got: Vec<String> = recommended(&ids(&["e", "gone", "b", "d", "a"]), &ids(&["b"]), &apps, 2)
            .into_iter()
            .map(|a| a.name)
            .collect();
        assert_eq!(got, ["e", "d"]);
        assert!(recommended(&[], &[], &apps, 4).is_empty());
        // a program that was used and is also newly added stands once
        let got = recommended(&ids(&["c", "a", "c", "d", "a"]), &[], &apps, 4);
        assert_eq!(got, [app("c"), app("a"), app("d")]);
    }

    #[test]
    fn pinned_programs_stand_in_the_order_they_were_pinned() {
        let apps = ["a", "b", "c"].map(app);
        let got = entries_of(&["c", "gone", "a"].map(AppId::from), &apps);
        assert_eq!(got, [app("c"), app("a")]);
    }

    #[test]
    fn a_settings_page_goes_before_a_program_that_only_matches_with_a_slip() {
        let app = |name: &str| {
            vec![AppEntry { id: AppId::from("x"), name: name.to_owned(), icon: None, categories: Vec::new(), wm_class: None }]
        };
        let first = |name: &str, query: &str| only_a_slip(&found(app(name), query, &HashMap::new()), query);
        assert!(first("Wiki", "wifi"));
        assert!(first("Files", "wifi"), "no program at all");
        assert!(!first("Wifi Analyser", "wifi"));
    }

    #[test]
    fn the_likeliest_program_is_found_first() {
        let app = |id: &str, name: &str| AppEntry {
            id: AppId::from(id),
            name: name.to_owned(),
            icon: None,
            categories: Vec::new(),
            wm_class: None,
        };
        let apps = vec![
            app("org.calc.thing", "Numbers"),
            app("b", "Localcast"),
            app("c", "My Calculator"),
            app("d", "Calculator"),
            app("e", "Calendar"),
            app("f", "Calc"),
            app("g", "Files"),
        ];
        let ids = |q: &str| found(apps.clone(), q, &HashMap::new()).iter().map(|a| a.id.0.to_string()).collect::<Vec<_>>();
        assert_eq!(ids("calc"), ["f", "d", "c", "b", "org.calc.thing"]);
        assert_eq!(ids("zzz"), Vec::<String>::new());
        assert_eq!(ids("calcluator"), ["c", "d"], "letters swapped");

        // use moves a program up among its equals only
        let uses = HashMap::from([("c".to_owned(), 9), ("d".to_owned(), 1), ("e".to_owned(), 3)]);
        let used = |q: &str| found(apps.clone(), q, &uses).iter().map(|a| a.id.0.to_string()).collect::<Vec<_>>();
        assert_eq!(used("calc"), ["f", "d", "c", "b", "org.calc.thing"]);
        assert_eq!(used("cal"), ["e", "d", "f", "c", "b", "org.calc.thing"]);
    }

    #[test]
    fn programs_go_under_their_first_letter_in_name_order() {
        let names = ["Zed", "apple", "Apple2", "7zip", "banana", "  Calc"];
        assert_eq!(
            letter_sections(&names),
            vec![
                ('#', vec![3]),
                ('A', vec![1, 2]),
                ('B', vec![4]),
                ('C', vec![5]),
                ('Z', vec![0]),
            ]
        );
    }

    #[test]
    fn symbols_on_both_sides_of_the_letters_share_one_hash_heading() {
        let names = ["~notes", "apple", "7zip", "{tool}"];
        assert_eq!(
            letter_sections(&names),
            vec![('#', vec![2, 3, 0]), ('A', vec![1])]
        );
    }

    #[test]
    fn no_programs_no_headings() {
        assert!(letter_sections(&[]).is_empty());
    }

    #[test]
    fn a_name_that_starts_with_a_symbol_is_under_the_hash() {
        assert_eq!(heading_of("~notes"), '#');
        assert_eq!(heading_of("élan"), 'É');
    }
}
