//! Quick settings: Wi-Fi, Bluetooth, power mode, volume, screen light and battery in one panel by the taskbar.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, EventControllerKey,
    GestureClick, Image, Label, Orientation, PasswordEntry, PolicyType, Scale, ScrolledWindow, gdk,
    gio, glib, prelude::*,
};
use gtk4_layer_shell::{Edge as LayerEdge, KeyboardMode, Layer, LayerShell};
use shell_model::preset::{Edge, LookConfig, ThemeMode};
use shell_services::system::{self, Battery, Network, SINK, WifiNetwork};

use crate::SurfaceEventCallback;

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
}

fn read() -> Now {
    let network = system::network();
    let networks = if network.wifi_on == Some(true) {
        system::wifi_list()
    } else {
        Vec::new()
    };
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
    }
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
        card.append(&body);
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
                if !this.win.is_visible() || this.asking.borrow().is_some() {
                    return;
                }
                this.refresh();
                if !this.looking.get() {
                    return;
                }
            }
        });
    }

    pub fn close(&self) {
        self.turn.set(self.turn.get() + 1);
        self.asking.borrow_mut().take();
        self.win.set_visible(false);
        self.event("quick:closed");
    }

    /// Asks the system how things stand and draws the panel again.
    fn refresh(self: &Rc<Self>) {
        self.turn.set(self.turn.get() + 1);
        let turn = self.turn.get();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let Ok(now) = gio::spawn_blocking(read).await else {
                return;
            };
            if let Some(this) = weak.upgrade()
                && this.turn.get() == turn
                && this.asking.borrow().is_none()
            {
                this.draw(&now);
                this.event("quick:drawn");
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
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        self.looking
            .set(now.network.wifi_on == Some(true) && now.networks.is_empty());
        let tiles = GtkBox::new(Orientation::Horizontal, 8);
        tiles.set_homogeneous(true);
        if let Some(on) = now.network.wifi_on {
            self.tile(
                &tiles,
                "network-wireless-signal-excellent-symbolic",
                "Wi-Fi",
                on,
                move || system::set_wifi(!on),
                "Could not switch Wi-Fi",
            );
        }
        if let Some(on) = now.bluetooth {
            self.tile(
                &tiles,
                "bluetooth-active-symbolic",
                "Bluetooth",
                on,
                move || system::set_bluetooth(!on),
                "Could not switch Bluetooth",
            );
        }
        if let Some(mode) = &now.mode {
            let name = match mode.as_str() {
                "performance" => "Performance",
                "power-saver" => "Saver",
                _ => "Balanced",
            };
            self.tile(
                &tiles,
                "power-profile-balanced-symbolic",
                name,
                mode == "performance",
                system::cycle_power_mode,
                "Could not change the power mode",
            );
        }
        let quiet = now.quiet;
        self.tile(
            &tiles,
            "notifications-disabled-symbolic",
            "Quiet",
            quiet,
            move || system::set_quiet(!quiet),
            "Could not change do not disturb",
        );
        if tiles.first_child().is_some() {
            self.body.append(&tiles);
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
            self.body.append(&slider(&mute, level, |percent| {
                system::set_volume(SINK, percent);
            }));
        }
        // a choice only where there is one to make
        if now.outputs.len() > 1 {
            for out in &now.outputs {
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
                        this.then_refresh(
                            move || system::use_output(&id),
                            "Could not switch the sound",
                        );
                    }
                });
                self.body.append(&button);
            }
        }
        if let Some(level) = now.brightness {
            let icon = Image::from_icon_name("display-brightness-symbolic");
            icon.set_margin_start(9);
            icon.set_margin_end(9);
            self.body.append(&slider(&icon, level, |percent| {
                system::set_brightness(percent);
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
        foot.append(&battery);
        let settings = Button::from_icon_name("emblem-system-symbolic");
        settings.set_tooltip_text(Some("Settings"));
        let weak = Rc::downgrade(self);
        settings.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.close();
                match std::process::Command::new("zohara-settings").spawn() {
                    Ok(mut child) => {
                        std::thread::spawn(move || child.wait());
                    }
                    Err(e) => eprintln!("shell-surface: could not open Settings: {e}"),
                }
            }
        });
        foot.append(&settings);
        self.body.append(&foot);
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
        let content = GtkBox::new(Orientation::Vertical, 4);
        content.append(&Image::from_icon_name(icon));
        content.append(&Label::new(Some(name)));
        let button = Button::new();
        button.set_child(Some(&content));
        if on {
            button.add_css_class("on");
        }
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.then_refresh(what.clone(), failed);
            }
        });
        row.append(&button);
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

/// A row with something on the left and a level to drag.
fn slider(
    left: &impl IsA<gtk4::Widget>,
    level: u8,
    set: impl Fn(u8) + Send + Clone + 'static,
) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 8);
    row.append(left);
    let scale = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 5.0);
    scale.set_hexpand(true);
    scale.set_value(f64::from(level));
    let number = Label::new(Some(&format!("{level}%")));
    number.set_width_chars(4);
    number.set_xalign(1.0);
    // one change at a time: while one is being made, only the newest wish is kept
    let wanted = Rc::new(Cell::new(None::<u8>));
    let busy = Rc::new(Cell::new(false));
    let label = number.clone();
    scale.connect_value_changed(move |scale| {
        let percent = scale.value().round().clamp(0.0, 100.0) as u8;
        label.set_text(&format!("{percent}%"));
        wanted.set(Some(percent));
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
