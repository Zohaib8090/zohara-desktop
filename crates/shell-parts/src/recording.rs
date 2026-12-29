//! The sign that the screen is recorded: the time it has run, the microphone when it is on, and Stop. Beside it, while
//! instant replay runs, its own sign with Save and Stop. It takes no room while neither runs. The bar part is built here,
//! and the small window that stands in for it over a full-screen window uses the same sign (`shell-surface`).

use std::{
    cell::RefCell,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use gtk4::{Box as GtkBox, Button, CssProvider, Image, Label, Orientation, Widget, glib, prelude::*};
use shell_model::record::{self as model, Recorded, Recording};
use shell_services::control;

use crate::{ICON, PartContext};

/// How often the compositor's word is read and the time said again.
const EVERY: Duration = Duration::from_millis(250);

/// White on a deep red, the colour of a recording; the replay, which keeps nothing until asked, on a darker one. The same
/// in light and dark.
const CSS: &str = "box.zohara-recording-pill { background: #b3261e; color: #ffffff; border-radius: 999px; padding: 2px 3px 2px 10px; margin: 0 4px; } \
    box.zohara-recording-pill.replay { background: #6e1f1a; } \
    box.zohara-recording-pill.upright { padding: 8px 3px 3px 3px; margin: 3px 0; } \
    box.zohara-recording-pill label, box.zohara-recording-pill image { color: #ffffff; } \
    box.zohara-recording-pill label.zohara-recording-time { font-feature-settings: \"tnum\"; font-weight: bold; } \
    box.zohara-recording-pill.upright label { font-size: 10px; } \
    box.zohara-recording-pill button { background: #ffffff; color: #8c1d18; border: none; box-shadow: none; \
      border-radius: 999px; padding: 1px 10px; min-height: 0; min-width: 0; font-weight: bold; } \
    box.zohara-recording-pill.upright button { padding: 4px; } \
    box.zohara-recording-pill button label, box.zohara-recording-pill button image { color: #8c1d18; } \
    box.zohara-recording-pill button:hover { background: #ffd9d6; }";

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

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The words of the replay's sign.
pub fn replay_words(seconds: u32) -> String {
    format!("Replay {seconds} s")
}

/// A button of a pill: words, or on a side bar a picture alone, with its words as the hint.
fn pill_button(vertical: bool, icon_size: i32, words: &str, icon: &str, hint: &str) -> Button {
    let button = Button::new();
    if vertical {
        let picture = Image::from_icon_name(icon);
        picture.set_pixel_size(icon_size);
        button.set_child(Some(&picture));
    } else {
        button.set_label(words);
    }
    button.set_focusable(false);
    button.set_tooltip_text(Some(hint));
    button
}

struct Pill {
    root: GtkBox,
    words: Label,
    mic: Image,
}

fn pill(vertical: bool, icon_size: i32, icon: &str) -> Pill {
    let root = GtkBox::new(if vertical { Orientation::Vertical } else { Orientation::Horizontal }, if vertical { 4 } else { 8 });
    root.add_css_class("zohara-recording-pill");
    if vertical {
        root.add_css_class("upright");
    }
    root.set_valign(gtk4::Align::Center);
    root.set_halign(gtk4::Align::Center);
    let picture = Image::from_icon_name(icon);
    picture.set_pixel_size(icon_size);
    root.append(&picture);
    let words = Label::new(None);
    words.add_css_class("zohara-recording-time");
    root.append(&words);
    let mic = Image::from_icon_name("audio-input-microphone-symbolic");
    mic.set_pixel_size(icon_size);
    mic.set_tooltip_text(Some("The microphone is on"));
    mic.set_visible(false);
    root.append(&mic);
    root.set_visible(false);
    Pill { root, words, mic }
}

/// Both pills, and what keeps them true.
pub struct Signs {
    pub root: GtkBox,
    record: Pill,
    replay: Pill,
    pub stop: Button,
    pub save: Button,
    pub replay_stop: Button,
    vertical: bool,
}

impl Signs {
    /// `vertical`: for a bar at a side, where there is no room for words.
    pub fn new(vertical: bool, icon: i32) -> Self {
        style();
        let root = GtkBox::new(if vertical { Orientation::Vertical } else { Orientation::Horizontal }, 0);
        let record = pill(vertical, icon, "media-record-symbolic");
        let stop = pill_button(vertical, icon, "Stop", "media-playback-stop-symbolic", "Stop recording");
        record.root.append(&stop);
        let replay = pill(vertical, icon, "media-playlist-repeat-symbolic");
        replay.root.add_css_class("replay");
        let save = pill_button(vertical, icon, "Save", "document-save-symbolic", "Save the last seconds");
        let replay_stop = pill_button(vertical, icon, "Off", "media-playback-stop-symbolic", "Turn instant replay off");
        replay.root.append(&save);
        replay.root.append(&replay_stop);
        root.append(&record.root);
        root.append(&replay.root);
        Self { root, record, replay, stop, save, replay_stop, vertical }
    }

    /// Shows what is recorded at `now`, and returns the words said (for the tests), empty when neither runs.
    pub fn show(&self, state: Recording, now: u64) -> String {
        let mut said = Vec::new();
        self.record.root.set_visible(state.record.is_some());
        if let Some(record) = state.record {
            let words = model::words(record, now);
            // on a side bar there is room for the time alone
            let short = match record {
                Recorded::Counting(left) => left.to_string(),
                Recorded::On { since, .. } => model::clock(now.saturating_sub(since)),
                Recorded::Saving => "…".to_owned(),
            };
            self.record.words.set_text(if self.vertical { &short } else { &words });
            self.record.root.set_tooltip_text(Some(&words));
            let mic = matches!(record, Recorded::On { mic: true, .. });
            self.record.mic.set_visible(mic);
            self.stop.set_visible(record != Recorded::Saving);
            said.push(if mic { format!("{words} mic") } else { words });
        }
        self.replay.root.set_visible(state.replay.is_some());
        if let Some(replay) = state.replay {
            let words = replay_words(replay.seconds);
            self.replay.words.set_text(if self.vertical { "" } else { &words });
            self.replay.words.set_visible(!self.vertical);
            self.replay.root.set_tooltip_text(Some(&format!("Instant replay keeps the last {} seconds", replay.seconds)));
            self.replay.mic.set_visible(replay.mic);
            said.push(if replay.mic { format!("{words} mic") } else { words });
        }
        said.join(", ")
    }

    /// Wires the buttons. `log` is told what was pressed.
    pub fn connect(&self, log: impl Fn(&str) + Clone + 'static) {
        let told = |ok: bool, what: &str| if ok { what.to_owned() } else { format!("{what}-failed") };
        let say = log.clone();
        self.stop.connect_clicked(move |_| say(&told(control::record_stop(), "stop")));
        let say = log.clone();
        self.save.connect_clicked(move |_| say(&told(control::replay_save(), "save")));
        self.replay_stop.connect_clicked(move |_| log(&told(control::replay(false), "replay-off")));
    }

    /// Reads the compositor's word again and again, and tells `shown` what it was. Ends when `shown` says nobody is left.
    /// Nothing that lasts as long as the loop holds these widgets.
    pub fn watch(&self, shown: impl Fn(Recording, &str) -> bool + 'static) {
        let weak = self.weak();
        let shown = move || {
            let Some(signs) = weak.upgrade() else { return false };
            let state = control::recording();
            let said = signs.show(state, now());
            shown(state, &said)
        };
        if !shown() {
            return;
        }
        glib::spawn_future_local(async move {
            loop {
                glib::timeout_future(EVERY).await;
                if !shown() {
                    break;
                }
            }
        });
    }

    fn weak(&self) -> Weak {
        let pill = |p: &Pill| (p.root.downgrade(), p.words.downgrade(), p.mic.downgrade());
        Weak {
            root: self.root.downgrade(),
            record: pill(&self.record),
            replay: pill(&self.replay),
            stop: self.stop.downgrade(),
            save: self.save.downgrade(),
            replay_stop: self.replay_stop.downgrade(),
            vertical: self.vertical,
        }
    }
}

type WeakPill = (glib::WeakRef<GtkBox>, glib::WeakRef<Label>, glib::WeakRef<Image>);

struct Weak {
    root: glib::WeakRef<GtkBox>,
    record: WeakPill,
    replay: WeakPill,
    stop: glib::WeakRef<Button>,
    save: glib::WeakRef<Button>,
    replay_stop: glib::WeakRef<Button>,
    vertical: bool,
}

impl Weak {
    fn upgrade(&self) -> Option<Signs> {
        let pill = |p: &WeakPill| Some(Pill { root: p.0.upgrade()?, words: p.1.upgrade()?, mic: p.2.upgrade()? });
        Some(Signs {
            root: self.root.upgrade()?,
            record: pill(&self.record)?,
            replay: pill(&self.replay)?,
            stop: self.stop.upgrade()?,
            save: self.save.upgrade()?,
            replay_stop: self.replay_stop.upgrade()?,
            vertical: self.vertical,
        })
    }
}

/// Where a button is, in points from the corner of its window: for the tests, as the signs beside it come and go.
fn place_of(button: &Button) -> Option<String> {
    if !button.is_visible() || !button.is_mapped() {
        return None;
    }
    // not yet laid out, it has next to no size
    let bounds = button.root().and_then(|r| button.compute_bounds(&r)).filter(|b| b.width() >= 8.0 && b.height() >= 8.0 && b.x() >= 0.0 && b.y() >= 0.0)?;
    Some(format!("{},{},{},{}", bounds.x() as i32, bounds.y() as i32, bounds.width() as i32, bounds.height() as i32))
}

/// The bar part.
pub fn build(ctx: &PartContext) -> Widget {
    let signs = Signs::new(ctx.vertical, ctx.icon("recording", ICON - 4));
    signs.root.set_visible(false);
    let root = signs.root.clone();
    let log = ctx.on_event.clone();
    let pressed = log.clone();
    signs.connect(move |what| {
        if let Some(log) = &pressed {
            log(&format!("recording:{what}"));
        }
    });
    let weak = root.downgrade();
    let buttons = [("stop-at", signs.stop.downgrade()), ("save-at", signs.save.downgrade()), ("off-at", signs.replay_stop.downgrade())];
    let said = RefCell::new(String::new());
    let places = RefCell::new([String::new(), String::new(), String::new()]);
    signs.watch(move |state, words| {
        let Some(root) = weak.upgrade() else { return false };
        root.set_visible(state.any());
        let Some(log) = &log else { return true };
        let mut said = said.borrow_mut();
        if *said != words {
            log(&format!("recording:{}", if words.is_empty() { "off" } else { words }));
            *said = words.to_owned();
        }
        for ((name, button), place) in buttons.iter().zip(places.borrow_mut().iter_mut()) {
            let now = button.upgrade().and_then(|b| place_of(&b)).unwrap_or_default();
            if !now.is_empty() && *place != now {
                log(&format!("recording:{name} {now}"));
                *place = now;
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
    fn the_replays_sign_says_how_much_is_kept() {
        assert_eq!(replay_words(30), "Replay 30 s");
    }
}
