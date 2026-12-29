//! Smaller parts of the bar: the title of the window in use, a search button, what plays, the date, and how busy the
//! computer is.
//!
//! They read by themselves and only while they are on the screen; what takes time (the players on the session bus) is asked
//! away from the drawing. A title or a track is another program's text: it is shown as plain text, on one line, cut.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Image, Label, Orientation, Widget, gio, glib, pango};
use shell_model::WindowInfo;
use shell_services::media::{self, Control};

use crate::PartContext;

/// The longest title when the preset does not say, in characters.
const TITLE: u16 = 40;
/// The longest a preset can ask for: more would push the rest off the bar.
const MOST_TITLE: u16 = 120;
/// The longest words about what plays.
const TRACK: i32 = 28;

/// Runs `look` now and then every `every`, for as long as `widget` lives, and only while it is on the screen.
fn keep(widget: &impl IsA<Widget>, every: Duration, look: impl Fn() + 'static) {
    look();
    let weak = widget.upcast_ref::<Widget>().downgrade();
    glib::timeout_add_local(every, move || {
        let Some(widget) = weak.upgrade() else { return glib::ControlFlow::Break };
        if widget.is_mapped() {
            look();
        }
        glib::ControlFlow::Continue
    });
}

/// One line, cut at the end.
fn line(most: i32) -> Label {
    let label = Label::new(None);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.set_single_line_mode(true);
    label.set_max_width_chars(most);
    label
}

/// Sets a label's text only when it is another one: each change draws the bar again.
fn say(label: &Label, text: &str) {
    if label.text() != text {
        label.set_text(text);
    }
}

/// The title to show: the window in use, else nothing.
fn title_of(windows: &[WindowInfo]) -> String {
    let title = windows.iter().find(|w| w.active && !w.minimized).map(|w| w.title.as_str()).unwrap_or_default();
    shell_services::system::plain(title, usize::from(MOST_TITLE) * 2)
}

/// The title of the window in use. A side bar has no room for one and shows nothing.
pub(crate) fn window_title(most: Option<u16>, ctx: &PartContext) -> Widget {
    let label = line(i32::from(most.unwrap_or(TITLE).clamp(4, MOST_TITLE)));
    label.add_css_class("zohara-window-title");
    let Some(windows) = ctx.windows.clone().filter(|_| !ctx.vertical) else {
        label.set_visible(false);
        return label.upcast();
    };
    let shown = label.downgrade();
    // a hidden label is never mapped, so it stays there, empty
    keep(&label, Duration::from_millis(200), move || {
        let Some(label) = shown.upgrade() else { return };
        let title = title_of(&windows.borrow());
        if label.text() != title {
            label.set_tooltip_text(Some(title.as_str()).filter(|t| !t.is_empty()));
            label.set_text(&title);
        }
    });
    label.upcast()
}

/// A button that opens the start menu, whose search takes what is typed.
pub(crate) fn search(words: Option<&str>, ctx: &PartContext) -> Widget {
    let content = GtkBox::new(Orientation::Horizontal, 8);
    let icon = Image::from_icon_name("system-search-symbolic");
    icon.set_pixel_size(ctx.icon("search", 16));
    content.append(&icon);
    let words = words.unwrap_or("Search").trim();
    if !ctx.vertical && !words.is_empty() {
        let label = line(24);
        label.set_text(words);
        content.append(&label);
    }
    let button = Button::new();
    button.add_css_class("zohara-search");
    button.set_focusable(false);
    button.set_tooltip_text(Some("Search programs, files and settings"));
    button.set_child(Some(&content));
    if let Some(open) = ctx.on_launcher_click.clone() {
        button.connect_clicked(move |_| open());
    }
    button.upcast()
}

/// "Title, Artist", or the title alone.
fn track_words(title: &str, artist: &str) -> String {
    let (title, artist) = (shell_services::system::plain(title, 200), shell_services::system::plain(artist, 200));
    match (title.trim(), artist.trim()) {
        ("", artist) => artist.to_owned(),
        (title, "") => title.to_owned(),
        (title, artist) => format!("{title}, {artist}"),
    }
}

/// What plays, with play or pause and the next track. Not there while no player has a track.
pub(crate) fn now_playing(ctx: &PartContext) -> Widget {
    // the outer box stays on the bar, so that `keep` goes on looking while nothing plays
    let outer = GtkBox::new(ctx.direction(), 0);
    let inner = GtkBox::new(ctx.direction(), 4);
    inner.add_css_class("zohara-media");
    inner.set_visible(false);
    let size = ctx.icon("media", 16);
    let button = |icon: &str, tip: &str| {
        let image = Image::from_icon_name(icon);
        image.set_pixel_size(size);
        let button = Button::new();
        button.set_child(Some(&image));
        button.set_has_frame(false);
        button.set_focusable(false);
        button.set_valign(gtk4::Align::Center);
        button.set_tooltip_text(Some(tip));
        (button, image)
    };
    let words = line(TRACK);
    words.set_visible(!ctx.vertical);
    let (play, play_icon) = button("media-playback-start-symbolic", "Play");
    let (next, _) = button("media-skip-forward-symbolic", "Next");
    inner.append(&words);
    inner.append(&play);
    inner.append(&next);
    outer.append(&inner);

    let player: Rc<RefCell<Option<String>>> = Rc::default();
    let asking = Rc::new(Cell::new(false));
    let look: Rc<dyn Fn()> = {
        let (player, weak, words, play, icon) = (player.clone(), inner.downgrade(), words.downgrade(), play.downgrade(), play_icon.downgrade());
        Rc::new(move || {
            // a player that is slow to answer is not asked twice
            if asking.replace(true) {
                return;
            }
            let (asking, player, weak, words, play, icon) = (asking.clone(), player.clone(), weak.clone(), words.clone(), play.clone(), icon.clone());
            glib::spawn_future_local(async move {
                let track = gio::spawn_blocking(media::now_playing).await.ok().flatten();
                asking.set(false);
                let (Some(inner), Some(words), Some(play), Some(icon)) = (weak.upgrade(), words.upgrade(), play.upgrade(), icon.upgrade()) else { return };
                inner.set_visible(track.is_some());
                if let Some(track) = &track {
                    let text = track_words(&track.title, &track.artist);
                    say(&words, &text);
                    inner.set_tooltip_text(Some(&text));
                    let (name, tip) = if track.playing { ("media-playback-pause-symbolic", "Pause") } else { ("media-playback-start-symbolic", "Play") };
                    icon.set_icon_name(Some(name));
                    play.set_tooltip_text(Some(tip));
                }
                *player.borrow_mut() = track.map(|t| t.player);
            });
        })
    };
    for (button, what) in [(&play, Control::PlayPause), (&next, Control::Next)] {
        let (player, look) = (player.clone(), Rc::downgrade(&look));
        button.connect_clicked(move |_| {
            let Some(name) = player.borrow().clone() else { return };
            let look = look.clone();
            glib::spawn_future_local(async move {
                let _ = gio::spawn_blocking(move || media::control(&name, what)).await;
                if let Some(look) = look.upgrade() {
                    look();
                }
            });
        });
    }
    keep(&outer, Duration::from_secs(3), move || look());
    outer.upcast()
}

/// The date as the bar shows it; a side bar has room for the day of the month over the month.
fn date_format(week: bool, vertical: bool) -> &'static str {
    match (vertical, week) {
        (true, _) => "%-d\n%b",
        (false, true) => "%a %-e %b, week %-V",
        (false, false) => "%a %-e %b",
    }
}

/// The date. A click opens the card with the month.
pub(crate) fn date(week: bool, ctx: &PartContext) -> Widget {
    let label = Label::new(None);
    label.set_justify(gtk4::Justification::Center);
    let button = Button::new();
    button.add_css_class("zohara-date");
    button.set_has_frame(false);
    button.set_focusable(false);
    button.set_tooltip_text(Some("Calendar"));
    button.set_child(Some(&label));
    if let Some(open) = ctx.on_clock_click.clone() {
        button.connect_clicked(move |_| open());
    }
    let (format, shown) = (date_format(week, ctx.vertical), label.downgrade());
    keep(&button, Duration::from_secs(5), move || {
        if let (Some(label), Some(text)) = (shown.upgrade(), glib::DateTime::now_local().ok().and_then(|n| n.format(format).ok())) {
            // `%e` puts a space before a single digit
            say(&label, &text.replace("  ", " "));
        }
    });
    button.upcast()
}

/// The first line of `/proc/stat`: the time spent working and all of it, in ticks since the start.
fn cpu_ticks(stat: &str) -> Option<(u64, u64)> {
    let mut words = stat.lines().next()?.split_whitespace();
    (words.next()? == "cpu").then_some(())?;
    // user nice system idle iowait irq softirq steal; the guest times after them are in user already
    let n: Vec<u64> = words.take(8).map(|w| w.parse().ok()).collect::<Option<_>>()?;
    let all: u64 = n.iter().sum();
    let idle = n.get(3)? + n.get(4).copied().unwrap_or(0);
    Some((all.saturating_sub(idle), all))
}

/// How busy the processor was between two readings, in percent.
fn cpu_percent(before: (u64, u64), now: (u64, u64)) -> Option<u8> {
    let all = now.1.checked_sub(before.1).filter(|a| *a > 0)?;
    // the idle time may step back a little on some kernels
    let busy = now.0.saturating_sub(before.0).min(all);
    Some((busy * 100).div_ceil(all).min(100) as u8)
}

/// The memory in use, in percent, from `/proc/meminfo`: what programs could not get.
fn memory_percent(info: &str) -> Option<u8> {
    let of = |name: &str| info.lines().find_map(|l| l.strip_prefix(name)?.split_whitespace().next()?.parse::<u64>().ok());
    let (all, free) = (of("MemTotal:").filter(|a| *a > 0)?, of("MemAvailable:")?);
    Some((all.saturating_sub(free) * 100 / all) as u8)
}

/// How busy the processor is and how much memory is in use, every two seconds.
pub(crate) fn system_monitor(cpu: bool, memory: bool, ctx: &PartContext) -> Widget {
    let row = GtkBox::new(ctx.direction(), if ctx.vertical { 2 } else { 10 });
    row.add_css_class("zohara-system-monitor");
    let label = |tip: &str| {
        let label = Label::new(None);
        label.set_tooltip_text(Some(tip));
        // digits of one width and room for "100%": what stands beside it does not move
        let even = pango::AttrList::new();
        even.insert(pango::AttrFontFeatures::new("tnum=1"));
        label.set_attributes(Some(&even));
        label.set_justify(gtk4::Justification::Center);
        label.set_width_chars(if ctx.vertical { 4 } else { 8 });
        if !ctx.vertical {
            label.set_xalign(0.0);
        }
        label
    };
    let (busy, used) = (label("Processor in use"), label("Memory in use"));
    for (shown, label) in [(cpu, &busy), (memory, &used)] {
        if shown {
            row.append(label);
        }
    }
    let gap = if ctx.vertical { "\n" } else { " " };
    let before: Cell<Option<(u64, u64)>> = Cell::new(None);
    let (busy, used) = (busy.downgrade(), used.downgrade());
    keep(&row, Duration::from_secs(2), move || {
        if let Some(label) = busy.upgrade().filter(|_| cpu) {
            let now = std::fs::read_to_string("/proc/stat").ok().and_then(|t| cpu_ticks(&t));
            let percent = before.replace(now).zip(now).and_then(|(b, n)| cpu_percent(b, n));
            say(&label, &format!("CPU{gap}{}", percent.map_or("–".to_owned(), |p| format!("{p}%"))));
        }
        if let Some(label) = used.upgrade().filter(|_| memory) {
            let percent = std::fs::read_to_string("/proc/meminfo").ok().and_then(|t| memory_percent(&t));
            say(&label, &format!("RAM{gap}{}", percent.map_or("–".to_owned(), |p| format!("{p}%"))));
        }
    });
    row.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;
    use shell_model::WindowId;

    fn window(title: &str, active: bool, minimized: bool) -> WindowInfo {
        WindowInfo {
            id: WindowId(title.into()), title: title.into(), app_id: None, workspace_id: None, output_id: None,
            active, minimized, maximized: false, fullscreen: false,
        }
    }

    #[test]
    fn the_title_is_the_window_in_use_and_nothing_without_one() {
        assert_eq!(title_of(&[window("a", false, false), window("b", true, false)]), "b");
        assert_eq!(title_of(&[window("a", false, false), window("b", true, true)]), "");
        assert_eq!(title_of(&[]), "");
        assert!(!title_of(&[window("two\nlines", true, false)]).contains('\n'), "it stays on one line");
    }

    #[test]
    fn a_track_is_its_title_and_artist() {
        assert_eq!(track_words("Song", "Band"), "Song, Band");
        assert_eq!(track_words("Song", " "), "Song");
        assert_eq!(track_words("", "Band"), "Band");
    }

    #[test]
    fn the_processor_is_read_between_two_looks() {
        let a = cpu_ticks("cpu  100 0 100 700 100 0 0 0 50 0\ncpu0 1 2 3 4").unwrap();
        assert_eq!(a, (200, 1000), "waiting for a disk is not working, and the guest time is not counted twice");
        let b = cpu_ticks("cpu  150 0 150 850 150 0 0 0 0 0").unwrap();
        assert_eq!(cpu_percent(a, b), Some(34));
        assert_eq!(cpu_percent(a, a), None, "no time went by");
        assert_eq!(cpu_percent(b, a), None, "the counters began again");
        assert_eq!(cpu_ticks("intr 5"), None);
        assert_eq!(cpu_ticks("cpu 1 x 3 4"), None);
    }

    #[test]
    fn the_memory_in_use_is_what_programs_cannot_get() {
        assert_eq!(memory_percent("MemTotal:  1000 kB\nMemFree: 10 kB\nMemAvailable:   250 kB\n"), Some(75));
        assert_eq!(memory_percent("MemTotal: 0 kB\nMemAvailable: 0 kB"), None);
        assert_eq!(memory_percent("MemTotal: 1000 kB"), None);
    }

    #[test]
    fn a_side_bar_has_a_short_date() {
        assert_eq!(date_format(true, true), "%-d\n%b");
        assert!(date_format(true, false).contains("%-V") && !date_format(false, false).contains("%-V"));
    }
}
