//! The sign that the screen is shared (a call, a recording): what is shared, the program that receives it when it can be
//! named, and Stop, which ends every share at once. It takes no room while nothing is shared. The bar part is built here,
//! and the small window that stands in for it over a full-screen window uses the same sign (`shell-surface`).

use std::time::Duration;

use gtk4::{
    Box as GtkBox, Button, CssProvider, Image, Label, Orientation, Widget, gio, glib, pango, prelude::*,
};
use shell_model::share::Sharing;
use shell_services::{control, privacy};

use crate::{ICON, PartContext};

/// How often the compositor's word is read, and how many of those pass between two looks for who receives.
const EVERY: Duration = Duration::from_millis(400);
const NAMES_EVERY: u32 = 4;
/// The most characters of the words before they are cut short.
const MOST_WIDE: i32 = 34;

/// White on a deep amber, the colour of the privacy sign: the same in light and dark.
const CSS: &str = "box.zohara-sharing-sign { background: #b04d00; color: #ffffff; border-radius: 999px; padding: 2px 3px 2px 10px; margin: 0 4px; } \
    box.zohara-sharing-sign.upright { padding: 8px 3px 3px 3px; } \
    box.zohara-sharing-sign label, box.zohara-sharing-sign image { color: #ffffff; } \
    box.zohara-sharing-sign button.zohara-sharing-stop { background: #ffffff; color: #7a3500; border: none; box-shadow: none; \
      border-radius: 999px; padding: 1px 10px; min-height: 0; min-width: 0; font-weight: bold; } \
    box.zohara-sharing-sign.upright button.zohara-sharing-stop { padding: 4px; } \
    box.zohara-sharing-sign button.zohara-sharing-stop label, box.zohara-sharing-sign button.zohara-sharing-stop image { color: #7a3500; } \
    box.zohara-sharing-sign button.zohara-sharing-stop:hover { background: #ffe3cc; }";

thread_local! {
    static STYLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn style() {
    if STYLED.replace(true) {
        return;
    }
    let provider = CssProvider::new();
    provider.load_from_string(CSS);
    if let Some(display) = gtk4::gdk::Display::default() {
        // above the bar's own rule for flat buttons
        gtk4::style_context_add_provider_for_display(&display, &provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
    }
}

/// The words of the sign: what is shared, and who receives it.
pub fn words(sharing: Sharing, receivers: &[String]) -> String {
    if receivers.is_empty() {
        sharing.words().to_owned()
    } else {
        format!("{} · {}", sharing.words(), receivers.join(", "))
    }
}

/// The sign itself. `vertical`: for a bar at a side, where there is no room for words.
pub struct Sign {
    pub root: GtkBox,
    picture: Image,
    words: Label,
    pub stop: Button,
    /// The words are never squeezed away (the small window, which is only as large as it must be).
    whole: bool,
}

impl Sign {
    pub fn new(vertical: bool, icon: i32) -> Self {
        style();
        let root = GtkBox::new(if vertical { Orientation::Vertical } else { Orientation::Horizontal }, 8);
        root.add_css_class("zohara-sharing-sign");
        root.set_valign(gtk4::Align::Center);
        root.set_halign(gtk4::Align::Center);
        let picture = Image::from_gicon(&gio::ThemedIcon::from_names(&["screen-shared-symbolic", "video-display-symbolic", "computer-symbolic"]));
        picture.set_pixel_size(icon);
        let words = Label::new(None);
        words.set_ellipsize(pango::EllipsizeMode::End);
        words.set_max_width_chars(MOST_WIDE);
        words.set_visible(!vertical);
        let stop = Button::new();
        if vertical {
            let square = Image::from_icon_name("media-playback-stop-symbolic");
            square.set_pixel_size(icon);
            stop.set_child(Some(&square));
            root.add_css_class("upright");
        } else {
            stop.set_label("Stop");
        }
        stop.add_css_class("zohara-sharing-stop");
        stop.set_focusable(false);
        stop.set_tooltip_text(Some("Stop sharing"));
        root.append(&picture);
        root.append(&words);
        root.append(&stop);
        Self { root, picture, words, stop, whole: false }
    }

    /// Keeps the words from being cut short while they are no longer than the most: a window that is only as large as
    /// its least would show "..." alone.
    pub fn keep_whole(&mut self) {
        self.whole = true;
    }

    /// Says the words later without keeping the sign alive: nothing that lasts as long as the loop may hold its widgets.
    pub fn sayer(&self) -> impl Fn(&str) + use<> {
        let (words, picture, root) = (self.words.downgrade(), self.picture.downgrade(), self.root.downgrade());
        let whole = self.whole;
        move |text| {
            if let (Some(words), Some(picture), Some(root)) = (words.upgrade(), picture.upgrade(), root.upgrade()) {
                words.set_text(text);
                if whole {
                    words.set_width_chars(i32::try_from(text.chars().count()).unwrap_or(MOST_WIDE).min(MOST_WIDE));
                }
                picture.set_tooltip_text(Some(text));
                root.set_tooltip_text(Some(text));
            }
        }
    }
}

/// Keeps a sign true: `shown` is told the words while something is shared, and `None` when nothing is, about twice a second.
/// Ends when `shown` says there is nobody to tell.
pub fn watch(shown: impl Fn(Option<&str>) -> bool + 'static) {
    glib::spawn_future_local(async move {
        let mut receivers: Vec<String> = Vec::new();
        let mut round = 0u32;
        loop {
            let sharing = control::sharing();
            if sharing.any() {
                // who receives takes a moment to know, and is asked for again and again: programs come and go
                if receivers.is_empty() || round.is_multiple_of(NAMES_EVERY) {
                    let Ok(found) = gio::spawn_blocking(privacy::receivers).await else {
                        break;
                    };
                    receivers = found;
                }
                round = round.wrapping_add(1);
            } else {
                receivers.clear();
                round = 0;
            }
            let text = sharing.any().then(|| words(sharing, &receivers));
            if !shown(text.as_deref()) {
                break;
            }
            glib::timeout_future(EVERY).await;
        }
    });
}

/// The bar part.
pub fn build(ctx: &PartContext) -> Widget {
    let sign = Sign::new(ctx.vertical, ctx.icon("screen-share", ICON - 4));
    sign.root.set_visible(false);
    let root = sign.root.clone();
    let log = ctx.on_event.clone();
    let stopped = log.clone();
    let weak = root.downgrade();
    sign.stop.connect_clicked(move |_| {
        let told = control::share_stop();
        if let Some(log) = &stopped {
            log(if told { "sharing:stop" } else { "sharing:stop-failed" });
        }
        if let Some(root) = weak.upgrade().filter(|_| told) {
            root.set_visible(false);
        }
    });
    let (weak, say, stop) = (sign.root.downgrade(), sign.sayer(), sign.stop.downgrade());
    let said = std::cell::RefCell::new(None::<String>);
    let place = std::cell::RefCell::new(String::new());
    watch(move |text| {
        let Some(root) = weak.upgrade() else { return false };
        if let Some(text) = text {
            say(text);
        }
        root.set_visible(text.is_some());
        let mut said = said.borrow_mut();
        if said.as_deref() != text {
            if let Some(log) = &log {
                log(&format!("sharing:{}", text.unwrap_or("off")));
            }
            *said = text.map(str::to_owned);
        }
        // for the tests: where Stop is, in points from the corner of the bar's window. The signs beside it come and go
        if let (Some(log), Some(stop)) = (&log, stop.upgrade().filter(|_| text.is_some())) {
            let now = stop.root().and_then(|r| stop.compute_bounds(&r)).filter(|b| b.width() > 0.0);
            if let Some(b) = now {
                let now = format!("sharing:at {},{},{},{}", b.x() as i32, b.y() as i32, b.width() as i32, b.height() as i32);
                let mut place = place.borrow_mut();
                if *place != now {
                    log(&now);
                    *place = now;
                }
            }
        }
        true
    });
    root.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_say_what_is_shared_and_who_gets_it() {
        let screen = Sharing { screen: true, ..Default::default() };
        assert_eq!(words(screen, &[]), "Sharing screen");
        assert_eq!(words(screen, &["firefox".to_owned()]), "Sharing screen · firefox");
        let window = Sharing { window: true, ..Default::default() };
        assert_eq!(words(window, &["a".to_owned(), "b".to_owned()]), "Sharing a window · a, b");
    }
}
