//! Quick settings: Wi-Fi, Bluetooth, power mode, volume, screen light and battery in one panel by the taskbar.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Instant,
};

use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, DropDown,
    EventControllerKey, GestureClick, Image, Label, Orientation, PasswordEntry, PolicyType, Scale,
    ScrolledWindow, gdk, gio, glib, prelude::*,
};
use gtk4_layer_shell::{Edge as LayerEdge, KeyboardMode, Layer, LayerShell};
use shell_model::screenshot::DELAYS;
use shell_model::bluez::{Ask, STOPPED, Search, ask_sentence, icon_names};
use shell_model::preset::{Edge, LookConfig, ThemeMode};
use shell_parts::bluez_bus::{Bluez, Question};
use shell_services::media::{self, Control, Track};
use shell_services::system::{self, Battery, Device, Network, Program, SINK, SOURCE, WifiNetwork};

use shell_model::quick_tiles::{self, Entry, Tile};
use shell_services::network as nm;

use crate::{SurfaceEventCallback, panel};
use sheet::{HELD, Part, Sheet};

mod access_page;
mod sheet;
mod tiles_page;
mod wifi_page;

/// Which page of the panel is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Main,
    /// The Bluetooth switch, the paired devices, and the ones nearby: the search runs while this page is open.
    Bluetooth,
    /// The programs that play, each with its level and output; the outputs and microphones with their ports.
    Sound,
    /// Every Wi-Fi network, a hidden one by name, and the VPN connections.
    Network,
    /// The hotspot this computer makes.
    Hotspot,
    /// The tiles: which are shown, and in which order.
    Edit,
    /// The accessibility choices: keys, pointer, magnifier, colour filter, animations and the text size.
    Access,
}

/// What the hotspot's card is in the middle of.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum HotStep {
    #[default]
    Shown,
    /// A new name is typed.
    Rename,
    /// A new password is typed.
    Password,
    /// Removing it waits for the person's yes.
    Remove,
}

struct Now {
    /// When the reading began: a level the person changed after that is not set back from it.
    read: Instant,
    network: Network,
    networks: Vec<WifiNetwork>,
    bluetooth: Option<bool>,
    mode: Option<String>,
    volume: Option<(u8, bool)>,
    /// "Allow volume above 100%" is on.
    boost: bool,
    /// "No internet" or "Sign-in page needed", while a network is connected.
    connectivity: Option<&'static str>,
    /// Read on the network page only.
    details: system::Details,
    brightness: Option<u8>,
    /// The light set in software where there is no backlight to change: None when there is one or no compositor.
    dim: Option<u8>,
    battery: Option<Battery>,
    quiet: bool,
    outputs: Vec<system::Output>,
    /// The night light, as the compositor says it: None when there is no compositor to ask.
    night: Option<bool>,
    /// Whether the compositor holds the screens on: None when there is no compositor to ask.
    awake: Option<bool>,
    /// The paired devices: read only while their page is open.
    devices: Vec<Device>,
    /// The microphones.
    sources: Vec<system::Output>,
    /// The microphone's level, while something records.
    mic: Option<(u8, bool)>,
    /// The keyboard's light, where there is one.
    keyboard: Option<u8>,
    /// The size of all text, as the compositor keeps it: None when there is no compositor to say so.
    text: Option<shell_services::control::TextSize>,
    /// What plays, where a player does.
    media: Option<Track>,
    /// The programs that play sound: read only while the sound page is open.
    programs: Vec<Program>,
    /// The tiles the person chose, in their order, the hidden ones too.
    tiles: Vec<Entry>,
    /// The VPN connections: read only while the network page is open.
    vpns: Vec<nm::Vpn>,
    /// The hotspot, if there is one: read for its tile and its page, and to keep it out of the list of networks.
    hotspot: Option<nm::Hotspot>,
    /// The hotspot's password: read only when the person asked to see it.
    secret: Option<String>,
    /// The accessibility choices as the compositor says them: None when there is no compositor to say so.
    access: Option<shell_services::control::Access>,
    /// Tablet mode and the touchscreen, as the compositor says them.
    tablet: Option<shell_services::control::Tablet>,
    /// The rotation lock and whether a sensor turns the screen, as the compositor says them.
    rotation: Option<shell_services::control::Rotation>,
    /// The touch screen: on or off for the session, and whether there is one, as the compositor says them.
    touchscreen: Option<shell_services::control::TouchScreen>,
    /// The programs using the microphone, the camera or the screen now: named when one does.
    privacy: shell_model::privacy::Users,
}

fn read(page: Page, reveal: bool) -> Now {
    let read = Instant::now();
    let network = system::network();
    // read for the network page only: the main page names no network
    let networks = if page == Page::Network && network.wifi_on == Some(true) {
        system::wifi_list()
    } else {
        Vec::new()
    };
    let hotspot = if matches!(page, Page::Main | Page::Network | Page::Hotspot) {
        nm::hotspot()
    } else {
        None
    };
    let networks = nm::without_own_hotspot(networks, hotspot.as_ref());
    let connected = network.wired || network.wifi.is_some();
    Now {
        read,
        boost: system::volume_boost(),
        connectivity: if page == Page::Main && connected { system::connectivity() } else { None },
        details: if page == Page::Network { system::network_details() } else { Default::default() },
        network,
        networks,
        bluetooth: system::bluetooth(),
        mode: system::power_mode(),
        volume: system::volume(SINK),
        brightness: system::brightness(),
        dim: if system::has_backlight() { None } else { shell_services::control::screen_dim_percent() },
        battery: system::battery(),
        quiet: system::quiet(),
        outputs: system::outputs(),
        night: shell_services::control::night_light(),
        awake: shell_services::control::stay_awake(),
        devices: if page == Page::Bluetooth {
            system::bluetooth_devices()
        } else {
            Vec::new()
        },
        sources: system::sources(),
        mic: if system::recording() { system::volume(SOURCE) } else { None },
        keyboard: system::keyboard_light_level(),
        text: shell_services::control::text_size(),
        media: media::now_playing(),
        programs: if page == Page::Sound {
            system::programs()
        } else {
            Vec::new()
        },
        tiles: shell_services::tiles::load(),
        vpns: if page == Page::Network { nm::vpns() } else { Vec::new() },
        hotspot,
        secret: if page == Page::Hotspot && reveal {
            nm::hotspot_password()
        } else {
            None
        },
        access: shell_services::control::access(),
        tablet: shell_services::control::tablet(),
        rotation: shell_services::control::rotation(),
        touchscreen: shell_services::control::touchscreen(),
        privacy: shell_services::privacy::users(),
    }
}

/// What the sound page shows, as text: a change in it draws the page again, so that levels changed elsewhere are
/// followed. A slider that is held is not moved by that.
fn sound_key(
    programs: &[Program],
    outputs: &[system::Output],
    sources: &[system::Output],
) -> String {
    let streams: Vec<_> = programs
        .iter()
        .map(|p| (p.index, p.name.as_str(), p.sink, p.muted, p.volume))
        .collect();
    format!(
        "{streams:?}{:?}{:?}",
        device_keys(outputs),
        device_keys(sources)
    )
}

/// The devices of `sound_key`: number, names, the one in use, and the ports.
fn device_keys(list: &[system::Output]) -> Vec<(u32, &str, &str, bool, Option<&str>, Vec<&str>)> {
    list.iter()
        .map(|o| {
            let ports: Vec<&str> = o.ports.iter().map(|p| p.id.as_str()).collect();
            (
                o.index,
                o.id.as_str(),
                o.name.as_str(),
                o.in_use,
                o.port.as_deref(),
                ports,
            )
        })
        .collect()
}

/// The same as `sound_key`, read now (off the thread that draws).
fn sound_now() -> String {
    sound_key(&system::programs(), &system::outputs(), &system::sources())
}

/// A name or a title from a device or a program, made safe to show.
fn shown(text: &str) -> String {
    notifications::clean::line(text, 200)
}

/// Seconds from microseconds, for the seek bar.
fn seconds(us: i64) -> f64 {
    us.max(0) as f64 / 1_000_000.0
}

/// `m:ss`.
fn clock(us: i64) -> String {
    let s = us.max(0) / 1_000_000;
    format!("{}:{:02}", s / 60, s % 60)
}

/// `m:ss`, or `m:ss / m:ss` when the player says how long the track is.
fn clock_text(track: &Track) -> String {
    if track.length > 0 {
        format!("{} / {}", clock(track.position), clock(track.length))
    } else {
        clock(track.position)
    }
}

fn play_icon(playing: bool) -> &'static str {
    if playing {
        "media-playback-pause-symbolic"
    } else {
        "media-playback-start-symbolic"
    }
}

/// The card's parts, kept so that the position moves without a redraw of the whole panel.
struct MediaView {
    track: Track,
    title: Label,
    artist: Label,
    time: Label,
    play: Button,
    scale: gtk4::Scale,
    /// A seek is being sent: the bar is not moved under the person's hand.
    busy: Rc<Cell<bool>>,
}

impl MediaView {
    fn update(&self, track: &Track) {
        self.title.set_text(&shown(&track.title));
        self.artist.set_text(&shown(&track.artist));
        self.time.set_text(&clock_text(track));
        self.play.set_icon_name(play_icon(track.playing));
        self.scale.set_visible(track.can_seek && track.length > 0);
        if !self.busy.get() && !self.scale.has_css_class(HELD) {
            self.scale.set_range(0.0, seconds(track.length).max(1.0));
            self.scale.set_value(seconds(track.position));
        }
    }
}

/// Airplane mode is on when it was switched on (`began`) and no radio is on: Wi-Fi switched off by itself is not it.
/// None when there is no radio at all.
fn airplane_on(began: bool, wifi: Option<bool>, bluetooth: Option<bool>) -> Option<bool> {
    (wifi.is_some() || bluetooth.is_some()).then(|| began && wifi != Some(true) && bluetooth != Some(true))
}

pub struct QuickSettings {
    win: ApplicationWindow,
    card: GtkBox,
    body: GtkBox,
    css: CssProvider,
    on_event: Option<SurfaceEventCallback>,
    /// The secured network a password is being typed for. It keeps its row in the list while it is typed.
    asking: RefCell<Option<WifiNetwork>>,
    /// A network is being looked up or joined: another press waits.
    picking: Cell<bool>,
    /// Counts openings and changes, so that a late answer does not redraw over a newer one.
    turn: Cell<u64>,
    note: RefCell<Option<String>>,
    /// Wi-Fi is on but the last drawing had no network to show.
    looking: Cell<bool>,
    page: Cell<Page>,
    /// Counts openings: the card's timer stops when the panel was closed and opened again.
    session: Cell<u64>,
    media_view: RefCell<Option<MediaView>>,
    /// The paired device whose removal waits for the person's yes.
    forgetting: RefCell<Option<String>>,
    /// The Bluetooth page is told of BlueZ's changes once it has been open.
    listening: Cell<bool>,
    /// What the Bluetooth page showed of the search, so that it is drawn again only when that changes (a typed PIN is kept).
    drawn: RefCell<String>,
    /// The camera button was pressed: its choices are shown.
    shot_choices: Cell<bool>,
    on_delay: RefCell<Option<Rc<dyn Fn(u8)>>>,
    /// What the sound page showed last (see `sound_key`): it is drawn again only when that changes.
    sound_key: RefCell<String>,
    /// The network page shows the hotspot's password: the person asked for it.
    reveal: Cell<bool>,
    /// The Wi-Fi network whose forgetting waits for the person's yes.
    net_forget: RefCell<Option<String>>,
    /// The network page shows the fields of a hidden network: the person asked for them.
    hidden_open: Cell<bool>,
    /// The tile moved last in the Edit page: it keeps the keyboard focus when the page is drawn again.
    focus_tile: Cell<Option<Tile>>,
    /// What the accessibility page showed last (see `access_page::access_key`): drawn again only when that changes.
    access_key: RefCell<String>,
    /// The parts of the page that is drawn (see `sheet.rs`), and which page that is.
    parts: RefCell<Vec<Part>>,
    drawn_page: Cell<Option<Page>>,
    /// A part waits to be built anew once the person is done with it.
    stale: Cell<bool>,
    hot_step: Cell<HotStep>,
    /// The main page was drawn with one of the options that help on.
    helping: Cell<bool>,
}

fn css(look: &LookConfig) -> String {
    let (r, g, b, fg) = match look.mode {
        ThemeMode::Dark => (28, 30, 40, "#ffffff"),
        ThemeMode::Light => (242, 244, 248, "#111111"),
    };
    format!(
        "window.zohara-quick {{ background-color: rgba(0, 0, 0, 0.01); }} \
         box.zohara-quick-card {{ background-color: rgba({r}, {g}, {b}, 0.97); color: {fg}; \
           border-radius: 12px; padding: 14px; border: 1px solid rgba(127, 127, 127, 0.30); }} \
         box.zohara-quick-card button {{ background: rgba(127, 127, 127, 0.16); color: inherit; \
           border-color: transparent; box-shadow: none; border-radius: 8px; }} \
         box.zohara-quick-card button.tile {{ padding-left: 2px; padding-right: 2px; }} \
         box.zohara-quick-card button.tile label {{ font-size: 0.85em; }} \
         box.zohara-quick-card button:hover {{ background: rgba(127, 127, 127, 0.32); }} \
         box.zohara-quick-card button.on {{ background: {accent}; color: #ffffff; }} \
         box.zohara-quick-card label.loud {{ color: #ff6b6b; font-weight: bold; }} \
         box.zohara-quick-card passwordentry {{ background: rgba(127, 127, 127, 0.16); color: inherit; }}",
        accent = look.accent
    )
}

impl QuickSettings {
    pub fn new(
        app: &Application,
        look: &LookConfig,
        bar_edge: Edge,
        on_event: Option<SurfaceEventCallback>,
    ) -> Rc<Self> {
        let win = ApplicationWindow::builder().application(app).build();
        win.init_layer_shell();
        win.set_namespace(Some("zohara-quick-settings"));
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
        win.add_css_class("zohara-quick");

        let provider = CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }

        let card = GtkBox::new(Orientation::Vertical, 10);
        card.add_css_class("zohara-quick-card");
        card.set_width_request(340);
        card.set_halign(Align::End);
        card.set_hexpand(true);
        card.set_vexpand(true);
        let body = GtkBox::new(Orientation::Vertical, 10);
        // as tall as what is in it, and no taller than the screen: many programs or VPNs would push the top away
        let scroll = ScrolledWindow::new();
        scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
        scroll.set_propagate_natural_height(true);
        scroll.set_child(Some(&body));
        card.append(&scroll);
        let backdrop = GtkBox::new(Orientation::Vertical, 0);
        backdrop.append(&card);
        win.set_child(Some(&backdrop));

        let this = Rc::new(Self {
            win,
            card,
            body,
            css: provider,
            on_event,
            asking: RefCell::new(None),
            picking: Cell::new(false),
            turn: Cell::new(0),
            note: RefCell::new(None),
            looking: Cell::new(false),
            page: Cell::new(Page::Main),
            session: Cell::new(0),
            media_view: RefCell::new(None),
            forgetting: RefCell::default(),
            listening: Cell::new(false),
            drawn: RefCell::default(),
            shot_choices: Cell::new(false),
            on_delay: RefCell::default(),
            sound_key: RefCell::default(),
            access_key: RefCell::default(),
            reveal: Cell::new(false),
            net_forget: RefCell::default(),
            hidden_open: Cell::new(false),
            focus_tile: Cell::new(None),
            parts: RefCell::default(),
            drawn_page: Cell::new(None),
            stale: Cell::new(false),
            hot_step: Cell::default(),
            helping: Cell::new(false),
        });
        this.apply(look, bar_edge);

        // a click outside the card, or Escape, closes it
        let outside = GestureClick::new();
        {
            let weak = Rc::downgrade(&this);
            let backdrop = backdrop.clone();
            outside.connect_pressed(move |_, _, x, y| {
                let Some(this) = weak.upgrade() else {
                    return;
                };
                let inside = this.card.compute_bounds(&backdrop).is_some_and(|b| {
                    b.contains_point(&gtk4::graphene::Point::new(x as f32, y as f32))
                });
                if !inside {
                    this.close();
                }
            });
        }
        backdrop.add_controller(outside);
        let keys = EventControllerKey::new();
        {
            let weak = Rc::downgrade(&this);
            keys.connect_key_pressed(move |_, key, _, _| match weak.upgrade() {
                Some(this) if key == gdk::Key::Escape => {
                    this.close();
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            });
        }
        this.win.add_controller(keys);
        this
    }

    /// Takes on the look of the preset, and stands by the bar.
    pub fn apply(&self, look: &LookConfig, bar_edge: Edge) {
        self.css.load_from_string(&css(look));
        let top = matches!(bar_edge, Edge::Top);
        self.card
            .set_valign(if top { Align::Start } else { Align::End });
        self.card.set_margin_top(8);
        self.card.set_margin_bottom(8);
        self.card.set_margin_end(8);
        self.card.set_margin_start(8);
    }

    fn event(&self, what: &str) {
        if let Some(cb) = &self.on_event {
            cb(what);
        }
    }

    pub fn toggle(self: &Rc<Self>) {
        if self.win.is_visible() {
            self.close();
        } else {
            self.open();
        }
    }

    /// Super+Ctrl+A: opens the panel at the accessibility page, or closes it when that page is up.
    pub fn toggle_accessibility(self: &Rc<Self>) {
        if self.win.is_visible() && self.page.get() == Page::Access {
            self.close();
        } else {
            self.open_at(Page::Access);
        }
    }

    pub fn open(self: &Rc<Self>) {
        self.open_at(Page::Main);
    }

    /// Opens the panel on the page given.
    fn open_at(self: &Rc<Self>, to: Page) {
        self.forget_choices();
        self.stop_search();
        self.page.set(to);
        if to == Page::Bluetooth {
            self.start_search();
        }
        self.shot_choices.set(false);
        self.win.present();
        self.event("quick:opened");
        self.refresh();
        self.look_for_networks();
        // the media card's position moves on its own while the panel is open
        let session = self.session.get() + 1;
        self.session.set(session);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let mut ticks = 0u32;
            loop {
                glib::timeout_future(std::time::Duration::from_secs(1)).await;
                let Some(this) = weak.upgrade() else {
                    return;
                };
                if !this.win.is_visible() || this.session.get() != session {
                    return;
                }
                if this.stale.replace(false) {
                    // a part waited for a drop-down to close or a slider to be let go
                    this.refresh();
                    continue;
                }
                let page = this.page.get();
                drop(this);
                match page {
                    // a switch or the text size changed elsewhere (a key, the settings file) is followed
                    Page::Access => {
                        let now = gio::spawn_blocking(access_page::access_now).await.ok();
                        let Some(this) = weak.upgrade() else {
                            return;
                        };
                        if this.session.get() == session
                            && this.page.get() == Page::Access
                            && now.is_some_and(|key| this.access_changed(&key))
                        {
                            this.refresh();
                        }
                    }
                    // a program or an output that comes or goes, or a level changed elsewhere
                    Page::Sound => {
                        let now = gio::spawn_blocking(sound_now).await.ok();
                        let Some(this) = weak.upgrade() else {
                            return;
                        };
                        if this.session.get() == session
                            && this.page.get() == Page::Sound
                            && now.is_some_and(|key| key != *this.sound_key.borrow())
                        {
                            this.refresh();
                        }
                    }
                    Page::Main => {
                        let now = gio::spawn_blocking(|| {
                            let helping = shell_services::control::access().is_some_and(|a| a.any_on());
                            (media::now_playing(), helping)
                        })
                        .await;
                        let Some(this) = weak.upgrade() else {
                            return;
                        };
                        if this.session.get() != session {
                            return;
                        }
                        let Ok((track, helping)) = now else {
                            continue;
                        };
                        // the accessibility tile comes and goes with the options that help
                        if this.page.get() == Page::Main && helping != this.helping.get() {
                            this.refresh();
                        }
                        this.show_playing(track);
                    }
                    // a device connected or disconnected elsewhere is followed; never while a question is answered
                    Page::Bluetooth => {
                        let Some(this) = weak.upgrade() else {
                            return;
                        };
                        ticks += 1;
                        if ticks % 3 == 0 && Bluez::get().question().is_none() {
                            this.refresh();
                        }
                    }
                    _ => {}
                }
            }
        });
    }

    /// A new look for networks takes seconds: what was seen last is shown at once, and then what is there now. Just
    /// after start or sleep nothing was seen at all, so the Wi-Fi page goes on looking for a while.
    fn look_for_networks(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let _ = gio::spawn_blocking(system::scan_wifi).await;
            for wait in [3, 4, 6] {
                glib::timeout_future(std::time::Duration::from_secs(wait)).await;
                let Some(this) = weak.upgrade() else {
                    return;
                };
                if !this.win.is_visible() || this.page.get() != Page::Network {
                    return;
                }
                this.refresh();
                if !this.looking.get() {
                    return;
                }
            }
        });
    }

    /// What plays now: a new track or a new player draws the panel again, the same one moves its bar in place.
    fn show_playing(self: &Rc<Self>, now: Option<Track>) {
        if !self.win.is_visible() || self.page.get() != Page::Main {
            return;
        }
        let same = match (&now, self.media_view.borrow().as_ref()) {
            (Some(track), Some(view)) => {
                view.track.player == track.player && view.track.track_id == track.track_id
            }
            (None, None) => true,
            _ => false,
        };
        match (same, &now) {
            (true, Some(track)) => {
                if let Some(view) = self.media_view.borrow().as_ref() {
                    view.update(track);
                }
            }
            (true, None) => {}
            (false, _) => self.refresh(),
        }
    }
    pub fn close(&self) {
        if !self.win.is_visible() {
            return;
        }
        self.turn.set(self.turn.get() + 1);
        let asked = self.asking.borrow_mut().take().is_some();
        self.stop_search();
        self.win.set_visible(false);
        // what was typed or shown as a password does not stay in the panel, to be seen at its next opening
        let shown_password = self.reveal.replace(false);
        self.hot_step.set(HotStep::Shown);
        if asked || shown_password || matches!(self.page.get(), Page::Network | Page::Hotspot) {
            self.clear();
        }
        self.event("quick:closed");
    }

    /// Takes everything off the panel.
    fn clear(&self) {
        let parts = self.parts.take();
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        drop(parts);
        *self.media_view.borrow_mut() = None;
    }

    /// What was asked, typed or shown on a page does not stay for the next one.
    fn forget_choices(&self) {
        self.asking.borrow_mut().take();
        self.picking.set(false);
        self.note.borrow_mut().take();
        // a shown password leaves the widgets at once, not only when the next page has been read
        if self.reveal.replace(false) {
            self.clear();
        }
        self.net_forget.borrow_mut().take();
        self.hot_step.set(HotStep::Shown);
        self.hidden_open.set(false);
    }

    /// Starts a drawing of the page. Another page than the one drawn starts from an empty panel.
    fn sheet<'a>(&self, now: Option<&'a Now>) -> Sheet<'a> {
        if self.drawn_page.replace(Some(self.page.get())) != Some(self.page.get()) {
            self.clear();
        }
        Sheet::new(self.body.clone(), self.parts.take(), now)
    }

    /// Ends a drawing.
    fn done(&self, sheet: Sheet) {
        let (parts, later) = sheet.finish();
        *self.parts.borrow_mut() = parts;
        self.stale.set(later);
    }

    /// For the tests: where the named controls are, told once they have their places. Only with an event log.
    fn tell_places(self: &Rc<Self>) {
        if self.on_event.is_none() {
            return;
        }
        let (weak, turn) = (Rc::downgrade(self), self.turn.get());
        glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
            let Some(this) = weak.upgrade() else {
                return;
            };
            if !this.win.is_visible() || this.turn.get() != turn {
                return;
            }
            let mut found = Vec::new();
            panel::places(this.body.upcast_ref(), this.win.upcast_ref(), "qs-", &mut found);
            this.event(&format!("quick:at {}", found.join(" ")));
        });
    }

    /// Leaves the search for devices: discovery stops, BlueZ is no longer answered, and what is held is refused.
    fn stop_search(&self) {
        self.forgetting.borrow_mut().take();
        if self.page.get() == Page::Bluetooth {
            Bluez::get().scan_stop();
        }
    }

    /// Starts looking for devices nearby, and answering the questions BlueZ asks while one is paired.
    fn start_search(self: &Rc<Self>) {
        self.listen();
        Bluez::get().scan_start();
    }

    /// Once: BlueZ's changes draw the Bluetooth page again, when what it shows of them changed.
    fn listen(self: &Rc<Self>) {
        if self.listening.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        Bluez::get().on_change(move || {
            let Some(this) = weak.upgrade() else {
                return false;
            };
            if this.win.is_visible() {
                if this.page.get() == Page::Bluetooth && this.pairing_key() != *this.drawn.borrow() {
                    this.refresh();
                }
            }
            true
        });
    }

    /// Asks the system how things stand and draws the panel again.
    fn refresh(self: &Rc<Self>) {
        self.turn.set(self.turn.get() + 1);
        let turn = self.turn.get();
        let weak = Rc::downgrade(self);
        let page = self.page.get();
        let reveal = self.reveal.get();
        glib::spawn_future_local(async move {
            let Ok(now) = gio::spawn_blocking(move || read(page, reveal)).await else {
                return;
            };
            if let Some(this) = weak.upgrade()
                && this.turn.get() == turn
            {
                this.draw(&now);
                this.event("quick:drawn");
                this.tell_places();
            }
        });
    }

    /// Does something that takes a while, then shows the result.
    fn then_refresh(
        self: &Rc<Self>,
        what: impl FnOnce() -> bool + Send + 'static,
        failed: &'static str,
    ) {
        self.then_do(what, failed, |_, _| {});
    }

    /// The same, with something to do with the panel before it is drawn again: `after` is told whether it worked.
    fn then_do(
        self: &Rc<Self>,
        what: impl FnOnce() -> bool + Send + 'static,
        failed: &'static str,
        after: impl FnOnce(&Rc<Self>, bool) + 'static,
    ) {
        // what was being read before this change is not drawn over it
        self.turn.set(self.turn.get() + 1);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let ok = gio::spawn_blocking(what).await.unwrap_or(false);
            if let Some(this) = weak.upgrade() {
                *this.note.borrow_mut() = (!ok).then(|| failed.to_owned());
                after(&this, ok);
                if this.win.is_visible() {
                    this.refresh();
                }
            }
        });
    }

    fn draw(self: &Rc<Self>, now: &Now) {
        self.looking.set(
            self.page.get() == Page::Network
                && now.network.wifi_on == Some(true)
                && now.networks.is_empty(),
        );
        let mut sheet = self.sheet(Some(now));
        match self.page.get() {
            Page::Main => self.draw_main(&mut sheet, now),
            Page::Bluetooth => self.draw_bluetooth(&mut sheet, now),
            Page::Sound => self.draw_sound(&mut sheet, now),
            Page::Network => self.draw_network(&mut sheet, now),
            Page::Hotspot => self.draw_hotspot(&mut sheet, now),
            Page::Edit => self.draw_tiles(&mut sheet, now),
            Page::Access => self.draw_access(&mut sheet, now),
        }
        self.done(sheet);
        if self.page.get() == Page::Edit {
            self.focus_moved_tile();
        }
    }

    /// The note of the last thing that failed, when there is one.
    fn note_part(&self, sheet: &mut Sheet) {
        if let Some(note) = self.note.borrow().as_ref() {
            sheet.still("note", note, || {
                let label = Label::new(Some(note));
                label.set_wrap(true);
                label.set_xalign(0.0);
                label
            });
        }
    }

    fn draw_main(self: &Rc<Self>, sheet: &mut Sheet, now: &Now) {
        // the tiles in the order the person chose, four in a row; a tile with nothing to show now is left out. The
        // accessibility tile shows by itself while one of the options that help are on.
        let helping = now.access.as_ref().is_some_and(|a| a.any_on());
        self.helping.set(helping);
        let panel = if helping {
            quick_tiles::with_shown(&now.tiles, Tile::Access)
        } else {
            now.tiles.clone()
        };
        // all that the tiles' buttons are made from
        let state = format!(
            "{:?}",
            (
                now.network.wifi_on,
                now.bluetooth,
                &now.mode,
                now.quiet,
                now.night,
                now.awake,
                now.text.map(|t| t.factor),
                now.access.as_ref().map(|a| a.any_on()),
                now.tablet,
                now.hotspot.as_ref().map(|spot| spot.on),
                system::airplane_began(),
            )
        );
        for (place, tiles) in quick_tiles::rows(&panel).into_iter().enumerate() {
            sheet.still(&format!("tiles-{place}"), &format!("{tiles:?}{state}"), || {
                let line = GtkBox::new(Orientation::Horizontal, 8);
                line.set_homogeneous(true);
                for &tile in &tiles {
                    if self.tile_for(&line, tile, now)
                        && let Some(button) = line.last_child()
                    {
                        button.set_widget_name(&format!("qs-tile-{}", tile.id()));
                    }
                }
                line.set_visible(line.first_child().is_some());
                // a short row keeps the width of the others: its tiles are not stretched over the gap
                let drawn = std::iter::successors(line.first_child(), WidgetExt::next_sibling).count();
                if drawn > 0 {
                    for _ in drawn..quick_tiles::ROW {
                        line.append(&GtkBox::new(Orientation::Horizontal, 0));
                    }
                }
                line
            });
        }

        match &now.media {
            Some(track) => {
                let key = format!("{:?}", (&track.player, &track.track_id, track.length, track.can_seek));
                sheet.live("media", &key, || {
                    let card = self.media_card(track);
                    let weak = Rc::downgrade(self);
                    let update: sheet::Update = Box::new(move |now: &Now| {
                        if let (Some(this), Some(track)) = (weak.upgrade(), &now.media)
                            && let Some(view) = this.media_view.borrow().as_ref()
                        {
                            view.update(track);
                        }
                    });
                    (card.upcast(), update)
                });
            }
            None => {
                self.media_view.borrow_mut().take();
            }
        }
        if let Some(words) = now.connectivity {
            sheet.still("connectivity", words, || Label::new(Some(words)));
        }
        self.note_part(sheet);
        // who uses the microphone, the camera or the screen now, by name, while one does
        let lines = now.privacy.lines().join("\n");
        if !lines.is_empty() {
            sheet.still("privacy", &lines, || {
                let label = Label::new(Some(&lines));
                label.set_wrap(true);
                label.set_xalign(0.0);
                label
            });
        }

        if let Some((percent, _)) = now.volume {
            // the slider goes to 150 when that is allowed, or while another program has set it above 100
            let most = if now.boost || percent > 100 { system::BOOSTED } else { 100 };
            sheet.live("volume", &most.to_string(), || self.volume_row(most));
        }
        // a choice only where there is one to make
        if now.outputs.len() > 1 {
            self.choices(sheet, "out", &now.outputs, system::use_output, "Could not switch the sound");
        }
        if now.sources.len() > 1 {
            self.choices(sheet, "src", &now.sources, system::use_source, "Could not switch the microphone");
        }
        // while something records, its level can be changed here
        if now.mic.is_some() {
            sheet.live("mic", "", || {
                let icon = Image::new();
                let level = slider(&icon, 0, |percent| {
                    system::set_volume(SOURCE, percent);
                });
                let row = level.row.clone();
                let update: sheet::Update = Box::new(move |now: &Now| {
                    if let Some((percent, muted)) = now.mic {
                        icon.set_icon_name(Some(if muted {
                            "microphone-sensitivity-muted-symbolic"
                        } else {
                            "audio-input-microphone-symbolic"
                        }));
                        level.show(f64::from(percent), now.read);
                    }
                });
                (row.upcast(), update)
            });
        }
        // a backlight is set by the screen itself; without one the compositor dims in software
        if let Some(percent) = now.brightness.or(now.dim) {
            let software = now.brightness.is_none();
            sheet.live("brightness", "", || {
                let icon = Image::from_icon_name("display-brightness-symbolic");
                icon.set_margin_start(9);
                icon.set_margin_end(9);
                let level = slider(&icon, percent, move |percent| {
                    if software {
                        // the compositor takes 20 to 100 only
                        shell_services::control::screen_dim(&percent.max(20).to_string());
                    } else {
                        system::set_brightness(percent);
                    }
                });
                level.scale.set_widget_name("qs-brightness");
                let row = level.row.clone();
                let update: sheet::Update = Box::new(move |now: &Now| {
                    if let Some(percent) = now.brightness.or(now.dim) {
                        level.show(f64::from(percent), now.read);
                    }
                });
                (row.upcast(), update)
            });
        }

        // the size of all text, in steps of 5%: the compositor keeps it and the shell's text follows
        if now.text.is_some() {
            sheet.live("text", "", || text_row(now));
        }

        if let Some(percent) = now.keyboard {
            sheet.live("keyboard", "", || {
                let icon = Image::from_icon_name("input-keyboard-symbolic");
                let level = slider(&icon, percent, |percent| {
                    system::set_keyboard_light(percent);
                });
                let row = level.row.clone();
                let update: sheet::Update = Box::new(move |now: &Now| {
                    if let Some(percent) = now.keyboard {
                        level.show(f64::from(percent), now.read);
                    }
                });
                (row.upcast(), update)
            });
        }

        if self.shot_choices.get() {
            let replay = shell_services::control::recording().replay.map(|r| r.seconds);
            sheet.still("shot", &format!("{replay:?}"), || self.shot_row(replay));
        }
        sheet.live("foot", "", || self.foot());
    }

    /// The volume: its mute button, its slider and the chevron to the sound page.
    fn volume_row(self: &Rc<Self>, most: u8) -> (gtk4::Widget, sheet::Update) {
        let mute = Button::new();
        mute.set_widget_name("qs-mute");
        let weak = Rc::downgrade(self);
        mute.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                // a toggle: the drawn state may be a moment old
                this.then_refresh(|| system::toggle_muted(SINK), "Could not mute");
            }
        });
        let span = Span { most: f64::from(most), ..PERCENT };
        let level = level_slider(&mute, 0.0, span, |percent| {
            system::set_volume(SINK, percent as u8);
        });
        level.scale.set_widget_name("qs-volume");
        // a chevron opens the page of programs and outputs
        let more = Button::from_icon_name("go-next-symbolic");
        more.set_tooltip_text(Some("Programs and outputs"));
        more.set_widget_name("qs-chevron");
        let weak = Rc::downgrade(self);
        more.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.open_page(Page::Sound);
            }
        });
        let row = level.row.clone();
        row.append(&more);
        // above 100% the number is red, as on the volume card: under the hand too
        let number = level.number.clone();
        level.scale.connect_value_changed(move |scale| mark_loud(&number, scale.value().round() > 100.0));
        mark_loud(&level.number, false);
        let update: sheet::Update = Box::new(move |now: &Now| {
            if let Some((percent, muted)) = now.volume {
                mark_loud(&level.number, percent > 100);
                mute.set_icon_name(if muted {
                    "audio-volume-muted-symbolic"
                } else {
                    "audio-volume-high-symbolic"
                });
                mute.set_tooltip_text(Some(if muted { "Unmute" } else { "Mute" }));
                level.show(f64::from(percent), now.read);
            }
        });
        (row.upcast(), update)
    }

    /// The foot of the panel: the pages' buttons, the battery, the camera and Settings.
    fn foot(self: &Rc<Self>) -> (gtk4::Widget, sheet::Update) {
        let foot = GtkBox::new(Orientation::Horizontal, 8);
        let battery = Label::new(None);
        battery.set_hexpand(true);
        battery.set_xalign(0.0);
        // cut, never wrapped: a second line would move every row above the foot
        battery.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        // at the left: the buttons on the right keep their places
        let nets = Button::from_icon_name("network-wireless-symbolic");
        nets.set_tooltip_text(Some("Networks and VPN"));
        nets.set_widget_name("qs-net");
        let weak = Rc::downgrade(self);
        nets.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.open_page(Page::Network);
            }
        });
        foot.append(&nets);
        let edit = Button::from_icon_name("document-edit-symbolic");
        edit.set_tooltip_text(Some("Choose the tiles"));
        edit.set_widget_name("qs-edit");
        let weak = Rc::downgrade(self);
        edit.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.open_page(Page::Edit);
            }
        });
        foot.append(&edit);
        foot.append(&battery);
        let shot = Button::from_icon_name("camera-photo-symbolic");
        shot.set_tooltip_text(Some("Screenshot and screen recording"));
        let weak = Rc::downgrade(self);
        shot.connect_clicked(move |_| {
            let Some(this) = weak.upgrade() else { return };
            // only the compositor's own shell may ask for a delayed picture: any other goes straight to the area
            if shell_parts::guard::started_by_compositor() {
                this.shot_choices.set(!this.shot_choices.get());
                this.event("quick:shot-choices");
                this.refresh();
            } else {
                this.screenshot_area();
            }
        });
        foot.append(&shot);
        let settings = Button::from_icon_name("emblem-system-symbolic");
        settings.set_tooltip_text(Some("Settings"));
        let weak = Rc::downgrade(self);
        settings.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.close();
                let mut command = std::process::Command::new("zohara-settings");
                shell_services::child_env::restore(&mut command);
                match command.spawn() {
                    Ok(mut child) => {
                        std::thread::spawn(move || child.wait());
                    }
                    Err(e) => eprintln!("shell-surface: could not open Settings: {e}"),
                }
            }
        });
        foot.append(&settings);
        let update: sheet::Update = Box::new(move |now: &Now| {
            // short, so that it is not cut beside the buttons
            let text = now.battery.map(|b| {
                if b.charging { format!("{}%, charging", b.percent) } else { format!("Battery {}%", b.percent) }
            });
            battery.set_text(text.as_deref().unwrap_or_default());
        });
        (foot.upcast(), update)
    }

    /// The rows above the camera button: a picture of an area, or of the screen now or after a delay; under it a
    /// recording, and instant replay on or off (`replay`: the seconds it keeps while it runs).
    fn shot_row(self: &Rc<Self>, replay: Option<u32>) -> GtkBox {
        let rows = GtkBox::new(Orientation::Vertical, 8);
        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.set_homogeneous(true);
        let area = Button::with_label("Area");
        let weak = Rc::downgrade(self);
        area.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.screenshot_area();
            }
        });
        row.append(&area);
        for seconds in DELAYS {
            let text = if seconds == 0 { "Now".to_owned() } else { format!("In {seconds} s") };
            let button = Button::with_label(&text);
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                let Some(this) = weak.upgrade() else { return };
                this.close();
                if !shell_services::control::screenshot_after(seconds) {
                    eprintln!("shell-surface: could not ask the compositor for a screenshot");
                    return;
                }
                if let Some(count) = this.on_delay.borrow().clone() {
                    count(seconds);
                }
            });
            row.append(&button);
        }
        // the keys go to the first choice, once it is on the panel
        area.connect_map(|area| {
            let area = area.clone();
            glib::idle_add_local_once(move || {
                area.grab_focus();
            });
        });
        rows.append(&row);
        rows.append(&self.record_row(replay));
        rows
    }

    fn record_row(self: &Rc<Self>, replay: Option<u32>) -> GtkBox {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.set_homogeneous(true);
        let record = Button::with_label("Record");
        record.set_tooltip_text(Some("Choose what to record (Super+Shift+R)"));
        let weak = Rc::downgrade(self);
        record.connect_clicked(move |_| {
            let Some(this) = weak.upgrade() else { return };
            // the panel closes first, so that the area can be picked on the screen
            this.close();
            if !shell_services::control::record_pick() {
                eprintln!("shell-surface: could not ask the compositor for a recording");
            }
        });
        row.append(&record);
        let on = replay.is_some();
        let toggle = Button::with_label(if on { "Replay: on" } else { "Replay: off" });
        toggle.set_tooltip_text(Some("Instant replay keeps the last seconds, to save them with Super+Alt+G"));
        let weak = Rc::downgrade(self);
        toggle.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.event("quick:replay-toggle");
                // the compositor says the new state a moment later
                let what = move || {
                    let told = shell_services::control::replay(!on);
                    std::thread::sleep(std::time::Duration::from_millis(400));
                    told
                };
                this.then_refresh(what, "Instant replay could not be changed.");
            }
        });
        row.append(&toggle);
        if let Some(seconds) = replay {
            let save = Button::with_label(&format!("Save {seconds} s"));
            let weak = Rc::downgrade(self);
            save.connect_clicked(move |_| {
                let Some(this) = weak.upgrade() else { return };
                this.close();
                if !shell_services::control::replay_save() {
                    eprintln!("shell-surface: could not ask the compositor to save the replay");
                }
            });
            row.append(&save);
        }
        row
    }

    fn screenshot_area(self: &Rc<Self>) {
        // the panel closes first, so that the area can be picked on the screen
        self.close();
        if !shell_services::control::screenshot_area() {
            eprintln!("shell-surface: could not ask the compositor for a screenshot");
        }
    }

    /// Called with the seconds when a delayed screenshot is asked for: the count on the screen.
    pub fn set_on_delay(&self, count: Rc<dyn Fn(u8)>) {
        *self.on_delay.borrow_mut() = Some(count);
    }

    fn tile(
        self: &Rc<Self>,
        row: &GtkBox,
        icon: &str,
        name: &str,
        on: bool,
        what: impl Fn() -> bool + Clone + Send + 'static,
        failed: &'static str,
    ) {
        let button = tile_button(icon, name, on);
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.then_refresh(what.clone(), failed);
            }
        });
        row.append(&button);
    }

    /// Opens a page of the panel from another: nothing of the last page is kept.
    fn open_page(self: &Rc<Self>, to: Page) {
        self.stop_search();
        self.forget_choices();
        self.page.set(to);
        if to == Page::Bluetooth {
            self.start_search();
        }
        self.refresh();
        if to == Page::Network {
            self.look_for_networks();
        }
    }

    /// The button that goes back to the main page.
    fn back(self: &Rc<Self>) -> Button {
        let back = Button::from_icon_name("go-previous-symbolic");
        back.set_tooltip_text(Some("Back"));
        back.set_widget_name("qs-back");
        let weak = Rc::downgrade(self);
        back.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.open_page(Page::Main);
            }
        });
        back
    }

    /// A tile that opens a page of the panel instead of changing a setting.
    fn page_tile(self: &Rc<Self>, row: &GtkBox, icon: &str, name: &str, on: bool, to: Page) {
        let button = tile_button(icon, name, on);
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.open_page(to);
            }
        });
        row.append(&button);
    }

    /// One button for each choice, the one in use marked. `set` makes the choice.
    fn choices(
        self: &Rc<Self>,
        sheet: &mut Sheet,
        kind: &str,
        list: &[system::Output],
        set: fn(&str) -> bool,
        failed: &'static str,
    ) {
        for (place, out) in list.iter().enumerate() {
            let key = format!("{:?}", (&out.name, out.in_use));
            sheet.still(&format!("{kind}-{}", out.id), &key, || {
                let label = Label::new(Some(&out.name));
                label.set_xalign(0.0);
                label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                let button = Button::new();
                button.set_child(Some(&label));
                button.set_widget_name(&format!("qs-{kind}-{place}"));
                if out.in_use {
                    button.add_css_class("on");
                }
                let weak = Rc::downgrade(self);
                let id = out.id.clone();
                button.connect_clicked(move |_| {
                    if let Some(this) = weak.upgrade() {
                        let id = id.clone();
                        this.then_refresh(move || set(&id), failed);
                    }
                });
                button
            });
        }
    }

    /// The card of the track that plays: its title, its time, the three buttons and, where the player allows it, a seek bar.
    fn media_card(self: &Rc<Self>, track: &Track) -> GtkBox {
        let card = GtkBox::new(Orientation::Vertical, 6);
        let title = Label::new(Some(&shown(&track.title)));
        title.set_xalign(0.0);
        title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        card.append(&title);
        let time = Label::new(Some(&clock_text(track)));
        time.set_opacity(0.7);
        let artist = Label::new(Some(&shown(&track.artist)));
        artist.set_xalign(0.0);
        artist.set_hexpand(true);
        artist.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        artist.set_opacity(0.7);
        let line = GtkBox::new(Orientation::Horizontal, 8);
        line.append(&artist);
        line.append(&time);
        card.append(&line);

        let scale = gtk4::Scale::with_range(
            Orientation::Horizontal,
            0.0,
            seconds(track.length).max(1.0),
            1.0,
        );
        scale.set_draw_value(false);
        scale.set_hexpand(true);
        scale.set_value(seconds(track.position));
        watch_held(&scale);
        // no bar where the player cannot seek
        scale.set_visible(track.can_seek && track.length > 0);
        // a seek is sent in microseconds; while one is going, only the newest place is kept
        let busy = Rc::new(Cell::new(false));
        let wanted = Rc::new(Cell::new(None::<i64>));
        {
            let (busy, wanted, track) = (Rc::clone(&busy), Rc::clone(&wanted), track.clone());
            let end = track.length;
            scale.connect_change_value(move |_, _, value| {
                wanted.set(Some(((value.max(0.0) * 1_000_000.0) as i64).min(end)));
                if busy.replace(true) {
                    return glib::Propagation::Proceed;
                }
                let (busy, wanted, track) = (Rc::clone(&busy), Rc::clone(&wanted), track.clone());
                glib::spawn_future_local(async move {
                    while let Some(next) = wanted.take() {
                        let track = track.clone();
                        let _ = gio::spawn_blocking(move || media::seek(&track, next)).await;
                    }
                    busy.set(false);
                });
                glib::Propagation::Proceed
            });
        }
        card.append(&scale);

        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.set_halign(Align::Center);
        let previous = self.media_button("media-skip-backward-symbolic", "Previous", track, Control::Previous);
        let play = self.media_button(play_icon(track.playing), "Play or pause", track, Control::PlayPause);
        let next = self.media_button("media-skip-forward-symbolic", "Next", track, Control::Next);
        row.append(&previous);
        row.append(&play);
        row.append(&next);
        card.append(&row);

        *self.media_view.borrow_mut() = Some(MediaView {
            track: track.clone(),
            title,
            artist,
            time,
            play,
            scale,
            busy,
        });
        card
    }

    fn media_button(self: &Rc<Self>, icon: &str, tip: &str, track: &Track, what: Control) -> Button {
        let button = Button::from_icon_name(icon);
        button.set_tooltip_text(Some(tip));
        let weak = Rc::downgrade(self);
        let player = track.player.clone();
        button.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                let player = player.clone();
                this.then_refresh(move || media::control(&player, what), "Could not control the player");
            }
        });
        button
    }

    /// The head of a page: the way back and the page's name, and what else stands beside them.
    fn head(back: &Button, name: &str) -> GtkBox {
        let head = GtkBox::new(Orientation::Horizontal, 8);
        head.append(back);
        let title = Label::new(Some(name));
        title.set_hexpand(true);
        title.set_xalign(0.0);
        head.append(&title);
        head
    }

    /// The sound page: back, each program that plays (its level, mute and output), then the outputs and the
    /// microphones, each with the ports of the one in use.
    fn draw_sound(self: &Rc<Self>, sheet: &mut Sheet, now: &Now) {
        *self.sound_key.borrow_mut() = sound_key(&now.programs, &now.outputs, &now.sources);
        sheet.still("head", "", || Self::head(&self.back(), "Sound"));

        sheet.still("programs", "", || heading("Programs"));
        if now.programs.is_empty() {
            sheet.still("silent", "", || Label::new(Some("Nothing is playing sound")));
        }
        for (place, program) in now.programs.iter().enumerate() {
            let index = program.index;
            let devices: Vec<(u32, &str)> = now.outputs.iter().map(|o| (o.index, o.name.as_str())).collect();
            let here = program.sink.is_some_and(|sink| devices.iter().any(|d| d.0 == sink));
            let key = format!("{:?}", (place, &program.name, &program.icon, here, devices));
            sheet.live(&format!("program-{index}"), &key, || self.program_row(place, program, &now.outputs));
        }

        sheet.still("boost", &now.boost.to_string(), || self.boost_row(now.boost));
        sheet.still("output", "", || heading("Output"));
        // each device with its ports under it
        for device in &now.outputs {
            self.choices(sheet, "out", std::slice::from_ref(device), system::use_output, "Could not switch the sound");
            self.ports(sheet, device, system::use_output_port, "Could not switch the port");
        }
        if !now.sources.is_empty() {
            sheet.still("microphone", "", || heading("Microphone"));
            for device in &now.sources {
                self.choices(sheet, "src", std::slice::from_ref(device), system::use_source, "Could not switch the microphone");
                self.ports(sheet, device, system::use_source_port, "Could not switch the port");
            }
        }
        self.note_part(sheet);
    }

    /// The switch that lets the output's volume go to 150%.
    fn boost_row(self: &Rc<Self>, on: bool) -> GtkBox {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let label = Label::new(Some("Allow volume above 100%"));
        label.set_xalign(0.0);
        label.set_hexpand(true);
        row.append(&label);
        let switch = gtk4::Switch::new();
        switch.set_widget_name("qs-volume-boost");
        // set before the handler is connected: showing the state is not a choice
        switch.set_active(on);
        let weak = Rc::downgrade(self);
        switch.connect_active_notify(move |switch| {
            let on = switch.is_active();
            if let Some(this) = weak.upgrade() {
                this.then_refresh(move || system::set_volume_boost(on), "Could not change the volume limit");
            }
        });
        row.append(&switch);
        row
    }

    /// One program that plays: its icon and name, its output (a choice when there is more than one), then its
    /// level with a mute button at the left.
    fn program_row(
        self: &Rc<Self>,
        place: usize,
        program: &Program,
        outputs: &[system::Output],
    ) -> (gtk4::Widget, sheet::Update) {
        let card = GtkBox::new(Orientation::Vertical, 6);
        let head = GtkBox::new(Orientation::Horizontal, 8);
        head.append(&Image::from_icon_name(
            program.icon.as_deref().unwrap_or("audio-x-generic-symbolic"),
        ));
        let name = Label::new(Some(&shown(&program.name)));
        name.set_hexpand(true);
        name.set_xalign(0.0);
        name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        head.append(&name);
        card.append(&head);
        let index = program.index;
        let here = program
            .sink
            .and_then(|sink| outputs.iter().position(|o| o.index == sink));
        let sinks: Vec<u32> = outputs.iter().map(|o| o.index).collect();
        let mut picked = None;
        match here {
            Some(position) if outputs.len() > 1 => {
                // cut: a drop-down is as wide as its longest name, and would widen the panel
                let names: Vec<String> = outputs.iter().map(|o| system::plain(&o.name, PICK_CHARS)).collect();
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                let pick = DropDown::from_strings(&names);
                pick.set_widget_name(&format!("qs-program-output-{place}"));
                // set before the handler is connected: showing the place is not a choice
                pick.set_selected(position as u32);
                let sinks = sinks.clone();
                let weak = Rc::downgrade(self);
                let handler = pick.connect_selected_notify(move |dropdown| {
                    let Some(&sink) = sinks.get(dropdown.selected() as usize) else {
                        return;
                    };
                    if let Some(this) = weak.upgrade() {
                        this.then_refresh(
                            move || system::move_program(index, sink),
                            "Could not move the program",
                        );
                    }
                });
                // on its own line, so that the program's name keeps its room
                card.append(&pick);
                picked = Some((pick, handler));
            }
            Some(position) => {
                let label = Label::new(Some(&shown(&outputs[position].name)));
                label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                head.append(&label);
            }
            None => {}
        }

        let muted = Rc::new(Cell::new(program.muted));
        let mute = Button::new();
        mute.set_widget_name(&format!("qs-program-mute-{place}"));
        let weak = Rc::downgrade(self);
        let was = Rc::clone(&muted);
        mute.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                let to = !was.get();
                this.then_refresh(
                    move || system::set_program_muted(index, to),
                    "Could not mute the program",
                );
            }
        });
        let level = slider(&mute, program.volume, move |percent| {
            system::set_program_volume(index, percent);
        });
        level.scale.set_widget_name(&format!("qs-program-level-{place}"));
        card.append(&level.row);

        let weak = Rc::downgrade(self);
        // what was set last from outside, told to the tests
        let told = Cell::new(program.volume);
        let update: sheet::Update = Box::new(move |now: &Now| {
            let Some(program) = now.programs.iter().find(|p| p.index == index) else {
                return;
            };
            muted.set(program.muted);
            mute.set_icon_name(if program.muted {
                "audio-volume-muted-symbolic"
            } else {
                "audio-volume-high-symbolic"
            });
            mute.set_tooltip_text(Some(if program.muted { "Unmute" } else { "Mute" }));
            if level.show(f64::from(program.volume), now.read)
                && told.replace(program.volume) != program.volume
                && let Some(this) = weak.upgrade()
            {
                this.event(&format!("quick:level {place} {}", program.volume));
            }
            if let Some((pick, handler)) = &picked
                && let Some(position) = program.sink.and_then(|sink| sinks.iter().position(|s| *s == sink))
                && pick.selected() != position as u32
            {
                pick.block_signal(handler);
                pick.set_selected(position as u32);
                pick.unblock_signal(handler);
            }
        });
        (card.upcast(), update)
    }

    /// The ports of a device, one button each, set in under it, the one in use marked. A device with one port has none
    /// to show.
    fn ports(
        self: &Rc<Self>,
        sheet: &mut Sheet,
        device: &system::Output,
        set: fn(&str, &str) -> bool,
        failed: &'static str,
    ) {
        if device.ports.len() < 2 {
            return;
        }
        for port in &device.ports {
            let in_use = device.port.as_deref() == Some(port.id.as_str());
            let key = format!("{:?}", (&port.name, in_use));
            sheet.still(&format!("port-{}-{}", device.id, port.id), &key, || {
                let label = Label::new(Some(&port.name));
                label.set_xalign(0.0);
                label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                let button = Button::new();
                button.set_child(Some(&label));
                button.set_margin_start(24);
                if in_use {
                    button.add_css_class("on");
                }
                let weak = Rc::downgrade(self);
                let (device_id, port_id) = (device.id.clone(), port.id.clone());
                button.connect_clicked(move |_| {
                    if let Some(this) = weak.upgrade() {
                        let (device_id, port_id) = (device_id.clone(), port_id.clone());
                        this.then_refresh(move || set(&device_id, &port_id), failed);
                    }
                });
                button
            });
        }
    }

    /// The Bluetooth page: back, the switch, and each paired device with its battery and a connect or disconnect button.
    fn draw_bluetooth(self: &Rc<Self>, sheet: &mut Sheet, now: &Now) {
        sheet.still("head", &format!("{:?}", now.bluetooth), || self.bluetooth_head(now.bluetooth));

        if now.bluetooth == Some(false) {
            sheet.still("off", "", || Label::new(Some("Bluetooth is off")));
        } else if now.devices.is_empty() {
            sheet.still("none", "", || Label::new(Some("No paired devices")));
        }
        // the same question keeps its card, and what is typed in it
        if let Some(question) = Bluez::get().question() {
            let key = format!("{:?}@{}", question.ask, question.device);
            sheet.still("question", &key, || self.question_card(&question));
        }
        // nothing can be connected while it is off
        let reachable = if now.bluetooth == Some(false) { &[][..] } else { &now.devices[..] };
        for (place, device) in reachable.iter().enumerate() {
            let forgetting = self.forgetting.borrow().as_deref() == Some(device.path.as_str());
            let battery = device.battery.filter(|_| device.connected);
            let key = format!("{:?}", (place, &device.name, device.connected, battery, forgetting));
            sheet.still(&format!("device-{}", device.path), &key, || self.device_row(place, device, forgetting));
        }
        if now.bluetooth != Some(false) {
            self.nearby_parts(sheet);
        }
        self.note_part(sheet);
        *self.drawn.borrow_mut() = self.pairing_key();
    }

    fn bluetooth_head(self: &Rc<Self>, state: Option<bool>) -> GtkBox {
        let back = Button::from_icon_name("go-previous-symbolic");
        back.set_tooltip_text(Some("Back"));
        back.set_widget_name("qs-back");
        let weak = Rc::downgrade(self);
        back.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.open_page(Page::Main);
            }
        });
        let head = Self::head(&back, "Bluetooth");
        if let Some(on) = state {
            let switch = Button::with_label(if on { "On" } else { "Off" });
            switch.set_widget_name("qs-bt-switch");
            if on {
                switch.add_css_class("on");
            }
            let weak = Rc::downgrade(self);
            switch.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.then_refresh(move || system::set_bluetooth(!on), "Could not switch Bluetooth");
                }
            });
            head.append(&switch);
        }
        head
    }

    /// One paired device, with the question under it while its removal waits.
    fn device_row(self: &Rc<Self>, place: usize, device: &Device, forgetting: bool) -> GtkBox {
        let card = GtkBox::new(Orientation::Vertical, 10);
        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.append(&Image::from_icon_name("bluetooth-symbolic"));
        let name = Label::new(Some(&shown(&device.name)));
        name.set_hexpand(true);
        name.set_xalign(0.0);
        name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        row.append(&name);
        if let Some(level) = device.battery.filter(|_| device.connected) {
            row.append(&Label::new(Some(&format!("{level}%"))));
        }
        let (path, connect) = (device.path.clone(), !device.connected);
        let button = Button::with_label(if connect { "Connect" } else { "Disconnect" });
        button.set_widget_name(&format!("qs-bt-connect-{place}"));
        if device.connected {
            button.add_css_class("on");
        }
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                let path = path.clone();
                this.then_refresh(
                    move || system::set_device_connected(&path, connect),
                    "Could not change the connection",
                );
            }
        });
        // before the connect button, so that the connect button keeps its place at the right
        let forget = Button::with_label("Forget");
        forget.set_widget_name(&format!("qs-bt-forget-{place}"));
        let weak = Rc::downgrade(self);
        let path = device.path.clone();
        forget.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                *this.forgetting.borrow_mut() = Some(path.clone());
                this.refresh();
            }
        });
        row.append(&forget);
        row.append(&button);
        card.append(&row);
        if forgetting {
            card.append(&self.forget_question(&device.path, &device.name));
        }
        card
    }

    /// Asked before a paired device is forgotten: Forget or Keep.
    fn forget_question(self: &Rc<Self>, path: &str, name: &str) -> GtkBox {
        let card = GtkBox::new(Orientation::Vertical, 6);
        let text = Label::new(Some(&format!("Forget {}? You will need to pair it again.", shown(name))));
        text.set_wrap(true);
        text.set_xalign(0.0);
        card.append(&text);
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let yes = Button::with_label("Forget");
        yes.set_widget_name("qs-bt-forget-yes");
        let weak = Rc::downgrade(self);
        let device = path.to_owned();
        yes.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.forget_device(&device);
            }
        });
        let keep = Button::with_label("Keep");
        let weak = Rc::downgrade(self);
        keep.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.forgetting.borrow_mut().take();
                this.refresh();
            }
        });
        row.append(&yes);
        row.append(&keep);
        card.append(&row);
        card
    }

    fn forget_device(self: &Rc<Self>, path: &str) {
        self.forgetting.borrow_mut().take();
        let weak = Rc::downgrade(self);
        Bluez::get().forget(path, move |ok| {
            if let Some(this) = weak.upgrade() {
                *this.note.borrow_mut() = (!ok).then(|| "Could not forget the device.".to_owned());
                if this.win.is_visible() {
                    this.refresh();
                }
            }
        });
    }

    /// The devices nearby that can be paired, with a Pair button each, under what the search says.
    fn nearby_parts(self: &Rc<Self>, sheet: &mut Sheet) {
        let bluez = Bluez::get();
        sheet.still("nearby", "", || heading("Nearby devices"));
        let started = bluez.started();
        let status = match bluez.search() {
            _ if started.is_some() && bluez.stopped() => STOPPED,
            _ if started.is_some() => "Pairing. This can take a minute.",
            Some(search) if search != Search::Looking => search.sentence(),
            _ if bluez.found().is_empty() => Search::Looking.sentence(),
            _ => "",
        };
        if !status.is_empty() {
            sheet.still("status", status, || {
                let label = Label::new(Some(status));
                label.set_wrap(true);
                label.set_xalign(0.0);
                label
            });
        }
        for (place, device) in bluez.found().into_iter().enumerate() {
            let key = format!("{:?}", (place, &device.name, icon_names(device.kind), started.is_some()));
            sheet.still(&format!("found-{}", device.path), &key, || {
                let row = GtkBox::new(Orientation::Horizontal, 8);
                row.append(&Image::from_gicon(&gio::ThemedIcon::from_names(icon_names(device.kind))));
                let name = Label::new(Some(&shown(&device.name)));
                name.set_hexpand(true);
                name.set_xalign(0.0);
                name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                row.append(&name);
                let pair = Button::with_label("Pair");
                pair.set_widget_name(&format!("qs-bt-pair-{place}"));
                pair.set_sensitive(started.is_none());
                let weak = Rc::downgrade(self);
                let path = device.path.clone();
                pair.connect_clicked(move |_| {
                    if let Some(this) = weak.upgrade() {
                        this.pair_device(&path);
                    }
                });
                row.append(&pair);
                row
            });
        }
    }

    /// What the Bluetooth page shows of the search, as text: a change in it draws the page again.
    fn pairing_key(&self) -> String {
        let bluez = Bluez::get();
        let question = bluez.question().map(|q| format!("{:?}@{}", q.ask, q.device));
        // while something is typed, devices coming and going do not draw the page again
        let typing = bluez.question().is_some_and(|q| matches!(q.ask, Ask::Pin | Ask::Passkey));
        format!(
            "{question:?}|{:?}|{:?}|{:?}|{:?}",
            bluez.started(),
            (!typing).then(|| bluez.found()),
            bluez.search(),
            self.note.borrow()
        )
    }

    /// The question BlueZ asks: Yes and No, a PIN or a passkey typed here, or a code only shown. Cancel is always there.
    fn question_card(self: &Rc<Self>, question: &Question) -> GtkBox {
        let card = GtkBox::new(Orientation::Vertical, 8);
        let text = Label::new(Some(&ask_sentence(&question.ask, &shown(&question.name))));
        text.set_wrap(true);
        text.set_xalign(0.0);
        card.append(&text);
        match &question.ask {
            Ask::Compare(_) | Ask::Allow => {
                let row = GtkBox::new(Orientation::Horizontal, 8);
                let yes = Button::with_label("Yes");
                yes.add_css_class("on");
                yes.set_widget_name("qs-bt-yes");
                yes.connect_clicked(|_| {
                    Bluez::get().answer(true);
                });
                let no = Button::with_label("No");
                no.connect_clicked(|_| {
                    Bluez::get().answer(false);
                });
                row.append(&yes);
                row.append(&no);
                card.append(&row);
            }
            Ask::Pin | Ask::Passkey => {
                let entry = PasswordEntry::new();
                entry.set_show_peek_icon(true);
                let (prompt, retry) = if question.ask == Ask::Pin {
                    ("PIN, then Enter", "Not a PIN the device takes. Try again.")
                } else {
                    ("Six digits, then Enter", "Not a code. Type six digits.")
                };
                entry.set_placeholder_text(Some(prompt));
                entry.connect_activate(move |entry| {
                    // the text is handed to BlueZ and not kept anywhere else
                    if Bluez::get().answer_text(entry.text().as_str()) {
                        entry.set_text("");
                    } else {
                        entry.set_placeholder_text(Some(retry));
                        entry.set_text("");
                    }
                });
                // it takes the keyboard once it is on the page: before that there is no window to give it
                entry.connect_map(|entry| {
                    let entry = entry.clone();
                    glib::idle_add_local_once(move || {
                        entry.grab_focus();
                    });
                });
                card.append(&entry);
            }
            Ask::Type(_) => {}
        }
        let cancel = Button::with_label("Cancel pairing");
        cancel.connect_clicked(|_| Bluez::get().cancel());
        card.append(&cancel);
        card
    }

    /// Pairs the device the person chose; the page shows the answer.
    fn pair_device(self: &Rc<Self>, path: &str) {
        self.note.borrow_mut().take();
        let weak = Rc::downgrade(self);
        Bluez::get().pair(path, move |result| {
            let Some(this) = weak.upgrade() else {
                return;
            };
            *this.note.borrow_mut() = Some(match result {
                Ok(()) => "Paired and connected.".to_owned(),
                Err(text) => text,
            });
            if this.win.is_visible() && this.page.get() == Page::Bluetooth {
                this.refresh();
            }
        });
        self.refresh();
    }

    /// The first `most` networks of a scan, and the one a password is typed for, whether the scan saw it or not.
    fn listed(&self, networks: &[WifiNetwork], most: usize) -> Vec<WifiNetwork> {
        let mut list: Vec<WifiNetwork> = networks.iter().take(most).cloned().collect();
        if let Some(asked) = self.asking.borrow().as_ref()
            && !list.iter().any(|n| n.name == asked.name)
        {
            list.push(asked.clone());
        }
        list
    }

    /// Connects to a network, asking for its password first when it is secured and new.
    fn pick(self: &Rc<Self>, net: &WifiNetwork) {
        if self.picking.get() || self.asking.borrow().as_ref().is_some_and(|a| a.name == net.name) {
            return;
        }
        // another network is pressed: the password asked before is given up
        let had = self.asking.borrow_mut().take().is_some();
        self.picking.set(true);
        if had {
            self.refresh();
        }
        let weak = Rc::downgrade(self);
        let net = net.clone();
        let (session, page) = (self.session.get(), self.page.get());
        glib::spawn_future_local(async move {
            let name = net.name.clone();
            let known = gio::spawn_blocking(move || system::wifi_is_known(&name))
                .await
                .unwrap_or(false);
            let Some(this) = weak.upgrade() else {
                return;
            };
            // the panel or the page was left meanwhile
            if !this.picking.get() || this.session.get() != session || this.page.get() != page {
                return;
            }
            if known || !net.secured {
                let name = net.name.clone();
                this.then_do(
                    move || system::connect_wifi(&name, None),
                    "Could not connect",
                    |this, _| this.picking.set(false),
                );
                return;
            }
            this.picking.set(false);
            *this.asking.borrow_mut() = Some(net);
            this.refresh();
        });
    }

    /// The field for a network's password, under its row. It takes the keyboard once it is on the panel.
    fn password_entry(self: &Rc<Self>, net: &WifiNetwork) -> PasswordEntry {
        let entry = PasswordEntry::new();
        entry.set_show_peek_icon(true);
        entry.set_placeholder_text(Some("Password, then Enter"));
        entry.set_widget_name("qs-net-password");
        let weak = Rc::downgrade(self);
        let name = net.name.clone();
        entry.connect_activate(move |entry| {
            let Some(this) = weak.upgrade() else {
                return;
            };
            let password = entry.text().to_string();
            entry.set_sensitive(false);
            // one join at a time
            this.picking.set(true);
            let name = name.clone();
            this.then_do(
                move || system::connect_wifi(&name, Some(&password)),
                "Could not connect. Check the password.",
                |this, _| {
                    this.picking.set(false);
                    this.asking.borrow_mut().take();
                },
            );
        });
        let weak = Rc::downgrade(self);
        entry.connect_map(move |entry| {
            let (entry, weak) = (entry.clone(), weak.clone());
            glib::idle_add_local_once(move || {
                entry.grab_focus();
                if let Some(this) = weak.upgrade() {
                    this.event("quick:password");
                }
            });
        });
        entry
    }
}

/// Longest output name in a program's drop-down.
const PICK_CHARS: usize = 32;

/// The widgets under `from` named `qs-...` that are shown, as `name=x,y,width,height` in the window.
/// A small heading over a part of a page.
fn heading(text: &str) -> Label {
    let label = Label::new(Some(text));
    label.set_xalign(0.0);
    label.add_css_class("dim-label");
    label
}

/// Most characters of a tile's name that are drawn; a longer one is cut.
const TILE_CHARS: i32 = 13;

/// A tile: an icon over its name, marked when it is on.
fn tile_button(icon: &str, name: &str, on: bool) -> Button {
    let content = GtkBox::new(Orientation::Vertical, 4);
    content.append(&Image::from_icon_name(icon));
    // a long name is cut with dots, so that the tile does not grow wider than its neighbours
    let label = Label::new(Some(name));
    label.set_max_width_chars(TILE_CHARS);
    label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    content.append(&label);
    let button = Button::new();
    button.set_child(Some(&content));
    button.add_css_class("tile");
    if on {
        button.add_css_class("on");
    }
    button
}

/// The range of a level slider: from `least` to `most`, the arrow keys move by `step`, and a level is rounded to `snap`.
#[derive(Clone, Copy)]
struct Span {
    least: f64,
    most: f64,
    step: f64,
    snap: f64,
}

/// Percent: what the volume, brightness and the other levels use.
const PERCENT: Span = Span { least: 0.0, most: 100.0, step: 5.0, snap: 1.0 };
/// The size of all text: 80% to 200%, in steps of 5%.
const TEXT_SIZE: Span = Span { least: 80.0, most: 200.0, step: 5.0, snap: 5.0 };

/// A level rounded to its span's steps and kept in the span.
fn snapped(value: f64, span: Span) -> f64 {
    ((value / span.snap).round() * span.snap).clamp(span.least, span.most)
}

/// A row with a level to drag: the row, the slider, and what keeps a new reading from moving it under the hand.
struct Level {
    row: GtkBox,
    scale: Scale,
    number: Label,
    span: Span,
    handler: glib::SignalHandlerId,
    /// A change is being made.
    busy: Rc<Cell<bool>>,
    /// When the last change the person made was done.
    written: Rc<Cell<Option<Instant>>>,
}

/// Whether a level read at `read` may be set on a slider: not while it is held or its change is being made, and not
/// from a reading that began before the last change was done.
fn may_set(held: bool, busy: bool, read: Instant, written: Option<Instant>) -> bool {
    !held && !busy && written.is_none_or(|done| read >= done)
}

impl Level {
    /// Sets the level as read, unless the person is at it. True when it was set.
    fn show(&self, value: f64, read: Instant) -> bool {
        if !may_set(self.scale.has_css_class(HELD), self.busy.get(), read, self.written.get()) {
            return false;
        }
        // blocked: showing a level is no change of it
        self.scale.block_signal(&self.handler);
        self.scale.set_value(value);
        self.scale.unblock_signal(&self.handler);
        self.number.set_text(&format!("{:.0}%", snapped(value, self.span)));
        true
    }
}

/// Marks a slider while the pointer or a finger holds it.
fn watch_held(scale: &Scale) {
    // GTK's fine adjustment: held still for half a second, a slider then moves only a part of the way the hand does, and
    // the level is not where the pointer is. Shift and a press still does it.
    let controllers = scale.observe_controllers();
    for hold in (0..controllers.n_items()).filter_map(|i| controllers.item(i)?.downcast::<gtk4::GestureLongPress>().ok()) {
        hold.set_propagation_phase(gtk4::PropagationPhase::None);
    }
    let watch = gtk4::EventControllerLegacy::new();
    watch.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let held = scale.downgrade();
    watch.connect_event(move |_, event| {
        if let Some(scale) = held.upgrade() {
            match event.event_type() {
                gdk::EventType::ButtonPress | gdk::EventType::TouchBegin => scale.add_css_class(HELD),
                gdk::EventType::ButtonRelease | gdk::EventType::TouchEnd | gdk::EventType::TouchCancel => {
                    scale.remove_css_class(HELD);
                }
                _ => {}
            }
        }
        glib::Propagation::Proceed
    });
    scale.add_controller(watch);
    scale.connect_unmap(|scale| scale.remove_css_class(HELD));
}

/// A row with something on the left and a percentage to drag.
fn slider(
    left: &impl IsA<gtk4::Widget>,
    level: u8,
    set: impl Fn(u8) + Send + Clone + 'static,
) -> Level {
    level_slider(left, f64::from(level), PERCENT, move |value| set(value as u8))
}

/// The red of a level that is louder than the speakers are made for.
fn mark_loud(number: &Label, loud: bool) {
    if loud {
        number.add_css_class("loud");
    } else {
        number.remove_css_class("loud");
    }
}

/// A row with something on the left and a level to drag, shown as a percentage.
fn level_slider(
    left: &impl IsA<gtk4::Widget>,
    level: f64,
    span: Span,
    set: impl Fn(f64) + Send + Clone + 'static,
) -> Level {
    let row = GtkBox::new(Orientation::Horizontal, 8);
    row.append(left);
    let scale = Scale::with_range(Orientation::Horizontal, span.least, span.most, span.step);
    scale.set_hexpand(true);
    scale.set_value(level);
    watch_held(&scale);
    let number = Label::new(Some(&format!("{:.0}%", snapped(level, span))));
    number.set_width_chars(4);
    number.set_xalign(1.0);
    // one change at a time: while one is being made, only the newest wish is kept
    let wanted = Rc::new(Cell::new(None::<f64>));
    let busy = Rc::new(Cell::new(false));
    let written = Rc::new(Cell::new(None));
    let label = number.clone();
    let (making, done) = (Rc::clone(&busy), Rc::clone(&written));
    let handler = scale.connect_value_changed(move |scale| {
        let value = snapped(scale.value(), span);
        label.set_text(&format!("{value:.0}%"));
        wanted.set(Some(value));
        if making.replace(true) {
            return;
        }
        let (wanted, busy, done, set) = (Rc::clone(&wanted), Rc::clone(&making), Rc::clone(&done), set.clone());
        glib::spawn_future_local(async move {
            while let Some(next) = wanted.take() {
                let set = set.clone();
                let _ = gio::spawn_blocking(move || set(next)).await;
            }
            done.set(Some(Instant::now()));
            busy.set(false);
        });
    });
    row.append(&scale);
    row.append(&number);
    Level { row, scale, number, span, handler, busy, written }
}

/// The slider for the size of all text.
fn text_row(now: &Now) -> (gtk4::Widget, sheet::Update) {
    let letters = Label::new(Some("Aa"));
    let factor = now.text.map_or(1.0, |t| t.factor);
    let level = level_slider(&letters, snapped(factor * 100.0, TEXT_SIZE), TEXT_SIZE, |percent| {
        shell_services::control::set_text_size(percent / 100.0);
    });
    level.scale.set_widget_name("qs-text");
    let row = level.row.clone();
    let update: sheet::Update = Box::new(move |now: &Now| {
        if let Some(text) = now.text {
            level.show(snapped(text.factor * 100.0, TEXT_SIZE), now.read);
        }
    });
    (row.upcast(), update)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{airplane_on, clock, clock_text, may_set, play_icon, seconds, sound_key};
    use shell_services::media::Track;
    use shell_services::system::{Output, Port, Program};

    fn stream(index: u32, volume: u8) -> Program {
        Program {
            index,
            name: "Player".into(),
            icon: None,
            volume,
            muted: false,
            sink: Some(0),
        }
    }

    fn device(index: u32, in_use: bool) -> Output {
        Output {
            id: format!("dev{index}"),
            name: "Speakers".into(),
            in_use,
            index,
            ports: vec![Port { id: "p".into(), name: "Jack".into() }],
            port: Some("p".into()),
        }
    }

    #[test]
    fn the_sound_page_is_drawn_again_for_what_changes_elsewhere() {
        let outputs = [device(0, true)];
        let base = sound_key(&[stream(1, 40)], &outputs, &[]);
        assert_eq!(base, sound_key(&[stream(1, 40)], &outputs, &[]));
        assert_ne!(base, sound_key(&[stream(1, 90)], &outputs, &[]), "a level changed by another program");
        assert_ne!(base, sound_key(&[stream(1, 40), stream(2, 40)], &outputs, &[]), "a program comes");
        assert_ne!(base, sound_key(&[stream(1, 40)], &[device(0, false)], &[]), "the output in use changes");
        assert_ne!(base, sound_key(&[stream(1, 40)], &outputs, &[device(3, true)]), "a microphone comes");
    }

    #[test]
    fn a_slider_is_not_set_under_the_hand_or_from_an_old_reading() {
        let done = Instant::now();
        let later = done + Duration::from_millis(5);
        assert!(may_set(false, false, later, None));
        assert!(may_set(false, false, later, Some(done)));
        assert!(!may_set(true, false, later, None), "held");
        assert!(!may_set(false, true, later, None), "its change is being made");
        assert!(!may_set(false, false, done, Some(later)), "read before the change was done");
    }

    fn track(position: i64, length: i64) -> Track {
        Track {
            player: "org.mpris.MediaPlayer2.vlc".into(),
            title: "Night Drive".into(),
            artist: "Someone".into(),
            playing: true,
            can_seek: true,
            position,
            length,
            track_id: "/org/mpris/MediaPlayer2/track/7".into(),
        }
    }

    #[test]
    fn the_times_read_as_minutes_and_seconds() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(215_000_000), "3:35");
        assert_eq!(clock(-5), "0:00", "a position below zero is zero");
        assert_eq!(clock_text(&track(65_000_000, 215_000_000)), "1:05 / 3:35");
        assert_eq!(clock_text(&track(65_000_000, 0)), "1:05", "no length, no total");
        assert!((seconds(1_500_000) - 1.5).abs() < f64::EPSILON);
        assert_eq!(play_icon(false), "media-playback-start-symbolic");
    }

    #[test]
    fn airplane_mode_is_on_only_when_the_radios_there_are_off() {
        assert_eq!(airplane_on(true, Some(false), Some(false)), Some(true));
        assert_eq!(airplane_on(true, Some(false), None), Some(true), "no Bluetooth here");
        assert_eq!(airplane_on(false, Some(false), None), Some(false), "only Wi-Fi was switched off");
        assert_eq!(airplane_on(true, Some(true), Some(false)), Some(false));
        assert_eq!(airplane_on(true, None, Some(true)), Some(false));
        assert_eq!(airplane_on(true, None, None), None, "no radio at all: no tile");
    }
}
