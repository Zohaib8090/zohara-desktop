//! The taskbar's status button: network, sound and battery at a glance. A click opens quick settings.

use std::time::Duration;

use gtk4::{Box as GtkBox, Button, Image, Label, Widget, gio, glib, prelude::*};
use shell_services::system::{self, Battery, Network, SINK};

use crate::{ICON, PartContext};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Shown {
    network: bool,
    volume: bool,
    battery: bool,
}

impl Shown {
    pub(crate) fn all() -> Self {
        Self {
            network: true,
            volume: true,
            battery: true,
        }
    }

    pub(crate) fn network() -> Self {
        Self {
            network: true,
            volume: false,
            battery: false,
        }
    }

    pub(crate) fn volume() -> Self {
        Self {
            network: false,
            volume: true,
            battery: false,
        }
    }

    pub(crate) fn battery() -> Self {
        Self {
            network: false,
            volume: false,
            battery: true,
        }
    }
}

struct State {
    network: Network,
    volume: Option<(u8, bool)>,
    battery: Option<Battery>,
}

fn read() -> State {
    State {
        network: system::network(),
        volume: system::volume(SINK),
        battery: system::battery(),
    }
}

fn network_icon(net: &Network) -> &'static str {
    if net.wired {
        "network-wired-symbolic"
    } else if net.wifi.is_some() {
        "network-wireless-signal-excellent-symbolic"
    } else {
        "network-wireless-offline-symbolic"
    }
}

fn volume_icon(volume: Option<(u8, bool)>) -> &'static str {
    match volume {
        None | Some((0, _) | (_, true)) => "audio-volume-muted-symbolic",
        Some((p, _)) if p < 34 => "audio-volume-low-symbolic",
        Some((p, _)) if p < 67 => "audio-volume-medium-symbolic",
        Some(_) => "audio-volume-high-symbolic",
    }
}

fn battery_icon(battery: Battery) -> String {
    let level = u32::from(battery.percent).div_ceil(10) * 10;
    let charging = if battery.charging { "-charging" } else { "" };
    format!("battery-level-{level}{charging}-symbolic")
}

pub(crate) fn build(shown: Shown, ctx: &PartContext) -> Widget {
    let content = GtkBox::new(ctx.direction(), 8);
    let size = ctx.icon("quick-settings", ICON);
    let picture = |on: bool| {
        let image = Image::new();
        image.set_pixel_size(size);
        image.set_visible(on);
        content.append(&image);
        image
    };
    let network = picture(shown.network);
    let volume = picture(shown.volume);
    let battery = picture(false);
    let percent = Label::new(None);
    percent.set_visible(false);
    content.append(&percent);

    let button = Button::new();
    button.add_css_class("zohara-status");
    button.set_child(Some(&content));
    if let Some(click) = ctx.on_quick_settings_click.clone() {
        button.connect_clicked(move |_| click());
    }

    let weak = button.downgrade();
    let show = move |state: State| {
        let Some(button) = weak.upgrade() else {
            return;
        };
        network.set_icon_name(Some(network_icon(&state.network)));
        volume.set_icon_name(Some(volume_icon(state.volume)));
        battery.set_visible(shown.battery && state.battery.is_some());
        percent.set_visible(battery.is_visible());
        let mut tip = Vec::new();
        if shown.network {
            tip.push(match &state.network.wifi {
                _ if state.network.wired => "Wired network".to_owned(),
                Some(name) => format!("Wi-Fi: {name}"),
                None => "Not connected".to_owned(),
            });
        }
        if let Some((level, muted)) = state.volume.filter(|_| shown.volume) {
            tip.push(if muted {
                "Sound muted".to_owned()
            } else {
                format!("Volume {level}%")
            });
        }
        if let Some(b) = state.battery.filter(|_| shown.battery) {
            battery.set_icon_name(Some(&battery_icon(b)));
            percent.set_text(&format!("{}%", b.percent));
            tip.push(format!(
                "Battery {}%{}",
                b.percent,
                if b.charging { ", charging" } else { "" }
            ));
        }
        button.set_tooltip_text(Some(&tip.join("\n")));
    };

    // asked off the drawing thread, again and again while the button exists
    let weak = button.downgrade();
    glib::spawn_future_local(async move {
        loop {
            let Ok(state) = gio::spawn_blocking(read).await else {
                break;
            };
            if weak.upgrade().is_none() {
                break;
            }
            show(state);
            glib::timeout_future(Duration::from_secs(2)).await;
        }
    });
    button.upcast()
}
