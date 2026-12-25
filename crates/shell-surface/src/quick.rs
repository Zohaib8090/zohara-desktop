//! Quick settings: Wi-Fi, Bluetooth, power mode, volume, screen light and battery in one panel by the taskbar.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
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

use crate::SurfaceEventCallback;

mod tiles_page;
mod wifi_page;

/// Which page of the panel is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Main,
    /// The paired Bluetooth devices, and the Bluetooth switch.
    Bluetooth,
    /// The search for devices to pair, and the questions BlueZ asks while one is paired.
    Pairing,
    /// The programs that play, each with its level and output; the outputs and microphones with their ports.
    Sound,
    /// Every Wi-Fi network, a hidden one by name, the VPN connections and the hotspot.
    Network,
    /// The tiles: which are shown, and in which order.
    Edit,
}

struct Now {
    network: Network,
    networks: Vec<WifiNetwork>,
    bluetooth: Option<bool>,
    mode: Option<String>,
    volume: Option<(u8, bool)>,
    brightness: Option<u8>,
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
    /// The hotspot, if there is one: read while the network page is open or a network is in use.
    hotspot: Option<nm::Hotspot>,
    /// The hotspot's password: read only when the person asked to see it.
    secret: Option<String>,
}

fn read(page: Page, reveal: bool) -> Now {
    let network = system::network();
    let networks = if network.wifi_on == Some(true) {
        system::wifi_list()
    } else {
        Vec::new()
    };
    // asked for on the network page, and when a network is in use: that may be the hotspot itself
    let hotspot = if page == Page::Network || networks.iter().any(|n| n.in_use) {
        nm::hotspot()
    } else {
        None
    };
    let networks = nm::without_own_hotspot(networks, hotspot.as_ref());
    Now {
        network,
        networks,
        bluetooth: system::bluetooth(),
        mode: system::power_mode(),
        volume: system::volume(SINK),
        brightness: system::brightness(),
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
        secret: if page == Page::Network && reveal {
            nm::hotspot_password()
        } else {
            None
        },
    }
}

/// What the sound page lists, as text: a change in it draws the page again. The levels are not part of it, so a
/// slider is not drawn again while it is moved.
fn sound_key(
    programs: &[Program],
    outputs: &[system::Output],
    sources: &[system::Output],
) -> String {
    let streams: Vec<_> = programs
        .iter()
        .map(|p| (p.index, p.name.as_str(), p.sink, p.muted))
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
        if !self.busy.get() {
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
    /// The secured network a password is being typed for: the panel is not redrawn over it.
    asking: RefCell<Option<String>>,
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
    /// The pairing page is told of BlueZ's changes once it is open.
    listening: Cell<bool>,
    /// What the pairing page shows, so that it is drawn again only when that changes (a typed PIN is kept).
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
    /// The tile moved last in the Edit page: it keeps the keyboard focus when the page is drawn again.
    focus_tile: Cell<Option<Tile>>,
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
         box.zohara-quick-card button:hover {{ background: rgba(127, 127, 127, 0.32); }} \
         box.zohara-quick-card button.on {{ background: {accent}; color: #ffffff; }} \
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
            reveal: Cell::new(false),
            net_forget: RefCell::default(),
            focus_tile: Cell::new(None),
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

    pub fn open(self: &Rc<Self>) {
        self.asking.borrow_mut().take();
        self.note.borrow_mut().take();
        self.reveal.set(false);
        self.net_forget.borrow_mut().take();
        self.stop_search();
        self.page.set(Page::Main);
        self.shot_choices.set(false);
        self.win.present();
        self.event("quick:opened");
        self.refresh();
        // a new look for networks takes seconds: what was seen last is shown at once, and then what is there now. Just
        // after start or sleep nothing was seen at all, so it goes on looking for a while.
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let _ = gio::spawn_blocking(system::scan_wifi).await;
            for wait in [3, 4, 6] {
                glib::timeout_future(std::time::Duration::from_secs(wait)).await;
                let Some(this) = weak.upgrade() else {
                    return;
                };
                if !this.win.is_visible() || this.asking.borrow().is_some() || this.typing() {
                    return;
                }
                this.refresh();
                if !this.looking.get() {
                    return;
                }
            }
        });
        // the media card's position moves on its own while the panel is open
        let session = self.session.get() + 1;
        self.session.set(session);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            loop {
                glib::timeout_future(std::time::Duration::from_secs(1)).await;
                let Some(this) = weak.upgrade() else {
                    return;
                };
                if !this.win.is_visible() || this.session.get() != session {
                    return;
                }
                let asked = this.page.get() == Page::Main && this.asking.borrow().is_none();
                let sounding = this.page.get() == Page::Sound;
                drop(this);
                if sounding {
                    // a program or an output that comes or goes draws the sound page again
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
                    continue;
                }
                if asked {
                    let now = gio::spawn_blocking(media::now_playing).await.ok().flatten();
                    let Some(this) = weak.upgrade() else {
                        return;
                    };
                    if this.session.get() != session {
                        return;
                    }
                    this.show_playing(now);
                }
            }
        });
    }

    /// What plays now: a new track or a new player draws the panel again, the same one moves its bar in place.
    fn show_playing(self: &Rc<Self>, now: Option<Track>) {
        if !self.win.is_visible() || self.page.get() != Page::Main || self.asking.borrow().is_some() {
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
        self.reveal.set(false);
        if asked || self.page.get() == Page::Network {
            self.clear();
        }
        self.event("quick:closed");
    }

    /// Takes everything off the panel.
    fn clear(&self) {
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        *self.media_view.borrow_mut() = None;
    }

    /// Whether the keyboard is in a field that is being typed in.
    fn typing(&self) -> bool {
        gtk4::prelude::RootExt::focus(&self.win).is_some_and(|w| w.is::<gtk4::Text>())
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
            places(this.body.upcast_ref(), this.win.upcast_ref(), &mut found);
            this.event(&format!("quick:at {}", found.join(" ")));
        });
    }

    /// Leaves the search for devices: discovery stops, BlueZ is no longer answered, and what is held is refused.
    fn stop_search(&self) {
        self.forgetting.borrow_mut().take();
        if self.page.get() == Page::Pairing {
            Bluez::get().scan_stop();
        }
    }

    /// Opens the "Add a device" page: the search starts and stops with the page.
    fn open_pairing(self: &Rc<Self>) {
        self.forgetting.borrow_mut().take();
        self.note.borrow_mut().take();
        self.page.set(Page::Pairing);
        self.listen();
        Bluez::get().scan_start();
        self.draw_pairing();
    }

    /// Once: BlueZ's changes redraw the pairing page (when what it shows changed) and the paired list.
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
                match this.page.get() {
                    Page::Pairing if this.pairing_key() != *this.drawn.borrow() => this.draw_pairing(),
                    Page::Bluetooth => this.refresh(),
                    _ => {}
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
                && this.asking.borrow().is_none()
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
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let ok = gio::spawn_blocking(what).await.unwrap_or(false);
            if let Some(this) = weak.upgrade() {
                *this.note.borrow_mut() = (!ok).then(|| failed.to_owned());
                this.asking.borrow_mut().take();
                if this.win.is_visible() {
                    this.refresh();
                }
            }
        });
    }

    fn draw(self: &Rc<Self>, now: &Now) {
        if self.page.get() == Page::Pairing {
            // nothing of `now` is on this page, and drawing it again would lose a half-typed PIN
            if self.pairing_key() != *self.drawn.borrow() {
                self.draw_pairing();
            }
            return;
        }
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        self.looking
            .set(now.network.wifi_on == Some(true) && now.networks.is_empty());
        *self.media_view.borrow_mut() = None;
        if self.page.get() == Page::Bluetooth {
            self.draw_bluetooth(now);
            return;
        }
        if self.page.get() == Page::Sound {
            self.draw_sound(now);
            return;
        }
        if self.page.get() == Page::Network {
            self.draw_network(now);
            return;
        }
        if self.page.get() == Page::Edit {
            self.draw_tiles(now);
            return;
        }
        // the tiles in the order the person chose, four in a row; a tile with nothing to show now is left out
        for tiles in quick_tiles::rows(&now.tiles) {
            let line = GtkBox::new(Orientation::Horizontal, 8);
            line.set_homogeneous(true);
            for tile in tiles {
                if self.tile_for(&line, tile, now)
                    && let Some(button) = line.last_child()
                {
                    button.set_widget_name(&format!("qs-tile-{}", tile.id()));
                }
            }
            if line.first_child().is_some() {
                self.body.append(&line);
            }
        }

        if let Some(track) = &now.media {
            let card = self.media_card(track);
            self.body.append(&card);
        }
        if !now.networks.is_empty() {
            self.body.append(&self.network_list(&now.networks));
        } else if self.looking.get() {
            self.body.append(&Label::new(Some("Looking for networks…")));
        }
        if let Some(note) = self.note.borrow().as_ref() {
            let label = Label::new(Some(note));
            label.set_wrap(true);
            self.body.append(&label);
        }

        if let Some((level, muted)) = now.volume {
            let icon = if muted {
                "audio-volume-muted-symbolic"
            } else {
                "audio-volume-high-symbolic"
            };
            let mute = Button::from_icon_name(icon);
            mute.set_tooltip_text(Some(if muted { "Unmute" } else { "Mute" }));
            let weak = Rc::downgrade(self);
            mute.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    // a toggle: the drawn state may be a moment old
                    this.then_refresh(|| system::toggle_muted(SINK), "Could not mute");
                }
            });
            let row = slider(&mute, level, |percent| {
                system::set_volume(SINK, percent);
            });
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
            row.append(&more);
            self.body.append(&row);
        }
        // a choice only where there is one to make
        if now.outputs.len() > 1 {
            self.choices(&now.outputs, system::use_output, "Could not switch the sound");
        }
        if now.sources.len() > 1 {
            self.choices(&now.sources, system::use_source, "Could not switch the microphone");
        }
        // while something records, its level can be changed here
        if let Some((level, muted)) = now.mic {
            let icon = Image::from_icon_name(if muted {
                "microphone-sensitivity-muted-symbolic"
            } else {
                "audio-input-microphone-symbolic"
            });
            self.body.append(&slider(&icon, level, |percent| {
                system::set_volume(SOURCE, percent);
            }));
        }
        if let Some(level) = now.brightness {
            let icon = Image::from_icon_name("display-brightness-symbolic");
            icon.set_margin_start(9);
            icon.set_margin_end(9);
            self.body.append(&slider(&icon, level, |percent| {
                system::set_brightness(percent);
            }));
        }

        // the size of all text, in steps of 5%: the compositor keeps it and the shell's text follows
        if let Some(text) = now.text {
            let level = snapped(text.factor * 100.0, TEXT_SIZE);
            let letters = Label::new(Some("Aa"));
            self.body.append(&level_slider(&letters, level, TEXT_SIZE, |percent| {
                shell_services::control::set_text_size(percent / 100.0);
            }));
        }

        if let Some(level) = now.keyboard {
            let icon = Image::from_icon_name("input-keyboard-symbolic");
            self.body.append(&slider(&icon, level, |percent| {
                system::set_keyboard_light(percent);
            }));
        }

        let foot = GtkBox::new(Orientation::Horizontal, 8);
        let battery = Label::new(
            now.battery
                .map(|b| {
                    format!(
                        "Battery {}%{}",
                        b.percent,
                        if b.charging { ", charging" } else { "" }
                    )
                })
                .as_deref(),
        );
        battery.set_hexpand(true);
        battery.set_xalign(0.0);
        // cut, never wrapped: a second line would move every row above the foot
        battery.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        // at the left: the buttons on the right keep their places
        let nets = Button::from_icon_name("network-wireless-symbolic");
        nets.set_tooltip_text(Some("Networks, VPN and hotspot"));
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
        shot.set_tooltip_text(Some("Screenshot"));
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
        if self.shot_choices.get() {
            self.draw_shot_choices();
        }
        self.body.append(&foot);
    }

    /// The row above the camera button: an area, or the screen now or after a delay.
    fn draw_shot_choices(self: &Rc<Self>) {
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
        self.body.append(&row);
        // the keys go to the first choice
        area.grab_focus();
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
        self.asking.borrow_mut().take();
        self.note.borrow_mut().take();
        self.reveal.set(false);
        self.net_forget.borrow_mut().take();
        self.page.set(to);
        self.refresh();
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
    fn choices(self: &Rc<Self>, list: &[system::Output], set: fn(&str) -> bool, failed: &'static str) {
        for out in list {
            let label = Label::new(Some(&out.name));
            label.set_xalign(0.0);
            label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            let button = Button::new();
            button.set_child(Some(&label));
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
            self.body.append(&button);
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

    /// The sound page: back, each program that plays (its level, mute and output), then the outputs and the
    /// microphones, each with the ports of the one in use.
    fn draw_sound(self: &Rc<Self>, now: &Now) {
        *self.sound_key.borrow_mut() = sound_key(&now.programs, &now.outputs, &now.sources);
        let head = GtkBox::new(Orientation::Horizontal, 8);
        head.append(&self.back());
        let title = Label::new(Some("Sound"));
        title.set_hexpand(true);
        title.set_xalign(0.0);
        head.append(&title);
        self.body.append(&head);

        self.body.append(&heading("Programs"));
        if now.programs.is_empty() {
            self.body.append(&Label::new(Some("Nothing is playing sound")));
        }
        for (place, program) in now.programs.iter().enumerate() {
            self.body.append(&self.program_row(place, program, &now.outputs));
        }

        self.body.append(&heading("Output"));
        // each device with its ports under it
        for device in &now.outputs {
            self.choices(std::slice::from_ref(device), system::use_output, "Could not switch the sound");
            self.ports(device, system::use_output_port, "Could not switch the port");
        }
        if !now.sources.is_empty() {
            self.body.append(&heading("Microphone"));
            for device in &now.sources {
                self.choices(std::slice::from_ref(device), system::use_source, "Could not switch the microphone");
                self.ports(device, system::use_source_port, "Could not switch the port");
            }
        }
        if let Some(note) = self.note.borrow().as_ref() {
            let label = Label::new(Some(note));
            label.set_wrap(true);
            self.body.append(&label);
        }
    }

    /// One program that plays: its icon and name, its output (a choice when there is more than one), then its
    /// level with a mute button at the left.
    fn program_row(self: &Rc<Self>, place: usize, program: &Program, outputs: &[system::Output]) -> GtkBox {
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
        match here {
            Some(position) if outputs.len() > 1 => {
                // cut: a drop-down is as wide as its longest name, and would widen the panel
                let names: Vec<String> = outputs.iter().map(|o| system::plain(&o.name, PICK_CHARS)).collect();
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                let pick = DropDown::from_strings(&names);
                pick.set_widget_name(&format!("qs-program-output-{place}"));
                // set before the handler is connected: showing the place is not a choice
                pick.set_selected(position as u32);
                let sinks: Vec<u32> = outputs.iter().map(|o| o.index).collect();
                let weak = Rc::downgrade(self);
                pick.connect_selected_notify(move |dropdown| {
                    let chosen = dropdown.selected() as usize;
                    if chosen == position {
                        return;
                    }
                    let Some(&sink) = sinks.get(chosen) else {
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
            }
            Some(position) => {
                let label = Label::new(Some(&shown(&outputs[position].name)));
                label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                head.append(&label);
            }
            None => {}
        }

        let muted = program.muted;
        let mute = Button::from_icon_name(if muted {
            "audio-volume-muted-symbolic"
        } else {
            "audio-volume-high-symbolic"
        });
        mute.set_tooltip_text(Some(if muted { "Unmute" } else { "Mute" }));
        mute.set_widget_name(&format!("qs-program-mute-{place}"));
        let weak = Rc::downgrade(self);
        mute.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.then_refresh(
                    move || system::set_program_muted(index, !muted),
                    "Could not mute the program",
                );
            }
        });
        let level = slider(&mute, program.volume, move |percent| {
            system::set_program_volume(index, percent);
        });
        if let Some(scale) = mute.next_sibling() {
            scale.set_widget_name(&format!("qs-program-level-{place}"));
        }
        card.append(&level);
        card
    }

    /// The ports of a device, one button each, set in under it, the one in use marked. A device with one port has none
    /// to show.
    fn ports(self: &Rc<Self>, device: &system::Output, set: fn(&str, &str) -> bool, failed: &'static str) {
        if device.ports.len() < 2 {
            return;
        }
        for port in &device.ports {
            let label = Label::new(Some(&port.name));
            label.set_xalign(0.0);
            label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            let button = Button::new();
            button.set_child(Some(&label));
            button.set_margin_start(24);
            if device.port.as_deref() == Some(port.id.as_str()) {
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
            self.body.append(&button);
        }
    }

    /// The Bluetooth page: back, the switch, and each paired device with its battery and a connect or disconnect button.
    fn draw_bluetooth(self: &Rc<Self>, now: &Now) {
        let head = GtkBox::new(Orientation::Horizontal, 8);
        let back = Button::from_icon_name("go-previous-symbolic");
        back.set_tooltip_text(Some("Back"));
        let weak = Rc::downgrade(self);
        back.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.page.set(Page::Main);
                this.refresh();
            }
        });
        head.append(&back);
        let title = Label::new(Some("Bluetooth"));
        title.set_hexpand(true);
        title.set_xalign(0.0);
        head.append(&title);
        if let Some(on) = now.bluetooth {
            // before the switch, so that the switch and the rows below keep their places
            if on {
                let add = Button::with_label("Add a device");
                let weak = Rc::downgrade(self);
                add.connect_clicked(move |_| {
                    if let Some(this) = weak.upgrade() {
                        this.open_pairing();
                    }
                });
                head.append(&add);
            }
            let switch = Button::with_label(if on { "On" } else { "Off" });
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
        self.body.append(&head);

        if now.bluetooth == Some(false) {
            self.body.append(&Label::new(Some("Bluetooth is off")));
        } else if now.devices.is_empty() {
            self.body.append(&Label::new(Some("No paired devices")));
        }
        // nothing can be connected while it is off
        let reachable = if now.bluetooth == Some(false) { &[][..] } else { &now.devices[..] };
        for device in reachable {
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
            self.body.append(&row);
            if self.forgetting.borrow().as_deref() == Some(device.path.as_str()) {
                self.body.append(&self.forget_question(&device.path, &device.name));
            }
        }
        if let Some(note) = self.note.borrow().as_ref() {
            let label = Label::new(Some(note));
            label.set_wrap(true);
            self.body.append(&label);
        }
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

    /// The "Add a device" page: the question BlueZ asks (if any), what is found, and a Pair button for each device.
    fn draw_pairing(self: &Rc<Self>) {
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        let bluez = Bluez::get();
        let head = GtkBox::new(Orientation::Horizontal, 8);
        let back = Button::from_icon_name("go-previous-symbolic");
        back.set_tooltip_text(Some("Back"));
        let weak = Rc::downgrade(self);
        back.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.stop_search();
                this.page.set(Page::Bluetooth);
                this.refresh();
            }
        });
        head.append(&back);
        let title = Label::new(Some("Add a device"));
        title.set_hexpand(true);
        title.set_xalign(0.0);
        head.append(&title);
        self.body.append(&head);

        if let Some(question) = bluez.question() {
            self.body.append(&self.question_card(&question));
        }
        let started = bluez.started();
        let status = match bluez.search() {
            _ if started.is_some() && bluez.stopped() => STOPPED,
            _ if started.is_some() => "Pairing. This can take a minute.",
            Some(search) if search != Search::Looking => search.sentence(),
            _ if bluez.found().is_empty() => Search::Looking.sentence(),
            _ => "",
        };
        if !status.is_empty() {
            let label = Label::new(Some(status));
            label.set_wrap(true);
            label.set_xalign(0.0);
            self.body.append(&label);
        }
        for device in bluez.found() {
            let row = GtkBox::new(Orientation::Horizontal, 8);
            row.append(&Image::from_gicon(&gio::ThemedIcon::from_names(icon_names(device.kind))));
            let name = Label::new(Some(&shown(&device.name)));
            name.set_hexpand(true);
            name.set_xalign(0.0);
            name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            row.append(&name);
            let pair = Button::with_label("Pair");
            pair.set_sensitive(started.is_none());
            let weak = Rc::downgrade(self);
            let path = device.path.clone();
            pair.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.pair_device(&path);
                }
            });
            row.append(&pair);
            self.body.append(&row);
        }
        if let Some(note) = self.note.borrow().as_ref() {
            let label = Label::new(Some(note));
            label.set_wrap(true);
            label.set_xalign(0.0);
            self.body.append(&label);
        }
        *self.drawn.borrow_mut() = self.pairing_key();
    }

    /// What the pairing page shows, as text: a change in it draws the page again.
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
            if this.win.is_visible() && this.page.get() == Page::Pairing {
                this.draw_pairing();
            }
        });
        self.draw_pairing();
    }

    fn network_list(self: &Rc<Self>, networks: &[WifiNetwork]) -> ScrolledWindow {
        let list = GtkBox::new(Orientation::Vertical, 4);
        for net in networks.iter().take(20) {
            let row = GtkBox::new(Orientation::Horizontal, 8);
            row.append(&Image::from_icon_name(match net.signal {
                0..=33 => "network-wireless-signal-weak-symbolic",
                34..=66 => "network-wireless-signal-good-symbolic",
                _ => "network-wireless-signal-excellent-symbolic",
            }));
            let name = Label::new(Some(&net.name));
            name.set_hexpand(true);
            name.set_xalign(0.0);
            name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            row.append(&name);
            if net.secured {
                row.append(&Image::from_icon_name("system-lock-screen-symbolic"));
            }
            let button = Button::new();
            button.set_child(Some(&row));
            if net.in_use {
                button.add_css_class("on");
            }
            let holder = GtkBox::new(Orientation::Vertical, 4);
            holder.append(&button);
            let weak = Rc::downgrade(self);
            let net = net.clone();
            let slot = holder.clone();
            button.connect_clicked(move |_| {
                let Some(this) = weak.upgrade() else {
                    return;
                };
                if net.in_use || this.asking.borrow().is_some() {
                    return;
                }
                this.pick(&slot, &net);
            });
            list.append(&holder);
        }
        let scroll = ScrolledWindow::new();
        scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
        scroll.set_propagate_natural_height(true);
        scroll.set_max_content_height(220);
        scroll.set_min_content_height((networks.len().min(5) * 40) as i32);
        scroll.set_child(Some(&list));
        scroll
    }

    /// Connects to a network, asking for its password first when it is secured and new.
    fn pick(self: &Rc<Self>, slot: &GtkBox, net: &WifiNetwork) {
        *self.asking.borrow_mut() = Some(net.name.clone());
        let weak = Rc::downgrade(self);
        let slot = slot.clone();
        let net = net.clone();
        glib::spawn_future_local(async move {
            let name = net.name.clone();
            let known = gio::spawn_blocking(move || system::wifi_is_known(&name))
                .await
                .unwrap_or(false);
            let Some(this) = weak.upgrade() else {
                return;
            };
            if known || !net.secured {
                let name = net.name.clone();
                this.then_refresh(
                    move || system::connect_wifi(&name, None),
                    "Could not connect",
                );
                return;
            }
            let entry = PasswordEntry::new();
            entry.set_show_peek_icon(true);
            entry.set_placeholder_text(Some("Password, then Enter"));
            let weak = Rc::downgrade(&this);
            let name = net.name.clone();
            entry.connect_activate(move |entry| {
                let Some(this) = weak.upgrade() else {
                    return;
                };
                let password = entry.text().to_string();
                entry.set_sensitive(false);
                let name = name.clone();
                this.then_refresh(
                    move || system::connect_wifi(&name, Some(&password)),
                    "Could not connect. Check the password.",
                );
            });
            slot.append(&entry);
            entry.grab_focus();
            this.event("quick:password");
        });
    }
}

/// Longest output name in a program's drop-down.
const PICK_CHARS: usize = 32;

/// The widgets under `from` named `qs-...` that are shown, as `name=x,y,width,height` in the window.
fn places(from: &gtk4::Widget, window: &gtk4::Widget, found: &mut Vec<String>) {
    let mut child = from.first_child();
    while let Some(widget) = child {
        let name = widget.widget_name();
        if name.starts_with("qs-")
            && widget.is_mapped()
            && let Some(b) = widget.compute_bounds(window)
        {
            found.push(format!("{name}={:.0},{:.0},{:.0},{:.0}", b.x(), b.y(), b.width(), b.height()));
        }
        places(&widget, window, found);
        child = widget.next_sibling();
    }
}

/// A small heading over a part of a page.
fn heading(text: &str) -> Label {
    let label = Label::new(Some(text));
    label.set_xalign(0.0);
    label.add_css_class("dim-label");
    label
}

/// A tile: an icon over its name, marked when it is on.
fn tile_button(icon: &str, name: &str, on: bool) -> Button {
    let content = GtkBox::new(Orientation::Vertical, 4);
    content.append(&Image::from_icon_name(icon));
    content.append(&Label::new(Some(name)));
    let button = Button::new();
    button.set_child(Some(&content));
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

/// A row with something on the left and a percentage to drag.
fn slider(
    left: &impl IsA<gtk4::Widget>,
    level: u8,
    set: impl Fn(u8) + Send + Clone + 'static,
) -> GtkBox {
    level_slider(left, f64::from(level), PERCENT, move |value| set(value as u8))
}

/// A row with something on the left and a level to drag, shown as a percentage.
fn level_slider(
    left: &impl IsA<gtk4::Widget>,
    level: f64,
    span: Span,
    set: impl Fn(f64) + Send + Clone + 'static,
) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 8);
    row.append(left);
    let scale = Scale::with_range(Orientation::Horizontal, span.least, span.most, span.step);
    scale.set_hexpand(true);
    scale.set_value(level);
    let number = Label::new(Some(&format!("{:.0}%", snapped(level, span))));
    number.set_width_chars(4);
    number.set_xalign(1.0);
    // one change at a time: while one is being made, only the newest wish is kept
    let wanted = Rc::new(Cell::new(None::<f64>));
    let busy = Rc::new(Cell::new(false));
    let label = number.clone();
    scale.connect_value_changed(move |scale| {
        let value = snapped(scale.value(), span);
        label.set_text(&format!("{value:.0}%"));
        wanted.set(Some(value));
        if busy.replace(true) {
            return;
        }
        let (wanted, busy, set) = (Rc::clone(&wanted), Rc::clone(&busy), set.clone());
        glib::spawn_future_local(async move {
            while let Some(next) = wanted.take() {
                let set = set.clone();
                let _ = gio::spawn_blocking(move || set(next)).await;
            }
            busy.set(false);
        });
    });
    row.append(&scale);
    row.append(&number);
    row
}

#[cfg(test)]
mod tests {
    use super::{airplane_on, clock, clock_text, play_icon, seconds, sound_key};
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
    fn the_sound_page_is_drawn_again_for_a_program_or_output_that_changes_only() {
        let outputs = [device(0, true)];
        let base = sound_key(&[stream(1, 40)], &outputs, &[]);
        assert_eq!(base, sound_key(&[stream(1, 90)], &outputs, &[]), "a level is not listed");
        assert_ne!(base, sound_key(&[stream(1, 40), stream(2, 40)], &outputs, &[]), "a program comes");
        assert_ne!(base, sound_key(&[stream(1, 40)], &[device(0, false)], &[]), "the output in use changes");
        assert_ne!(base, sound_key(&[stream(1, 40)], &outputs, &[device(3, true)]), "a microphone comes");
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
