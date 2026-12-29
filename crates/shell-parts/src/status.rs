//! The taskbar's status button: network, sound and battery at a glance. A click opens quick settings.

use std::{cell::{Cell, RefCell}, rc::Rc, time::{Duration, Instant}};

use gtk4::{
    Box as GtkBox, Button, EventControllerScroll, EventControllerScrollFlags, GestureClick, Image,
    Label, Widget, gdk, gio, glib, prelude::*,
};
use shell_model::privacy::{Holder, Users};
use shell_services::{privacy, system::{self, Battery, Network, SINK}};

use crate::{ICON, PartContext};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Shown {
    network: bool,
    volume: bool,
    battery: bool,
    quiet: bool,
    /// The privacy signs: a microphone, a camera or a screen while a program uses one.
    privacy: bool,
}

impl Shown {
    pub(crate) fn all() -> Self {
        Self {
            network: true,
            volume: true,
            battery: true,
            quiet: true,
            privacy: true,
        }
    }

    pub(crate) fn network() -> Self {
        Self {
            network: true,
            volume: false,
            battery: false,
            quiet: false,
            privacy: false,
        }
    }

    pub(crate) fn volume() -> Self {
        Self {
            network: false,
            volume: true,
            battery: false,
            quiet: false,
            privacy: false,
        }
    }

    pub(crate) fn battery() -> Self {
        Self {
            network: false,
            volume: false,
            battery: true,
            quiet: false,
            privacy: false,
        }
    }
}

struct State {
    network: Network,
    volume: Option<(u8, bool)>,
    battery: Option<Battery>,
    /// Do not disturb is on.
    quiet: bool,
    /// It came on without the person having asked (schedule, full screen).
    by_itself: bool,
    /// Airplane mode was switched on by the shell and not ended.
    airplane: bool,
}

fn read() -> State {
    State {
        network: system::network(),
        volume: system::volume(SINK),
        battery: system::battery(),
        quiet: system::quiet(),
        by_itself: system::quiet_by_itself(),
        airplane: system::airplane_began(),
    }
}

/// What stands beside the moon: "auto" while it is on by itself, and how many are kept.
fn beside_moon(by_itself: bool, count: usize) -> String {
    match (by_itself, count) {
        (true, 0) => "auto".to_owned(),
        (true, n) => format!("auto {n}"),
        (false, n) => n.to_string(),
    }
}

/// The Wi-Fi picture for a strength of 0 to 100. Without a reading it shows the full picture, as before.
fn wifi_icon(signal: Option<u8>) -> &'static str {
    match signal {
        None | Some(80..) => "network-wireless-signal-excellent-symbolic",
        Some(60..=79) => "network-wireless-signal-good-symbolic",
        Some(35..=59) => "network-wireless-signal-ok-symbolic",
        Some(1..=34) => "network-wireless-signal-weak-symbolic",
        Some(0) => "network-wireless-signal-none-symbolic",
    }
}

fn network_icon(net: &Network) -> &'static str {
    if net.wired {
        "network-wired-symbolic"
    } else if net.wifi.is_some() {
        wifi_icon(net.signal)
    } else {
        "network-wireless-offline-symbolic"
    }
}

/// Pixels of a touchpad's scroll for one step of the volume; a wheel's notch counts as 1.
const TOUCHPAD_STEP: f64 = 30.0;
/// The most steps waiting to be made.
const MOST_STEPS: i32 = 20;

/// Gathers a scroll's movement into whole steps, positive for louder. A touchpad sends many small movements, which
/// must not be a step each. Scrolling down gives a positive `dy` in GTK.
fn volume_steps(kept: &mut f64, dy: f64, per_step: f64) -> i32 {
    // a turn back starts afresh
    if *kept * dy < 0.0 {
        *kept = 0.0;
    }
    *kept += dy;
    let steps = (*kept / per_step).trunc();
    *kept -= steps * per_step;
    -(steps as i32)
}

/// A scroll over the sound picture changes the volume.
fn volume_on_scroll(picture: &Image) {
    picture.add_controller(volume_wheel(|| true));
}

/// A menu or a card hanging from a button is on a surface of its own: its wheel is not the bar's.
pub(crate) fn on_another_surface(wheel: &EventControllerScroll) -> bool {
    wheel.current_event().and_then(|e| e.surface()).is_some_and(|on| {
        wheel.widget().and_then(|w| w.native()).and_then(|n| n.surface()) != Some(on)
    })
}

/// A wheel that changes the volume while `on` says so. One call at a time: the steps that come meanwhile wait.
pub fn volume_wheel(on: impl Fn() -> bool + 'static) -> EventControllerScroll {
    let scroll = EventControllerScroll::new(EventControllerScrollFlags::VERTICAL);
    let (kept, waiting, busy) = (
        Cell::new(0.0),
        Rc::new(Cell::new(0)),
        Rc::new(Cell::new(false)),
    );
    scroll.connect_scroll(move |scroll, _, dy| {
        if !on() || on_another_surface(scroll) {
            return glib::Propagation::Proceed;
        }
        let per_step = if scroll.unit() == gdk::ScrollUnit::Surface {
            TOUCHPAD_STEP
        } else {
            1.0
        };
        let mut left = kept.get();
        let steps = volume_steps(&mut left, dy, per_step);
        kept.set(left);
        waiting.set((waiting.get() + steps).clamp(-MOST_STEPS, MOST_STEPS));
        if waiting.get() != 0 && !busy.replace(true) {
            let (waiting, busy) = (Rc::clone(&waiting), Rc::clone(&busy));
            glib::spawn_future_local(async move {
                while waiting.get() != 0 {
                    let up = waiting.get() > 0;
                    waiting.set(waiting.get() - if up { 1 } else { -1 });
                    let _ = gio::spawn_blocking(move || system::step_volume(SINK, up, system::STEP)).await;
                }
                busy.set(false);
            });
        }
        glib::Propagation::Stop
    });
    scroll
}

/// Runs a program's call off the main thread; the shell does not wait for it. The state is read again on the next tick.
fn in_background(job: impl FnOnce() + Send + 'static) {
    glib::spawn_future_local(async move {
        let _ = gio::spawn_blocking(job).await;
    });
}

fn volume_icon(volume: Option<(u8, bool)>) -> &'static str {
    match volume {
        None | Some((0, _) | (_, true)) => "audio-volume-muted-symbolic",
        Some((p, _)) if p < 34 => "audio-volume-low-symbolic",
        Some((p, _)) if p < 67 => "audio-volume-medium-symbolic",
        Some(_) => "audio-volume-high-symbolic",
    }
}

/// The names to try for the battery's picture: GNOME's, then Breeze's.
fn battery_icons(battery: Battery) -> [String; 2] {
    let level = u32::from(battery.percent).div_ceil(10) * 10;
    let charging = if battery.charging { "-charging" } else { "" };
    let usual = if battery.charging && level == 100 {
        // a full battery on the charger has its own name
        "battery-level-100-charged-symbolic".to_owned()
    } else {
        format!("battery-level-{level}{charging}-symbolic")
    };
    [usual, format!("battery-{level:03}{charging}-symbolic")]
}

/// The airplane picture shows while the shell's airplane mode holds: not once Wi-Fi was switched on by other means.
fn shows_airplane(began: bool, wifi_on: Option<bool>) -> bool {
    began && wifi_on != Some(true)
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
    // these three stay hidden until the first reading says otherwise
    let vpn = picture(false);
    let airplane = picture(false);
    let volume = picture(shown.volume);
    let moon = picture(false);
    // the privacy signs stay hidden until a program uses the microphone, a camera or the screen
    let (mic, camera, screen) = (picture(false), picture(false), picture(false));
    mic.set_icon_name(Some("audio-input-microphone-symbolic"));
    camera.set_from_gicon(&gio::ThemedIcon::from_names(&["camera-web-symbolic", "camera-video-symbolic"]));
    screen.set_from_gicon(&gio::ThemedIcon::from_names(&["video-display-symbolic", "computer-symbolic"]));
    // the lines the privacy sign adds to the tooltip, as the sign last read them
    let sign_lines: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    // the notifications kept, beside the moon
    let kept = Label::new(None);
    kept.set_visible(false);
    content.append(&kept);
    let battery = picture(false);
    let percent = Label::new(None);
    percent.set_visible(false);
    content.append(&percent);
    if shown.battery {
        saver_leaf(&picture(false), ctx.on_event.clone());
    }
    vpn.set_icon_name(Some("network-vpn-symbolic"));
    airplane.set_from_gicon(&gio::ThemedIcon::from_names(&[
        "airplane-mode-symbolic",
        // Breeze has no airplane-mode picture
        "transport-mode-flight",
    ]));
    moon.set_icon_name(Some("weather-clear-night-symbolic"));

    if shown.volume {
        // a scroll changes the volume, a middle click mutes it; neither waits for the program
        volume_on_scroll(&volume);
        let middle = GestureClick::new();
        middle.set_button(2);
        middle.connect_pressed(move |_, _, _, _| {
            in_background(|| {
                system::toggle_muted(SINK);
            })
        });
        volume.add_controller(middle);
    }
    let count_of = ctx.notification_count.clone();

    let button = Button::new();
    button.add_css_class("zohara-status");
    button.set_child(Some(&content));
    if let Some(click) = ctx.on_quick_settings_click.clone() {
        button.connect_clicked(move |_| click());
    }

    let weak = button.downgrade();
    let shown_lines = sign_lines.clone();
    let show = move |state: State| {
        let Some(button) = weak.upgrade() else {
            return;
        };
        network.set_icon_name(Some(network_icon(&state.network)));
        volume.set_icon_name(Some(volume_icon(state.volume)));
        battery.set_visible(shown.battery && state.battery.is_some());
        percent.set_visible(battery.is_visible());
        let count = count_of.as_ref().map_or(0, |c| c.get());
        moon.set_visible(shown.quiet && state.quiet);
        kept.set_visible(moon.is_visible() && (count > 0 || state.by_itself));
        kept.set_text(&beside_moon(state.by_itself, count));
        vpn.set_visible(shown.network && state.network.vpn);
        let flying = shown.network && shows_airplane(state.airplane, state.network.wifi_on);
        airplane.set_visible(flying);
        let mut tip = Vec::new();
        if shown.network {
            tip.push(match &state.network.wifi {
                _ if state.network.wired => "Wired network".to_owned(),
                Some(name) => match state.network.signal {
                    Some(signal) => format!("Wi-Fi: {name}, {signal}%"),
                    None => format!("Wi-Fi: {name}"),
                },
                None => "Not connected".to_owned(),
            });
            if state.network.vpn {
                tip.push("VPN connected".to_owned());
            }
        }
        if shown.quiet && state.quiet {
            let name = if state.by_itself { "Do not disturb, on by itself" } else { "Do not disturb" };
            tip.push(match count {
                0 => name.to_owned(),
                n => format!("{name}, {n} kept"),
            });
        }
        if flying {
            tip.push("Airplane mode".to_owned());
        }
        tip.extend(shown_lines.borrow().iter().cloned());
        if let Some((level, muted)) = state.volume.filter(|_| shown.volume) {
            tip.push(if muted {
                "Sound muted".to_owned()
            } else {
                format!("Volume {level}%")
            });
        }
        if let Some(b) = state.battery.filter(|_| shown.battery) {
            let names = battery_icons(b);
            battery.set_from_gicon(&gio::ThemedIcon::from_names(&[&names[0], &names[1]]));
            percent.set_text(&format!("{}%", b.percent));
            tip.push(format!(
                "Battery {}%{}",
                b.percent,
                if b.charging { ", charging" } else { "" }
            ));
        }
        button.set_tooltip_text(Some(&tip.join("\n")));
    };

    if shown.privacy {
        let weak = button.downgrade();
        glib::spawn_future_local(privacy_loop(weak, (mic, camera, screen), sign_lines.clone(), ctx.on_event.clone()));
    }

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

/// The leaf beside the battery while the power mode is power saver, chosen by hand or not. power-profiles-daemon says
/// when the mode changes, so nothing is asked over and over; without it there is no leaf.
fn saver_leaf(leaf: &Image, log: Option<Rc<dyn Fn(&str)>>) {
    leaf.set_from_gicon(&gio::ThemedIcon::from_names(&["power-profile-power-saver-symbolic", "battery-profile-powersave-symbolic"]));
    let weak = leaf.downgrade();
    let show = move |proxy: &gio::DBusProxy| {
        let Some(leaf) = weak.upgrade() else { return };
        let on = proxy.cached_property("ActiveProfile").and_then(|v| v.get::<String>()).as_deref() == Some("power-saver");
        if on != leaf.is_visible() {
            leaf.set_visible(on);
            if let Some(log) = &log {
                log(if on { "status:leaf on" } else { "status:leaf off" });
            }
        }
    };
    let weak = leaf.downgrade();
    gio::DBusProxy::for_bus(
        gio::BusType::System,
        gio::DBusProxyFlags::NONE,
        None,
        "org.freedesktop.UPower.PowerProfiles",
        "/org/freedesktop/UPower/PowerProfiles",
        "org.freedesktop.UPower.PowerProfiles",
        None::<&gio::Cancellable>,
        move |made| {
            let (Ok(proxy), Some(leaf)) = (made, weak.upgrade()) else { return };
            show(&proxy);
            proxy.connect_local("g-properties-changed", false, move |values| {
                if let Some(proxy) = values.first().and_then(|v| v.get::<gio::DBusProxy>().ok()) {
                    show(&proxy);
                }
                None
            });
            // the proxy lives as long as the picture
            leaf.connect_destroy(move |_| drop(proxy.clone()));
        },
    );
}

/// Shows the sign of each kind of use that is held now, and says in the tooltip which programs use it.
fn show_signs(signs: &(gtk4::Image, gtk4::Image, gtk4::Image), users: &Users, lines: &RefCell<Vec<String>>) {
    signs.0.set_visible(!users.microphone.is_empty());
    signs.1.set_visible(!users.camera.is_empty());
    signs.2.set_visible(!users.screen.is_empty());
    *lines.borrow_mut() = users.lines();
}

/// Asks which programs use the microphone, the camera or the screen, about once a second, and holds each sign for two
/// seconds after its last use. Ends with the button. A change is also written to the test log.
async fn privacy_loop(
    weak: glib::WeakRef<Button>,
    signs: (gtk4::Image, gtk4::Image, gtk4::Image),
    lines: Rc<RefCell<Vec<String>>>,
    log: Option<Rc<dyn Fn(&str)>>,
) {
    let mut holder = Holder::default();
    loop {
        let Ok(found) = gio::spawn_blocking(privacy::users).await else {
            break;
        };
        if weak.upgrade().is_none() {
            break;
        }
        let users = holder.update(Instant::now(), found).clone();
        let before = lines.borrow().clone();
        show_signs(&signs, &users, &lines);
        if let Some(log) = log.as_ref().filter(|_| before != *lines.borrow()) {
            log(&format!("privacy:{}", lines.borrow().join("; ")));
        }
        glib::timeout_future(Duration::from_secs(1)).await;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_moon_says_when_it_came_on_by_itself() {
        assert_eq!(super::beside_moon(true, 0), "auto");
        assert_eq!(super::beside_moon(true, 2), "auto 2");
        assert_eq!(super::beside_moon(false, 2), "2");
    }

    use super::*;

    #[test]
    fn wifi_picture_follows_the_strength() {
        assert_eq!(wifi_icon(Some(0)), "network-wireless-signal-none-symbolic");
        assert_eq!(wifi_icon(Some(1)), "network-wireless-signal-weak-symbolic");
        assert_eq!(wifi_icon(Some(34)), "network-wireless-signal-weak-symbolic");
        assert_eq!(wifi_icon(Some(35)), "network-wireless-signal-ok-symbolic");
        assert_eq!(wifi_icon(Some(60)), "network-wireless-signal-good-symbolic");
        assert_eq!(
            wifi_icon(Some(80)),
            "network-wireless-signal-excellent-symbolic"
        );
        assert_eq!(
            wifi_icon(Some(100)),
            "network-wireless-signal-excellent-symbolic"
        );
        assert_eq!(
            wifi_icon(None),
            "network-wireless-signal-excellent-symbolic",
            "no reading: the full picture"
        );
    }

    #[test]
    fn a_scroll_up_turns_the_volume_up() {
        let mut kept = 0.0;
        assert_eq!(volume_steps(&mut kept, -1.0, 1.0), 1);
        assert_eq!(volume_steps(&mut kept, 1.0, 1.0), -1);
        assert_eq!(volume_steps(&mut kept, 0.0, 1.0), 0);
        assert_eq!(volume_steps(&mut kept, -3.0, 1.0), 3);
    }

    #[test]
    fn a_touchpad_needs_some_way_for_each_step() {
        let mut kept = 0.0;
        let steps: i32 = (0..20)
            .map(|_| volume_steps(&mut kept, -3.0, TOUCHPAD_STEP))
            .sum();
        assert_eq!(
            steps, 2,
            "60 pixels in 20 movements are two steps, not twenty"
        );
        assert_eq!(volume_steps(&mut kept, -29.0, TOUCHPAD_STEP), 0);
        assert_eq!(
            volume_steps(&mut kept, 29.0, TOUCHPAD_STEP),
            0,
            "turning back"
        );
        assert_eq!(volume_steps(&mut kept, 1.0, TOUCHPAD_STEP), -1);
    }

    #[test]
    fn the_battery_pictures_have_names_that_exist() {
        let at = |percent, charging| battery_icons(Battery { percent, charging });
        assert_eq!(
            at(73, false),
            ["battery-level-80-symbolic", "battery-080-symbolic"]
        );
        assert_eq!(at(5, true)[0], "battery-level-10-charging-symbolic");
        assert_eq!(
            at(100, true),
            [
                "battery-level-100-charged-symbolic",
                "battery-100-charging-symbolic"
            ]
        );
    }

    #[test]
    fn no_airplane_picture_beside_working_wifi() {
        assert!(shows_airplane(true, Some(false)));
        assert!(shows_airplane(true, None));
        assert!(!shows_airplane(true, Some(true)));
        assert!(!shows_airplane(false, Some(false)));
    }

    #[test]
    fn the_wired_picture_wins_over_wifi() {
        let wired = Network {
            wired: true,
            wifi: Some("Home".into()),
            signal: Some(10),
            ..Default::default()
        };
        assert_eq!(network_icon(&wired), "network-wired-symbolic");
        let wifi = Network {
            wifi: Some("Home".into()),
            signal: Some(10),
            ..Default::default()
        };
        assert_eq!(network_icon(&wifi), "network-wireless-signal-weak-symbolic");
        assert_eq!(
            network_icon(&Network::default()),
            "network-wireless-offline-symbolic"
        );
    }
}
