//! The picker for screen sharing: a program wants to show the screen, and the person chooses a screen, a part of one (drawn
//! after the picker closes), a window, or nothing. The windows are shown as small pictures, made again while the picker is
//! open. Share does nothing for a moment
//! after the picker shows. Escape, Cancel and a click beside the card are a no.
//!
//! The compositor asks and gets the answer (`shell_model::share`); it leaves the picker out of pictures, and closes it when
//! the screen locks.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, EventControllerKey, GestureClick, Grid, Image, Label,
    Orientation, Overlay, Picture, PolicyType, ScrolledWindow, ToggleButton, gdk, gio, glib, pango,
};
use gtk4_layer_shell::{Edge as LayerEdge, KeyboardMode, Layer, LayerShell};
use shell_model::preset::{LookConfig, ThemeMode};
use shell_model::share::{Asked, NAMESPACE, Source, Tile, WAIT_MS};
use shell_model::thumbs::{Listed, fit};
use shell_parts::thumbs_bus::ThumbBus;

use crate::SurfaceEventCallback;

const COLUMNS: i32 = 3;
/// A tile's picture, in points.
const PICTURE: (i32, i32) = (200, 124);
/// The height of the sign in the tile of a screen or a part of one: less than a window's picture, so that the windows
/// under them are not pushed out of the card.
const SCREEN_HEIGHT: i32 = 64;
/// The most of the card that scrolls, in points.
const LIST_HEIGHT: i32 = 460;
/// How often the windows' pictures are looked at again.
const REFRESH: Duration = Duration::from_millis(400);

/// A window's tile, whose picture comes later.
struct Pictured {
    ident: String,
    picture: Picture,
    icon: Image,
}

/// The ask that is on the screen.
struct Open {
    serial: u64,
    chosen: Option<Source>,
}

pub struct SharePicker {
    win: ApplicationWindow,
    css: CssProvider,
    lists: GtkBox,
    share: Button,
    cancel: Button,
    pictures: Option<Rc<ThumbBus>>,
    open: RefCell<Option<Open>>,
    pictured: RefCell<Vec<Pictured>>,
    listed: RefCell<Vec<Listed>>,
    refresh: RefCell<Option<glib::SourceId>>,
    /// Whether Share has waited long enough.
    ready: Cell<bool>,
    on_event: Option<SurfaceEventCallback>,
}

fn css(look: &LookConfig) -> String {
    let (r, g, b, fg) = match look.mode {
        ThemeMode::Dark => (28, 30, 40, "#ffffff"),
        ThemeMode::Light => (242, 244, 248, "#111111"),
    };
    format!(
        "window.zohara-share {{ background-color: rgba(0, 0, 0, 0.45); }} \
         box.zohara-share-card {{ background-color: rgba({r}, {g}, {b}, 0.98); color: {fg}; border-radius: 12px; \
           padding: 18px; border: 1px solid rgba(127, 127, 127, 0.30); }} \
         label.zohara-share-title {{ font-weight: bold; font-size: 1.15em; }} \
         label.zohara-share-part {{ font-weight: bold; }} \
         label.zohara-share-detail {{ opacity: 0.7; font-size: 0.9em; }} \
         box.zohara-share-card button {{ background: rgba(127, 127, 127, 0.16); color: inherit; \
           border: 2px solid transparent; box-shadow: none; border-radius: 8px; }} \
         box.zohara-share-card button:hover {{ background: rgba(127, 127, 127, 0.30); }} \
         box.zohara-share-card button:checked {{ border-color: {accent}; }} \
         box.zohara-share-card button:focus-visible {{ outline: 2px solid {accent}; outline-offset: 2px; }} \
         box.zohara-share-card button.zohara-share-yes {{ background: {accent}; color: #ffffff; }} \
         box.zohara-share-card button.zohara-share-yes:disabled {{ opacity: 0.45; }}",
        accent = look.accent
    )
}

fn line(text: &str, class: Option<&str>) -> Label {
    let label = Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.set_max_width_chars(1);
    label.set_hexpand(true);
    if let Some(class) = class {
        label.add_css_class(class);
    }
    label
}

impl SharePicker {
    pub fn new(app: &Application, look: &LookConfig, pictures: Option<Rc<ThumbBus>>, on_event: Option<SurfaceEventCallback>) -> Rc<Self> {
        let win = ApplicationWindow::builder().application(app).build();
        win.init_layer_shell();
        win.set_namespace(Some(NAMESPACE));
        win.set_layer(Layer::Overlay);
        for edge in [LayerEdge::Top, LayerEdge::Bottom, LayerEdge::Left, LayerEdge::Right] {
            win.set_anchor(edge, true);
        }
        // the whole screen is dimmed, the bars' room too
        win.set_exclusive_zone(-1);
        win.set_keyboard_mode(KeyboardMode::Exclusive);
        win.add_css_class("zohara-share");
        let provider = CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(&display, &provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }

        let title = Label::new(Some("Share your screen"));
        title.add_css_class("zohara-share-title");
        title.set_xalign(0.0);
        let why = Label::new(Some("A program wants to show what is on your screen. Choose what it may see."));
        why.set_xalign(0.0);
        why.set_wrap(true);

        let lists = GtkBox::new(Orientation::Vertical, 10);
        let scroll = ScrolledWindow::new();
        scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
        scroll.set_propagate_natural_height(true);
        scroll.set_propagate_natural_width(true);
        scroll.set_max_content_height(LIST_HEIGHT);
        scroll.set_child(Some(&lists));

        let cancel = Button::with_label("Cancel");
        let share = Button::with_label("Share");
        share.add_css_class("zohara-share-yes");
        let buttons = GtkBox::new(Orientation::Horizontal, 8);
        buttons.set_halign(Align::End);
        buttons.append(&cancel);
        buttons.append(&share);

        let card = GtkBox::new(Orientation::Vertical, 12);
        card.add_css_class("zohara-share-card");
        card.set_halign(Align::Center);
        card.set_valign(Align::Center);
        // without this the card stays at the top of the screen
        card.set_vexpand(true);
        card.append(&title);
        card.append(&why);
        card.append(&scroll);
        card.append(&buttons);
        let backdrop = GtkBox::new(Orientation::Vertical, 0);
        backdrop.append(&card);
        win.set_child(Some(&backdrop));

        let this = Rc::new(Self {
            win,
            css: provider,
            lists,
            share,
            cancel,
            pictures,
            open: RefCell::default(),
            pictured: RefCell::default(),
            listed: RefCell::default(),
            refresh: RefCell::default(),
            ready: Cell::new(false),
            on_event,
        });
        this.apply(look);
        this.connect(&card, &backdrop);
        this
    }

    fn connect(self: &Rc<Self>, card: &GtkBox, backdrop: &GtkBox) {
        let weak = Rc::downgrade(self);
        self.cancel.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.answer(false);
            }
        });
        let weak = Rc::downgrade(self);
        self.share.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.answer(true);
            }
        });
        let outside = GestureClick::new();
        let weak = Rc::downgrade(self);
        let (card, back) = (card.clone(), backdrop.clone());
        outside.connect_pressed(move |_, _, x, y| {
            let Some(this) = weak.upgrade() else { return };
            let inside = card
                .compute_bounds(&back)
                .is_some_and(|b| b.contains_point(&gtk4::graphene::Point::new(x as f32, y as f32)));
            // as Share does: a click on its way to something else is no answer
            if !inside && this.ready.get() {
                this.answer(false);
            }
        });
        backdrop.add_controller(outside);
        let keys = EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| match weak.upgrade() {
            Some(this) if key == gdk::Key::Escape => {
                this.answer(false);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
        self.win.add_controller(keys);
        // the compositor closes the surface when its screen goes: that is a no, and the window is kept for the next ask
        let weak = Rc::downgrade(self);
        self.win.connect_close_request(move |_| {
            if let Some(this) = weak.upgrade() {
                this.answer(false);
            }
            glib::Propagation::Stop
        });
    }

    /// Takes on the look of the preset.
    pub fn apply(&self, look: &LookConfig) {
        self.css.load_from_string(&css(look));
    }

    fn event(&self, what: &str) {
        if let Some(cb) = &self.on_event {
            cb(what);
        }
    }

    /// What the compositor said.
    pub fn tell(self: &Rc<Self>, asked: Asked) {
        match asked {
            Asked::Pick { serial, screens, windows } => self.ask(serial, &screens, &windows),
            Asked::Close(serial) => {
                if self.open.borrow().as_ref().is_some_and(|o| o.serial == serial) {
                    self.open.replace(None);
                    self.hide();
                    self.event("share:closed");
                }
            }
        }
    }

    fn ask(self: &Rc<Self>, serial: u64, screens: &[Tile], windows: &[Tile]) {
        self.clear();
        self.open.replace(Some(Open { serial, chosen: None }));
        // one choice among all the tiles
        let group = ToggleButton::new();
        // a part of a screen can be chosen wherever a whole one can
        let mut screens = screens.to_vec();
        if !screens.is_empty() {
            screens.push(Tile { source: Source::Area, title: "Part of the screen".into(), detail: "Drag to choose it".into() });
        }
        self.part("Screens", &screens, &group);
        self.part("Windows", windows, &group);
        self.ready.set(false);
        self.share.set_sensitive(false);
        self.win.set_visible(true);
        self.win.present();
        self.cancel.grab_focus();
        self.look_again();
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local(REFRESH, move || {
            let Some(this) = weak.upgrade() else { return glib::ControlFlow::Break };
            this.look_again();
            glib::ControlFlow::Continue
        });
        self.refresh.replace(Some(id));
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(WAIT_MS), move || {
            let Some(this) = weak.upgrade() else { return };
            // not for a later ask, which has a wait of its own
            if this.open.borrow().as_ref().is_some_and(|o| o.serial == serial) {
                this.ready.set(true);
                this.show_ready();
            }
        });
        self.event("share:asked");
    }

    /// A heading and its tiles, three in a row. Nothing at all when there are none.
    fn part(self: &Rc<Self>, heading: &str, tiles: &[Tile], group: &ToggleButton) {
        if tiles.is_empty() {
            return;
        }
        self.lists.append(&line(heading, Some("zohara-share-part")));
        let grid = Grid::new();
        grid.set_row_spacing(8);
        grid.set_column_spacing(8);
        for (at, tile) in (0..).zip(tiles) {
            grid.attach(&self.tile(tile, group), at % COLUMNS, at / COLUMNS, 1, 1);
        }
        self.lists.append(&grid);
    }

    fn tile(self: &Rc<Self>, tile: &Tile, group: &ToggleButton) -> ToggleButton {
        let icon = Image::from_gicon(&gio::ThemedIcon::from_names(match tile.source {
            Source::Screen(_) => &["video-display-symbolic", "computer-symbolic"],
            Source::Window(_) => &["application-x-executable-symbolic", "window-symbolic"],
            Source::Area => &["edit-select-all-symbolic", "select-rectangular-symbolic", "zoom-fit-best-symbolic"],
        }));
        icon.set_pixel_size(48);
        let place = Overlay::new();
        let height = if matches!(tile.source, Source::Window(_)) { PICTURE.1 } else { SCREEN_HEIGHT };
        place.set_size_request(PICTURE.0, height);
        place.set_child(Some(&icon));
        if let Source::Window(ident) = &tile.source {
            let picture = Picture::new();
            picture.set_halign(Align::Center);
            picture.set_valign(Align::Center);
            picture.set_visible(false);
            place.add_overlay(&picture);
            self.pictured.borrow_mut().push(Pictured { ident: ident.clone(), picture, icon });
            let window = Listed { id: ident.clone(), app_id: tile.detail.clone(), title: tile.title.clone() };
            self.listed.borrow_mut().push(window);
        }
        let content = GtkBox::new(Orientation::Vertical, 4);
        content.append(&place);
        content.append(&line(&tile.title, None));
        content.append(&line(&tile.detail, Some("zohara-share-detail")));
        let button = ToggleButton::new();
        button.set_group(Some(group));
        button.set_child(Some(&content));
        button.set_tooltip_text(Some(&tile.title));
        let (weak, source) = (Rc::downgrade(self), tile.source.clone());
        button.connect_toggled(move |button| {
            let Some(this) = weak.upgrade().filter(|_| button.is_active()) else { return };
            if let Some(open) = this.open.borrow_mut().as_mut() {
                open.chosen = Some(source.clone());
            }
            this.show_ready();
        });
        button
    }

    fn show_ready(&self) {
        let chosen = self.open.borrow().as_ref().is_some_and(|o| o.chosen.is_some());
        self.share.set_sensitive(self.ready.get() && chosen);
    }

    /// Shows the newest picture of each window. The windows are named again each time: a card of the taskbar that closes
    /// late stops the pictures for everyone.
    fn look_again(&self) {
        let Some(bus) = &self.pictures else { return };
        let listed = self.listed.borrow();
        if listed.is_empty() {
            return;
        }
        bus.watch(listed.clone());
        for tile in self.pictured.borrow().iter() {
            let Some(made) = bus.picture(&tile.ident) else { continue };
            let stride = usize::try_from(made.width).unwrap_or(0) * 4;
            let bytes = glib::Bytes::from(&made.bgra[..]);
            let texture = gdk::MemoryTexture::new(made.width, made.height, gdk::MemoryFormat::B8g8r8a8Premultiplied, &bytes, stride);
            let (width, height) = fit(made.width, made.height);
            // no larger than the tile
            let shrink = (f64::from(PICTURE.0) / f64::from(width)).min(f64::from(PICTURE.1) / f64::from(height)).min(1.0);
            tile.picture.set_size_request((f64::from(width) * shrink) as i32, (f64::from(height) * shrink) as i32);
            tile.picture.set_paintable(Some(&texture));
            tile.picture.set_visible(true);
            tile.icon.set_opacity(0.0);
        }
    }

    /// Sends the answer and closes. An ask is answered once.
    fn answer(&self, yes: bool) {
        if yes && !self.ready.get() {
            return;
        }
        let Some(open) = self.open.take() else { return };
        let chosen = open.chosen.filter(|_| yes);
        self.hide();
        if !shell_services::control::share_answer(open.serial, chosen.as_ref()) {
            eprintln!("zohara-shell: the compositor was not told what to share");
        }
        self.event(match chosen {
            Some(Source::Screen(_)) => "share:screen",
            Some(Source::Window(_)) => "share:window",
            Some(Source::Area) => "share:area",
            None => "share:none",
        });
    }

    fn hide(&self) {
        self.win.set_visible(false);
        self.clear();
    }

    /// Takes the tiles away, and stops the pictures.
    fn clear(&self) {
        if let Some(id) = self.refresh.take() {
            id.remove();
        }
        if let Some(bus) = self.pictures.as_ref().filter(|_| !self.listed.borrow().is_empty()) {
            bus.stop();
        }
        self.pictured.borrow_mut().clear();
        self.listed.borrow_mut().clear();
        while let Some(child) = self.lists.first_child() {
            self.lists.remove(&child);
        }
    }
}
