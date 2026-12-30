//! The notification popups and the list of them: two layer-shell windows in the corner by the first bar.
//!
//! The texts come from other programs. They are set as plain text on labels, all but the body: its markup is written
//! anew by `notifications::markup` (bold, italic, web links, everything escaped). A link is opened by a click only.
//! While the screen is locked (and unless the preset says otherwise) a notification says only which program sent it.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CheckButton, CssProvider, Entry,
    EventControllerFocus, EventControllerKey, EventControllerMotion, GestureClick, Image, Label, Orientation, PolicyType,
    ProgressBar,
    PropagationPhase, ScrolledWindow, gdk, gio, glib, pango,
};
use gtk4_layer_shell::{Edge as LayerEdge, KeyboardMode, Layer, LayerShell};
use notifications::{Center, Drafts, Notification, Program, markup};
use shell_model::preset::{Edge, LookConfig, ThemeMode};
use ui_sizes::NotificationSizes;

use crate::{SurfaceEventCallback, apply_kwin_blur};

/// The sizes in use: what is set, else what a part does by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sizes {
    width: i32,
    icon: i32,
    text: u16,
    spacing: i32,
    padding: u16,
    radius: u16,
}

impl Sizes {
    fn new(set: &NotificationSizes, look_radius: u16, screen_width: Option<i32>) -> Self {
        let width = i32::from(set.width.unwrap_or(360));
        Self {
            // never wider than the screen
            width: screen_width.map_or(width, |w| width.min((w - 32).max(200))),
            icon: i32::from(set.icon.unwrap_or(40)),
            text: set.text.unwrap_or(13),
            spacing: i32::from(set.spacing.unwrap_or(8)),
            padding: set.padding.unwrap_or(12),
            radius: set
                .radius
                .unwrap_or(if look_radius > 0 { look_radius } else { 12 }),
        }
    }
}

/// The most lines of a body before it is collapsed.
const SHORT_LINES: i32 = 4;

/// How long ago, as it is shown. A clock set back says "now".
fn age(at: SystemTime, now: SystemTime) -> String {
    let seconds = now.duration_since(at).map_or(0, |d| d.as_secs());
    match seconds {
        0..60 => "now".to_owned(),
        60..3600 => format!("{} min ago", seconds / 60),
        3600..86_400 => format!("{} h ago", seconds / 3600),
        86_400..172_800 => "1 day ago".to_owned(),
        _ => format!("{} days ago", seconds / 86_400),
    }
}

/// Opens a link the person clicked, with the system's opener: the address is one argument, no shell reads it.
fn open_link(url: &str) {
    let Some(url) = markup::web_link(url).map(str::to_owned) else {
        return;
    };
    std::thread::spawn(move || {
        let mut command = Command::new("xdg-open");
        command.arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        shell_services::child_env::restore(&mut command);
        let done = command.status();
        if let Err(e) = done {
            eprintln!("shell-surface: could not open a link: {e}");
        }
    });
}

/// Whether a text needs more than `lines` lines in a column `width` pixels wide.
fn is_long(of: &Label, text: &str, width: i32, size: u16, lines: i32) -> bool {
    let layout = of.create_pango_layout(Some(text));
    let mut font = pango::FontDescription::new();
    // in points, so that it is measured at the person's text size as the label is drawn
    font.set_size((f64::from(size) * 0.75 * f64::from(pango::SCALE)) as i32);
    layout.set_font_description(Some(&font));
    layout.set_width(width.max(1) * pango::SCALE);
    layout.set_wrap(pango::WrapMode::WordChar);
    layout.line_count() > lines
}

fn css(look: &LookConfig, sizes: &Sizes) -> String {
    let ((r, g, b), fg) = match look.mode {
        ThemeMode::Dark => ((24, 26, 36), "#ffffff"),
        ThemeMode::Light => ((242, 244, 248), "#111111"),
    };
    let alpha = if look.glass.blur {
        look.glass.opacity.clamp(0.45, 0.85)
    } else {
        0.96
    };
    let Sizes {
        text,
        padding,
        radius,
        ..
    } = *sizes;
    let inner = radius.min(8);
    format!(
        "window.zohara-notify {{ background: transparent; color: {fg}; font-size: {}; }} \
         window.zohara-notify .zohara-notify-card {{ background-color: rgba({r}, {g}, {b}, {alpha:.2}); \
           color: {fg}; padding: {padding}px; border-radius: {radius}px; \
           border: 1px solid rgba(127, 127, 127, 0.35); }} \
         window.zohara-notify .zohara-notify-card.critical {{ border: 2px solid #e5484d; }} \
         window.zohara-notify .zohara-notify-summary {{ font-weight: bold; }} \
         window.zohara-notify .zohara-notify-app {{ opacity: 0.7; }} \
         window.zohara-notify label link {{ color: inherit; text-decoration: underline; }} \
         window.zohara-notify button {{ min-height: 0; min-width: 0; padding: 3px 10px; color: inherit; \
           background: rgba(127, 127, 127, 0.18); border-color: transparent; box-shadow: none; \
           border-radius: {inner}px; }} \
         window.zohara-notify button:hover {{ background: rgba(127, 127, 127, 0.38); }}",
        crate::bar::font_size(i32::from(text))
    )
}

/// Puts what the lock program may show in place, for the mode the settings chose.
fn write_lock_notes(notes: &shell_model::lock_notes::Notes) {
    let text = notes.render(shell_services::control::lock_notifications_mode());
    shell_services::control::write_lock_notes(&text);
}

/// Whether a card says only which program sent it: the screen is locked, the preset hides texts then, and this
/// program was not set to show its own.
fn hides(locked: bool, hide_when_locked: bool, program: Program) -> bool {
    locked && hide_when_locked && !program.lock_screen
}

/// Whether a pop-up is drawn at all: the program has them on, and do not disturb lets it through.
fn pops(program: Program, quiet: bool, presenting: bool, critical: bool) -> bool {
    program.popups && program.comes_through(quiet, presenting, critical)
}

/// Whether the title and the body need more room than a closed card gives them.
fn lengths(n: &Notification, sizes: &Sizes) -> (bool, bool) {
    let room = sizes.width - sizes.icon - sizes.spacing - 2 * i32::from(sizes.padding) - 4;
    let measure = Label::new(None);
    // beside the title stand the time, the gear and the close button
    let title = is_long(&measure, &n.summary, room - 140, sizes.text, 2);
    (title, !n.body.is_empty() && is_long(&measure, &n.body, room, sizes.text, SHORT_LINES))
}

/// The words and the bar of a card on the screen, to be changed where they are.
/// A finger down on a card this long was resting on it, to keep it, and not tapping it.
const FINGER_RESTS: Duration = Duration::from_millis(600);

/// Whether letting go of a card after `down` is a click on it: a mouse button always is, a finger only if it did not rest.
fn is_click(finger: bool, down: Duration) -> bool {
    !finger || down < FINGER_RESTS
}

/// What holds a pop-up's time while it is under the pointer or pressed.
#[derive(Clone, Copy)]
enum Grip {
    Pointer,
    Press,
}

/// Called with the launcher name and the program's name of a card a click brings forward. Returns whether a window of
/// the program was found and brought forward.
pub type ProgramHook = Rc<dyn Fn(&str, &str) -> bool>;

struct Live {
    id: u32,
    title: Label,
    body: Option<Label>,
    bar: Option<ProgressBar>,
    long: (bool, bool),
}

/// What a drawing shows, besides the cards.
#[derive(Debug, Clone, PartialEq)]
struct Rest {
    open: bool,
    locked: bool,
    hide: bool,
    owns: bool,
    left_out: usize,
    away: usize,
    settings_for: Option<u32>,
    expanded: Vec<u32>,
    closed: Vec<String>,
    sizes: Sizes,
}

/// What a drawing shows.
#[derive(Debug, Clone, PartialEq)]
struct Scene {
    /// Each with whether its text is left out.
    cards: Vec<(Notification, bool)>,
    rest: Rest,
}

impl Scene {
    /// Whether `new` can be shown by changing words and progress bars where they are. Widgets drawn anew would lose a
    /// click that is half done, the cursor in a reply and the place in the list, at every step of a progress bar.
    fn changes_in_place(&self, new: &Self) -> bool {
        self.rest == new.rest
            && self.cards.len() == new.cards.len()
            && self.cards.iter().zip(&new.cards).all(|(a, b)| a.1 == b.1 && a.0.changes_in_place(&b.0))
    }
}

/// How one card is drawn.
#[derive(Debug, Clone, Copy, Default)]
struct View {
    /// Only which program sent it.
    hidden: bool,
    /// The screen is locked: no reply box and no settings.
    locked: bool,
    /// Under a heading of its program, which says the name and shows the icon once.
    grouped: bool,
}

/// The icon by that name when the theme has it.
fn icon_or_usual(name: Option<&str>) -> &str {
    let theme = gdk::Display::default().map(|d| gtk4::IconTheme::for_display(&d));
    name.filter(|name| theme.as_ref().is_some_and(|t| t.has_icon(name)))
        .unwrap_or("dialog-information")
}

/// Whether an installed program, by its entry's id and name, is the one a notification says it comes from.
fn is_sender(id: &str, name: &str, entry: &str, app: &str) -> bool {
    let id = id.strip_suffix(".desktop").unwrap_or(id);
    let last = |s: &str| s.rsplit('.').next().unwrap_or(s).to_ascii_lowercase();
    let is = |word: &str| !word.is_empty() && (id.eq_ignore_ascii_case(word) || name.eq_ignore_ascii_case(word));
    is(entry) || is(app) || (!entry.is_empty() && last(id) == last(entry))
}

/// The picture of who sent it: the icon it names when the theme has it, else the installed program's own.
fn sender_picture(n: &Notification, hidden: bool) -> Image {
    let named = n.icon.as_deref().filter(|_| !hidden);
    if !hidden && named.is_none_or(|name| icon_or_usual(Some(name)) != name) {
        let entry = n.desktop_entry.strip_suffix(".desktop").unwrap_or(&n.desktop_entry);
        // only installed entries are read: the sender names no file
        let found = gio::AppInfo::all().into_iter().find_map(|info| {
            let id = info.id()?;
            is_sender(&id, &info.name(), entry, &n.app).then(|| info.icon()).flatten()
        });
        if let Some(icon) = found {
            return Image::from_gicon(&icon);
        }
    }
    Image::from_icon_name(icon_or_usual(named))
}

/// A label that shows its text as it is, wraps, and never makes its card wider.
fn label(text: &str, class: &str, lines: Option<i32>) -> Label {
    let label = Label::new(None);
    label.set_text(text);
    label.add_css_class(class);
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.set_wrap(true);
    label.set_wrap_mode(pango::WrapMode::WordChar);
    label.set_max_width_chars(1);
    if let Some(lines) = lines {
        label.set_lines(lines);
        label.set_ellipsize(pango::EllipsizeMode::End);
    }
    label
}

impl NotificationsUi {
    fn card(self: &Rc<Self>, n: &Notification, sizes: &Sizes, view: View) -> GtkBox {
        let View { hidden, locked, grouped } = view;
        let card = GtkBox::new(Orientation::Horizontal, sizes.spacing);
        card.add_css_class("zohara-notify-card");
        if n.critical {
            card.add_css_class("critical");
        }
        card.set_size_request(sizes.width, -1);

        if !grouped {
            let icon = sender_picture(n, hidden);
            icon.set_pixel_size(sizes.icon);
            icon.set_valign(Align::Start);
            card.append(&icon);
        }

        let column = GtkBox::new(Orientation::Vertical, sizes.spacing / 2);
        column.set_hexpand(true);
        let summary = if hidden { "Notification" } else { &n.summary };
        let expanded = self.expanded.borrow().contains(&n.id);
        let head = GtkBox::new(Orientation::Horizontal, sizes.spacing);
        let title = label(summary, "zohara-notify-summary", (!expanded).then_some(2));
        head.append(&title);
        let mut live = Live { id: n.id, title: title.clone(), body: None, bar: None, long: (false, false) };
        let when = Label::new(Some(&age(n.at, SystemTime::now())));
        when.add_css_class("zohara-notify-app");
        // on the line of the title's first row
        when.set_valign(Align::BaselineFill);
        title.set_valign(Align::BaselineFill);
        head.append(&when);
        self.ages.borrow_mut().push((when, n.at));
        let settable = !hidden && !locked && !n.app.is_empty();
        if settable {
            let gear = Button::from_icon_name("emblem-system-symbolic");
            gear.set_valign(Align::Start);
            gear.set_tooltip_text(Some("Settings for this program"));
            let (ui, id) = (Rc::downgrade(self), n.id);
            gear.connect_clicked(move |_| {
                if let Some(ui) = ui.upgrade() {
                    ui.toggle_settings(id);
                }
            });
            head.append(&gear);
        }
        let close = Button::with_label("✕");
        close.set_valign(Align::Start);
        close.set_tooltip_text(Some("Dismiss"));
        {
            let (center, id) = (Rc::clone(&self.center), n.id);
            close.connect_clicked(move |_| center.dismiss(id));
        }
        head.append(&close);
        column.append(&head);
        if !grouped && !n.app.is_empty() {
            column.append(&label(&n.app, "zohara-notify-app", Some(1)));
        }
        card.append(&column);
        // with the text left out there is nothing to read, open or answer
        if hidden {
            return card;
        }

        let used_link = Rc::new(Cell::new(false));
        live.long = lengths(n, sizes);
        let long = live.long.0 || live.long.1;
        if !n.body.is_empty() {
            let body = label("", "zohara-notify-body", None);
            let collapsed = live.long.1 && !expanded;
            body.set_markup(&markup::markup(&n.runs, collapsed));
            if collapsed {
                body.set_lines(SHORT_LINES);
                body.set_ellipsize(pango::EllipsizeMode::End);
            }
            let (used, ui) = (Rc::clone(&used_link), Rc::downgrade(self));
            body.connect_activate_link(move |_, url| {
                used.set(true);
                open_link(url);
                if let Some(ui) = ui.upgrade() {
                    ui.event("notifications:link");
                }
                // never GTK's own way of opening it
                glib::Propagation::Stop
            });
            column.append(&body);
            live.body = Some(body);
        }

        if let Some(value) = n.value {
            let bar = ProgressBar::new();
            bar.set_fraction(f64::from(value) / 100.0);
            bar.set_tooltip_text(Some(&format!("{value}%")));
            column.append(&bar);
            live.bar = Some(bar);
        }
        self.live.borrow_mut().push(live);
        // never offered on the lock screen
        if let Some(words) = n.reply.as_deref().filter(|_| !locked) {
            column.append(&self.reply_box(n, words, sizes));
        }

        let row = gtk4::FlowBox::new();
        row.set_selection_mode(gtk4::SelectionMode::None);
        row.set_max_children_per_line(4);
        row.set_column_spacing(sizes.spacing.unsigned_abs());
        for (key, name) in &n.actions {
            let pictured = n.action_icons && icon_or_usual(Some(key)) == key;
            let button = if pictured { Button::from_icon_name(key) } else { Button::with_label(name) };
            button.set_tooltip_text(pictured.then_some(name.as_str()));
            if let Some(text) = button.child().and_downcast::<Label>() {
                text.set_ellipsize(pango::EllipsizeMode::End);
                text.set_max_width_chars(14);
            }
            let (center, id, key) = (Rc::clone(&self.center), n.id, key.clone());
            button.connect_clicked(move |_| center.invoke(id, &key));
            row.insert(&button, -1);
        }
        if long {
            let more = Button::with_label(if expanded { "Less" } else { "More" });
            let (ui, id) = (Rc::downgrade(self), n.id);
            more.connect_clicked(move |_| {
                if let Some(ui) = ui.upgrade() {
                    ui.set_expanded(id, !expanded);
                }
            });
            row.insert(&more, -1);
        }
        let snooze = Button::with_label("Snooze");
        snooze.set_tooltip_text(Some("Show again in an hour"));
        {
            let (ui, id) = (Rc::downgrade(self), n.id);
            snooze.connect_clicked(move |_| {
                if let Some(ui) = ui.upgrade() {
                    ui.event(&format!("notifications:snoozed:{id}"));
                    ui.expanded.borrow_mut().remove(&id);
                    ui.center.snooze(id);
                }
            });
        }
        row.insert(&snooze, -1);
        column.append(&row);
        if settable {
            if self.settings_for.get() == Some(n.id) {
                column.append(&self.program_settings(n));
            }
            let right = GestureClick::new();
            right.set_button(3);
            let (ui, id) = (Rc::downgrade(self), n.id);
            right.connect_pressed(move |_, _, _, _| {
                if let Some(ui) = ui.upgrade() {
                    ui.toggle_settings(id);
                }
            });
            card.add_controller(right);
        }

        // a click or tap on the card (not on a link, a button, the reply box or a switch) does what the program offered,
        // and brings its window forward. A press holds the card's time like a pointer over it; the shell's own cards
        // have no program.
        let click = GestureClick::new();
        let (own, entry, app) = (n.sender.is_empty(), n.desktop_entry.clone(), n.app.clone());
        let (id, resident, has_default) = (n.id, n.resident, n.has_default);
        let used = Rc::clone(&used_link);
        let (pressed_ui, released_ui, cancel_ui) =
            (Rc::downgrade(self), Rc::downgrade(self), Rc::downgrade(self));
        let since = Rc::new(Cell::new(Instant::now()));
        let down_since = Rc::clone(&since);
        // a finger "enters" the card under it like a pointer, and nothing ever says that it left: lifting it ends both
        let touched = Rc::new(Cell::new(false));
        let (down_touched, cancel_touched) = (Rc::clone(&touched), Rc::clone(&touched));
        click.connect_pressed(move |gesture, _, _, _| {
            used.set(false);
            let finger = gesture.current_event_device().is_some_and(|d| d.source() == gdk::InputSource::Touchscreen);
            down_touched.set(finger);
            down_since.set(Instant::now());
            if let Some(ui) = pressed_ui.upgrade() {
                ui.rest(id, Grip::Press, true);
            }
        });
        click.connect_cancel(move |_, _| {
            if let Some(ui) = cancel_ui.upgrade() {
                ui.lifted(id, cancel_touched.get());
            }
        });
        let center = Rc::clone(&self.center);
        click.connect_released(move |gesture, _, x, y| {
            if let Some(ui) = released_ui.upgrade() {
                ui.lifted(id, touched.get());
            }
            // a click on a link is the link's alone, and one on the reply box, a setting or a button is theirs
            let picked = gesture
                .widget()
                .and_then(|card| card.pick(x, y, gtk4::PickFlags::DEFAULT));
            let on_own = picked.as_ref().is_some_and(|w| {
                w.ancestor(Entry::static_type()).is_some()
                    || w.ancestor(CheckButton::static_type()).is_some()
                    || w.ancestor(Button::static_type()).is_some()
            });
            let on_link = picked
                .and_downcast::<Label>()
                .is_some_and(|l| l.current_uri().is_some());
            if used_link.replace(false) || on_link || on_own {
                return;
            }
            let finger = gesture.current_event_device().is_some_and(|d| d.source() == gdk::InputSource::Touchscreen);
            if !is_click(finger, since.get().elapsed()) {
                return;
            }
            let forwarded = !own
                && !shell_services::control::locked()
                && released_ui.upgrade().is_some_and(|ui| ui.bring_forward(&entry, &app));
            if has_default {
                center.invoke(id, "default");
            } else if forwarded && !resident {
                center.dismiss(id);
            }
        });
        card.add_controller(click);

        // a pointer over the card keeps its time from running; it runs again, from the start, when it leaves
        let over = EventControllerMotion::new();
        {
            let (enter_ui, leave_ui) = (Rc::downgrade(self), Rc::downgrade(self));
            over.connect_enter(move |_, _, _| {
                if let Some(ui) = enter_ui.upgrade() {
                    ui.rest(id, Grip::Pointer, true);
                }
            });
            over.connect_leave(move |_| {
                if let Some(ui) = leave_ui.upgrade() {
                    ui.rest(id, Grip::Pointer, false);
                }
            });
        }
        card.add_controller(over);
        card
    }

    /// The box for a written answer. It takes the keyboard when the person clicks it.
    fn reply_box(self: &Rc<Self>, n: &Notification, words: &str, sizes: &Sizes) -> GtkBox {
        let (id, sender) = (n.id, n.sender.clone());
        let row = GtkBox::new(Orientation::Horizontal, sizes.spacing);
        let entry = Entry::new();
        entry.set_hexpand(true);
        entry.set_width_chars(1);
        entry.set_max_length(i32::try_from(notifications::clean::REPLY).unwrap_or(500));
        entry.set_placeholder_text(Some(if words.is_empty() { "Reply" } else { words }));
        // what was typed stays through a new drawing
        if let Some(text) = self.drafts.borrow().text(id, &sender) {
            entry.set_text(text);
        }
        if self.drafts.borrow().inside() == Some(id) {
            *self.refocus.borrow_mut() = Some(entry.clone());
        }
        let click = GestureClick::new();
        click.set_propagation_phase(PropagationPhase::Capture);
        let (ui, from) = (Rc::downgrade(self), sender.clone());
        click.connect_pressed(move |gesture, _, _, _| {
            if let Some(ui) = ui.upgrade() {
                let text = gesture.widget().and_downcast::<Entry>().map(|e| e.text().to_string());
                ui.start_typing(id, &from, text.unwrap_or_default());
            }
        });
        entry.add_controller(click);
        let (ui, from) = (Rc::downgrade(self), sender.clone());
        entry.connect_changed(move |entry| {
            if let Some(ui) = ui.upgrade()
                && !ui.drawing.get()
            {
                ui.start_typing(id, &from, entry.text().to_string());
            }
        });
        // the keyboard is elsewhere now: an empty box lets the pop-up's time run again
        let focus = EventControllerFocus::new();
        let ui = Rc::downgrade(self);
        focus.connect_leave(move |_| {
            let Some(ui) = ui.upgrade() else {
                return;
            };
            if !ui.drawing.get() && ui.drafts.borrow().inside() == Some(id) {
                ui.drafts.borrow_mut().leave();
                ui.let_go(id);
            }
        });
        entry.add_controller(focus);
        let escape = EventControllerKey::new();
        let ui = Rc::downgrade(self);
        escape.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape
                && let Some(ui) = ui.upgrade()
            {
                ui.drafts.borrow_mut().forget(id);
                ui.let_go(id);
                ui.give_keyboard_back();
                ui.draw_anew();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        entry.add_controller(escape);
        let send = Button::with_label("Send");
        let (ui, from, typed) = (Rc::downgrade(self), sender.clone(), entry.clone());
        send.connect_clicked(move |_| {
            if let Some(ui) = ui.upgrade() {
                ui.send_reply(id, &from, &typed.text());
            }
        });
        let ui = Rc::downgrade(self);
        entry.connect_activate(move |entry| {
            if let Some(ui) = ui.upgrade() {
                ui.send_reply(id, &sender, &entry.text());
            }
        });
        row.append(&entry);
        row.append(&send);
        self.event(&format!("notifications:reply-box:{id}"));
        row
    }

    /// A pointer over a card, or a press on it, holds its time. The time runs again when neither is on it any more.
    fn rest(self: &Rc<Self>, id: u32, grip: Grip, on: bool) {
        let changed = {
            let mut set = match grip {
                Grip::Pointer => self.pointed.borrow_mut(),
                Grip::Press => self.pressed.borrow_mut(),
            };
            if on { set.insert(id) } else { set.remove(&id) }
        };
        if !changed {
            return;
        }
        if on {
            self.center.hold(id);
        } else if !self.pointed.borrow().contains(&id) && !self.pressed.borrow().contains(&id) {
            self.let_go(id);
        }
    }

    /// A press on a card ended. After a finger's, the pointer is not on the card either.
    fn lifted(self: &Rc<Self>, id: u32, finger: bool) {
        if finger {
            self.rest(id, Grip::Pointer, false);
        }
        self.rest(id, Grip::Press, false);
    }

    /// Brings the window of the program forward, if the shell found one.
    fn bring_forward(&self, entry: &str, app: &str) -> bool {
        let hook = self.on_program.borrow().clone();
        hook.is_some_and(|hook| hook(entry, app))
    }

    fn start_typing(&self, id: u32, sender: &str, text: String) {
        let before = self.drafts.borrow_mut().write(id, sender, text);
        if before != Some(id) {
            if let Some(other) = before {
                self.let_go(other);
            }
            self.center.hold(id);
            self.event(&format!("notifications:typing:{id}"));
        }
    }

    /// Lets a pop-up's time run again, unless it is still held: a reply, its settings, or opened to be read.
    fn let_go(&self, id: u32) {
        let busy = self.drafts.borrow().holds(id)
            || self.settings_for.get() == Some(id)
            || self.expanded.borrow().contains(&id);
        if !busy {
            self.center.release(id);
        }
    }

    /// The pop-ups may have the keyboard only while there is a box to write in, and by a click.
    fn set_keys(&self) {
        let may = self.writes.get() && self.waits.get() == 0;
        self.popups.set_keyboard_mode(if may { KeyboardMode::OnDemand } else { KeyboardMode::None });
    }

    /// Takes the keyboard from the pop-ups, so the window that had it gets it, and lets a click take it again a moment
    /// later. A pop-up that is only now appearing waits too: no compositor hands it the keyboard by itself then.
    fn give_keyboard_back(self: &Rc<Self>) {
        self.waits.set(self.waits.get() + 1);
        self.set_keys();
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(250), move || {
            if let Some(ui) = weak.upgrade() {
                ui.waits.set(ui.waits.get().saturating_sub(1));
                ui.set_keys();
            }
        });
    }

    fn send_reply(self: &Rc<Self>, id: u32, sender: &str, text: &str) {
        // asked again now: the screen may have locked since the box was drawn
        if text.trim().is_empty() || shell_services::control::locked() {
            return;
        }
        self.drafts.borrow_mut().forget(id);
        self.let_go(id);
        self.event(&format!("notifications:replied:{id}"));
        self.give_keyboard_back();
        self.center.reply(id, sender, text);
        self.draw_anew();
    }

    fn toggle_settings(self: &Rc<Self>, id: u32) {
        let open = self.settings_for.get() != Some(id);
        if let Some(other) = self.settings_for.replace(open.then_some(id)) {
            self.let_go(other);
        }
        if open {
            self.center.hold(id);
            self.event(&format!("notifications:settings:{id}"));
        }
        self.queue();
    }

    /// The switches of the program that sent this one. `lock_screen` has none: the lock screen shows no notifications yet, and
    /// a switch that does nothing is a wrong promise. The settings file still has it.
    fn program_settings(self: &Rc<Self>, n: &Notification) -> GtkBox {
        type Field = fn(&mut Program) -> &mut bool;
        let switches: [(&str, Field); 3] = [
            ("Pop-ups", |p| &mut p.popups),
            ("Sound", |p| &mut p.sound),
            ("Priority: comes through do not disturb", |p| &mut p.priority),
        ];
        let column = GtkBox::new(Orientation::Vertical, 0);
        let mut now = self.center.program(&n.app);
        for (name, field) in switches {
            let check = CheckButton::with_label(name);
            check.set_active(*field(&mut now));
            let (ui, app) = (Rc::downgrade(self), n.app.clone());
            check.connect_toggled(move |check| {
                let Some(ui) = ui.upgrade() else {
                    return;
                };
                let mut program = ui.center.program(&app);
                *field(&mut program) = check.is_active();
                if let Err(e) = ui.center.set_program(&app, program) {
                    eprintln!("shell-surface: could not keep the program's settings: {e}");
                    // the switch shows what is kept
                    ui.draw_anew();
                }
            });
            column.append(&check);
        }
        column
    }

    /// A long one opened stays on the screen while it is read.
    fn set_expanded(self: &Rc<Self>, id: u32, open: bool) {
        if open {
            for other in self.expanded.take() {
                self.let_go(other);
            }
            self.expanded.borrow_mut().insert(id);
            self.center.hold(id);
        } else {
            self.expanded.borrow_mut().remove(&id);
            self.let_go(id);
        }
        self.event(&format!("notifications:{}:{id}", if open { "more" } else { "less" }));
        self.queue();
    }
}

/// Whether the list closes: it had the keyboard, has it no longer, and nothing of its own holds it.
fn light_dismiss(had: bool, active: bool, own_popover: bool) -> bool {
    had && !active && !own_popover
}

fn has_open_popover(widget: &gtk4::Widget) -> bool {
    widget.downcast_ref::<gtk4::Popover>().is_some_and(gtk4::prelude::WidgetExt::is_visible)
        || std::iter::successors(widget.first_child(), gtk4::prelude::WidgetExt::next_sibling).any(|c| has_open_popover(&c))
}

fn layer_window(
    app: &Application,
    title: &str,
    keyboard: KeyboardMode,
    blur: bool,
) -> ApplicationWindow {
    let win = ApplicationWindow::builder()
        .application(app)
        .title(title)
        .build();
    win.init_layer_shell();
    win.set_namespace(Some(title));
    win.set_layer(Layer::Overlay);
    // beside the bars, not over them
    win.set_exclusive_zone(0);
    win.set_keyboard_mode(keyboard);
    win.add_css_class("zohara-notify");
    if blur {
        win.connect_map(apply_kwin_blur);
    }
    win
}

fn clear_children(of: &GtkBox) {
    while let Some(child) = of.first_child() {
        of.remove(&child);
    }
}

/// The windows that show what the `Center` holds.
pub struct NotificationsUi {
    center: Rc<Center>,
    popups: ApplicationWindow,
    popup_list: GtkBox,
    panel: ApplicationWindow,
    panel_box: GtkBox,
    css: CssProvider,
    look: std::cell::RefCell<(LookConfig, NotificationSizes, Edge)>,
    open: Cell<bool>,
    /// The list has had the keyboard since it was opened: only then does losing it close the list.
    had_keyboard: Cell<bool>,
    queued: Cell<bool>,
    /// Popups last put on the screen, so each is reported once.
    reported: Cell<u32>,
    on_event: Option<SurfaceEventCallback>,
    /// How many are kept, for the bar's button.
    count: Rc<Cell<usize>>,
    hide_when_locked: Cell<bool>,
    corner: Cell<shell_model::choices::NoticeCorner>,
    /// The screen was locked at the last drawing or look.
    locked: Cell<bool>,
    /// What came in while the screen is locked: the counts the lock program may show (no text).
    lock_notes: Rc<RefCell<shell_model::lock_notes::Notes>>,
    /// Long ones the person opened.
    expanded: RefCell<HashSet<u32>>,
    /// The "5 min ago" labels on the screen and since when each counts.
    ages: RefCell<Vec<(Label, SystemTime)>>,
    /// What is written in the reply boxes, and which one the person is in.
    drafts: RefCell<Drafts>,
    /// A pop-up shown now has a reply box.
    writes: Cell<bool>,
    /// How many times the keyboard is being kept from the pop-ups for a moment.
    waits: Cell<u32>,
    /// What is on the screen, and the parts of it that change in place.
    drawn: RefCell<Option<Scene>>,
    live: RefCell<Vec<Live>>,
    /// The box to put the cursor back into after a drawing.
    refocus: RefCell<Option<Entry>>,
    drawing: Cell<bool>,
    /// The one whose program's settings are open.
    settings_for: Cell<Option<u32>>,
    /// Programs whose group the person closed.
    closed_groups: RefCell<HashSet<String>>,
    /// Do not disturb at the last look.
    quiet: Cell<bool>,
    /// Cards under the pointer, and cards a press is on: each holds its time while it is in either.
    pointed: RefCell<HashSet<u32>>,
    pressed: RefCell<HashSet<u32>>,
    /// Brings the window of a card's program forward.
    on_program: RefCell<Option<ProgramHook>>,
}

impl NotificationsUi {
    pub fn new(
        app: &Application,
        center: Rc<Center>,
        look: &LookConfig,
        sizes: &NotificationSizes,
        bar_edge: Edge,
        on_event: Option<SurfaceEventCallback>,
    ) -> Rc<Self> {
        let popups = layer_window(
            app,
            "zohara-notifications",
            KeyboardMode::None,
            look.glass.blur,
        );
        let popup_list = GtkBox::new(Orientation::Vertical, 0);
        popups.set_child(Some(&popup_list));

        let panel = layer_window(
            app,
            "zohara-notification-list",
            KeyboardMode::OnDemand,
            look.glass.blur,
        );
        let panel_box = GtkBox::new(Orientation::Vertical, 0);
        panel.set_child(Some(&panel_box));

        let css = CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &css,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }

        let ui = Rc::new(Self {
            center: Rc::clone(&center),
            popups,
            popup_list,
            panel: panel.clone(),
            panel_box,
            css,
            look: std::cell::RefCell::new((look.clone(), *sizes, bar_edge)),
            open: Cell::new(false),
            had_keyboard: Cell::new(false),
            queued: Cell::new(false),
            reported: Cell::new(0),
            on_event,
            count: Rc::default(),
            hide_when_locked: Cell::new(true),
            corner: Cell::default(),
            locked: Cell::new(false),
            lock_notes: Rc::default(),
            expanded: RefCell::default(),
            ages: RefCell::default(),
            drafts: RefCell::default(),
            writes: Cell::new(false),
            waits: Cell::new(0),
            drawn: RefCell::default(),
            live: RefCell::default(),
            refocus: RefCell::default(),
            drawing: Cell::new(false),
            settings_for: Cell::new(None),
            closed_groups: RefCell::default(),
            quiet: Cell::new(false),
            pointed: RefCell::default(),
            pressed: RefCell::default(),
            on_program: RefCell::default(),
        });

        // the list closes when the keyboard leaves it: a click elsewhere
        {
            let weak = Rc::downgrade(&ui);
            panel.connect_is_active_notify(move |panel| {
                let Some(ui) = weak.upgrade() else { return };
                if panel.is_active() {
                    ui.had_keyboard.set(true);
                } else if ui.had_keyboard.get() {
                    let weak = weak.clone();
                    // it may be away for a moment as something of the list's own opens
                    glib::timeout_add_local_once(Duration::from_millis(150), move || {
                        let Some(ui) = weak.upgrade() else { return };
                        let holds = has_open_popover(ui.panel.upcast_ref());
                        if light_dismiss(ui.had_keyboard.get(), ui.panel.is_active(), holds) {
                            ui.set_open(false);
                        }
                    });
                }
            });
        }

        let keys = EventControllerKey::new();
        {
            let ui = Rc::downgrade(&ui);
            keys.connect_key_pressed(move |_, key, _, _| {
                if key == gdk::Key::Escape
                    && let Some(ui) = ui.upgrade()
                {
                    ui.set_open(false);
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
        }
        panel.add_controller(keys);

        // a click anywhere on a pop-up may give it the keyboard: outside a reply box it goes straight back
        let click = GestureClick::new();
        click.set_button(0);
        click.set_propagation_phase(PropagationPhase::Capture);
        {
            let ui = Rc::downgrade(&ui);
            click.connect_pressed(move |gesture, _, x, y| {
                // asked of the widget itself: whether the box was left is not always said
                let pressed = gesture.widget().and_then(|list| list.pick(x, y, gtk4::PickFlags::DEFAULT));
                if pressed.is_some_and(|w| w.ancestor(Entry::static_type()).is_some()) {
                    return;
                }
                let ui = ui.clone();
                glib::timeout_add_local_once(Duration::from_millis(250), move || {
                    let Some(ui) = ui.upgrade().filter(|ui| ui.writes.get()) else {
                        return;
                    };
                    let left = ui.drafts.borrow_mut().leave();
                    if let Some(id) = left {
                        ui.let_go(id);
                    }
                    ui.give_keyboard_back();
                });
            });
        }
        ui.popup_list.add_controller(click);

        {
            // a notification from a program while the screen is locked counts for the lock program
            let notes = Rc::clone(&ui.lock_notes);
            center.set_arrived(Rc::new(move |app: &str| {
                if shell_services::control::locked() {
                    let mut notes = notes.borrow_mut();
                    notes.note(app);
                    write_lock_notes(&notes);
                }
            }));
        }
        {
            let weak = Rc::downgrade(&ui);
            center.set_changed(Rc::new(move || {
                if let Some(ui) = weak.upgrade() {
                    ui.count.set(ui.center.with_store(|s| s.len()));
                    ui.queue();
                }
            }));
        }
        ui.redraw();
        ui.watch();
        ui
    }

    /// Once a second: the times move on, and a lock or unlock is drawn.
    fn watch(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_secs(1), move || {
            let Some(ui) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let locked = shell_services::control::locked();
            if ui.locked.replace(locked) != locked {
                // the counts belong to one lock: they start again after the unlock (not at the lock, which may already count)
                if !locked {
                    ui.lock_notes.borrow_mut().clear();
                }
                write_lock_notes(&ui.lock_notes.borrow());
                ui.event(if locked {
                    "notifications:locked"
                } else {
                    "notifications:unlocked"
                });
                ui.queue();
            }
            let quiet = shell_services::system::quiet();
            if ui.quiet.replace(quiet) != quiet {
                ui.event(if quiet { "notifications:quiet:on" } else { "notifications:quiet:off" });
                ui.queue();
            }
            let now = SystemTime::now();
            for (label, at) in ui.ages.borrow().iter() {
                label.set_text(&age(*at, now));
            }
            glib::ControlFlow::Continue
        });
    }

    /// Do not disturb came or went by itself (a share began or ended): the pop-ups are looked at again at once.
    pub fn quiet_changed(self: &Rc<Self>) {
        self.queue();
    }

    /// Where the pop-ups stand; the list of notifications stays beside the bar.
    pub fn set_corner(self: &Rc<Self>, corner: shell_model::choices::NoticeCorner) {
        if self.corner.replace(corner) != corner {
            self.draw_anew();
        }
    }

    pub fn set_hide_when_locked(self: &Rc<Self>, hide: bool) {
        if self.hide_when_locked.replace(hide) != hide {
            self.queue();
        }
    }

    /// Takes a changed preset: look, sizes and where the first bar is.
    pub fn apply(self: &Rc<Self>, look: &LookConfig, sizes: &NotificationSizes, bar_edge: Edge) {
        *self.look.borrow_mut() = (look.clone(), *sizes, bar_edge);
        self.drawn.take();
        self.redraw();
    }

    /// Called when a card is clicked: brings the window of its program forward (see `notifications::window_for`).
    pub fn set_on_program(&self, hook: ProgramHook) {
        *self.on_program.borrow_mut() = Some(hook);
    }

    pub fn count(&self) -> Rc<Cell<usize>> {
        Rc::clone(&self.count)
    }

    pub fn toggle(self: &Rc<Self>) {
        self.set_open(!self.open.get());
    }

    pub fn set_open(self: &Rc<Self>, open: bool) {
        if self.open.replace(open) != open {
            self.had_keyboard.set(false);
            // closed with a box or the settings open: that one is not held on the screen for ever
            if !open {
                // the words stay in the list; the pop-ups' time runs again
                self.drafts.borrow_mut().leave();
                let held = self.drafts.borrow().held();
                for id in held {
                    self.center.release(id);
                }
                if let Some(id) = self.settings_for.take() {
                    self.let_go(id);
                }
            }
            self.event(if open {
                "notifications:opened"
            } else {
                "notifications:closed"
            });
            self.queue();
        }
    }

    fn event(&self, what: &str) {
        if let Some(cb) = &self.on_event {
            cb(what);
        }
    }

    /// Draws every widget again soon, also when what is shown has not changed: a box was emptied.
    fn draw_anew(self: &Rc<Self>) {
        self.drawn.take();
        self.queue();
    }

    /// Draws once a moment later, however many changes came: a flood of them cannot keep the shell drawing. It also keeps a button from being
    /// taken away while its own click is being handled.
    fn queue(self: &Rc<Self>) {
        if self.queued.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(50), move || {
            if let Some(ui) = weak.upgrade() {
                ui.queued.set(false);
                ui.redraw();
            }
        });
    }

    fn redraw(self: &Rc<Self>) {
        let (look, set, edge) = self.look.borrow().clone();
        let screen = gdk::Display::default()
            .and_then(|d| d.monitors().item(0))
            .and_then(|m| m.downcast::<gdk::Monitor>().ok())
            .map(|m| m.geometry());
        let sizes = Sizes::new(&set, look.glass.radius, screen.map(|s| s.width()));

        // the box the person was in; if it is not drawn again the keyboard is given back
        let was_inside = self.drafts.borrow().inside();
        let gone = self.center.with_store(|s| {
            self.drafts.borrow_mut().keep(|id, sender| s.get(id).is_some_and(|n| n.reply.is_some() && n.sender == sender))
        });
        self.center.with_store(|s| {
            self.expanded.borrow_mut().retain(|&id| s.get(id).is_some());
        });
        for id in gone {
            self.let_go(id);
        }
        // asked at the drawing, not remembered: nothing that comes while locked is drawn with its text
        let locked = shell_services::control::locked();
        let open = self.open.get();
        let (popups, left_out) = self.popups_now();
        let cards: Vec<Notification> = if open {
            self.center.with_store(|s| s.groups().iter().flat_map(|g| g.items.iter().map(|&n| n.clone())).collect())
        } else {
            popups.clone()
        };
        let hide = self.hide_when_locked.get();
        let mut expanded: Vec<u32> = self.expanded.borrow().iter().copied().collect();
        expanded.sort_unstable();
        let mut closed: Vec<String> = self.closed_groups.borrow().iter().cloned().collect();
        closed.sort_unstable();
        let scene = Scene {
            cards: cards
                .into_iter()
                .map(|n| {
                    let hidden = hides(locked, hide, self.center.program(&n.app));
                    (n, hidden)
                })
                .collect(),
            rest: Rest {
                open,
                locked,
                hide,
                owns: self.center.owns_name(),
                left_out,
                away: self.center.with_store(|s| s.snoozed()),
                settings_for: self.settings_for.get(),
                expanded,
                closed,
                sizes,
            },
        };
        if self.drawn.borrow().as_ref().is_some_and(|old| old.changes_in_place(&scene)) && self.change_in_place(&scene) {
            *self.drawn.borrow_mut() = Some(scene);
            return;
        }

        self.css.load_from_string(&css(&look, &sizes));
        // in the corner the first bar leaves: bottom right by a bottom bar, else top right
        let bottom = matches!(edge, Edge::Bottom);
        let (left, up_from_bottom) = self.corner.get().sides(bottom);
        for (win, left, bottom) in [(&self.popups, left, up_from_bottom), (&self.panel, false, bottom)] {
            win.set_anchor(LayerEdge::Left, left);
            win.set_anchor(LayerEdge::Right, !left);
            win.set_anchor(LayerEdge::Bottom, bottom);
            win.set_anchor(LayerEdge::Top, !bottom);
            for side in [LayerEdge::Left, LayerEdge::Right, LayerEdge::Bottom, LayerEdge::Top] {
                win.set_margin(side, 8);
            }
        }

        // the old widgets going away is not the person leaving a box
        self.drawing.set(true);
        // a card drawn again takes the pointer and the press with it: their holds are let go first, so none sticks
        let rested: Vec<u32> = self.pointed.take().into_iter().chain(self.pressed.take()).collect();
        for id in rested {
            self.let_go(id);
        }
        clear_children(&self.popup_list);
        clear_children(&self.panel_box);
        self.popup_list.set_spacing(sizes.spacing);
        self.ages.borrow_mut().clear();
        self.live.borrow_mut().clear();
        let view = |n: &Notification| View {
            hidden: hides(locked, hide, self.center.program(&n.app)),
            locked,
            grouped: false,
        };
        for n in &popups {
            self.popup_list.append(&self.card(n, &sizes, view(n)));
        }
        if left_out > 0 {
            let more = Button::with_label(&format!("{left_out} more"));
            more.add_css_class("zohara-notify-card");
            more.set_halign(Align::End);
            let ui = Rc::downgrade(self);
            more.connect_clicked(move |_| {
                if let Some(ui) = ui.upgrade() {
                    ui.set_open(true);
                }
            });
            self.popup_list.append(&more);
            self.event(&format!("notifications:left-out:{left_out}"));
        }
        if let Some(newest) = popups.first()
            && self.reported.replace(newest.id) != newest.id
        {
            self.event(&format!("notifications:popup:{}", newest.id));
            if view(newest).hidden {
                self.event(&format!("notifications:hidden:{}", newest.id));
            }
        }
        self.writes.set(!locked && popups.iter().any(|n| n.reply.is_some()));
        if self.writes.get() && !self.popups.is_visible() {
            self.give_keyboard_back();
        } else {
            self.set_keys();
        }
        // a layer window does not shrink by itself
        self.popups.set_default_size(1, 1);
        self.popups.set_visible(!popups.is_empty());

        if open {
            let room = screen.map_or(600, |s| (s.height() - 160).max(200));
            self.fill_panel(&sizes, room, locked);
        }
        self.panel.set_default_size(1, 1);
        self.panel.set_visible(open);
        match self.refocus.take() {
            Some(entry) if !locked => {
                entry.grab_focus_without_selecting();
                entry.set_position(-1);
            }
            _ => {
                if let Some(id) = was_inside {
                    self.drafts.borrow_mut().leave();
                    self.let_go(id);
                    self.give_keyboard_back();
                }
            }
        }
        // settings that are not on the screen do not hold their pop-up there for ever
        let unseen = self.settings_for.get().filter(|&id| self.live.borrow().iter().all(|l| l.id != id));
        if let Some(id) = unseen {
            self.settings_for.set(None);
            self.let_go(id);
        }
        *self.drawn.borrow_mut() = Some(scene);
        self.drawing.set(false);
    }

    /// The pop-ups to show and how many are only counted.
    fn popups_now(&self) -> (Vec<Notification>, usize) {
        if self.open.get() {
            return (Vec::new(), 0);
        }
        // do not disturb keeps them in the list only, but for critical ones and priority programs
        let quiet = shell_services::system::quiet();
        let presenting = shell_services::system::presenting();
        let wanted = |n: &Notification| pops(self.center.program(&n.app), quiet, presenting, n.critical);
        let busy = self.drafts.borrow().held();
        self.center.with_store(|s| {
            let mut popups: Vec<Notification> = s.popups_where(wanted).cloned().collect();
            let mut left_out = s.left_out_where(wanted);
            // one being answered is not pushed off the screen by newer ones
            for n in busy.iter().filter_map(|&id| s.get(id).filter(|n| n.popup)) {
                if popups.iter().all(|shown| shown.id != n.id) {
                    left_out = left_out.saturating_sub(usize::from(wanted(n)));
                    popups.push(n.clone());
                }
            }
            (popups, left_out)
        })
    }

    /// Changes the words and bars on the screen. False when a text has become too long, or short enough, for its card:
    /// then it is drawn anew.
    fn change_in_place(&self, scene: &Scene) -> bool {
        let live = self.live.borrow();
        let card = |id| scene.cards.iter().find(|c| c.0.id == id).map(|c| &c.0);
        let fits = live.iter().all(|l| card(l.id).is_some_and(|n| lengths(n, &scene.rest.sizes) == l.long));
        if !fits {
            return false;
        }
        let mut changed = false;
        for (l, n) in live.iter().filter_map(|l| Some((l, card(l.id)?))) {
            if l.title.text() != n.summary.as_str() {
                l.title.set_text(&n.summary);
                changed = true;
            }
            if let Some(body) = &l.body {
                let collapsed = l.long.1 && !scene.rest.expanded.contains(&n.id);
                let words = markup::markup(&n.runs, collapsed);
                if body.label() != words.as_str() {
                    body.set_markup(&words);
                    changed = true;
                }
            }
            if let (Some(bar), Some(value)) = (&l.bar, n.value) {
                let fraction = f64::from(value) / 100.0;
                if (bar.fraction() - fraction).abs() > f64::EPSILON {
                    bar.set_fraction(fraction);
                    bar.set_tooltip_text(Some(&format!("{value}%")));
                    changed = true;
                }
            }
        }
        if changed {
            self.popups.set_default_size(1, 1);
            self.panel.set_default_size(1, 1);
            self.event("notifications:updated");
        }
        true
    }

    /// The heading of a program with more than one in the list: its icon and name once, open or close, and clear.
    fn group_head(self: &Rc<Self>, newest: &Notification, count: usize, sizes: &Sizes, hidden: bool) -> GtkBox {
        let head = GtkBox::new(Orientation::Horizontal, sizes.spacing);
        head.add_css_class("zohara-notify-group");
        let icon = sender_picture(newest, hidden);
        icon.set_pixel_size(sizes.icon / 2);
        head.append(&icon);
        let name = if newest.app.is_empty() { "Other" } else { &newest.app };
        head.append(&label(&format!("{name} ({count})"), "zohara-notify-summary", Some(1)));
        let closed = self.closed_groups.borrow().contains(&newest.app);
        let fold = Button::with_label(if closed { "Show" } else { "Hide" });
        let (ui, app) = (Rc::downgrade(self), newest.app.clone());
        fold.connect_clicked(move |_| {
            if let Some(ui) = ui.upgrade() {
                let now_closed = {
                    let mut groups = ui.closed_groups.borrow_mut();
                    // no more names are remembered than there can be groups
                    if groups.len() >= notifications::MOST_KEPT {
                        groups.clear();
                    }
                    let opened = groups.remove(&app);
                    !opened && groups.insert(app.clone())
                };
                ui.event(if now_closed { "notifications:group:closed" } else { "notifications:group:open" });
                ui.queue();
            }
        });
        head.append(&fold);
        let clear = Button::with_label("Clear");
        let (center, app) = (Rc::clone(&self.center), newest.app.clone());
        clear.connect_clicked(move |_| center.clear_app(&app));
        head.append(&clear);
        head
    }

    fn fill_panel(self: &Rc<Self>, sizes: &Sizes, room: i32, locked: bool) {
        let groups: Vec<Vec<Notification>> = self.center.with_store(|s| {
            s.groups().iter().map(|g| g.items.iter().map(|&n| n.clone()).collect()).collect()
        });
        let panel = GtkBox::new(Orientation::Vertical, sizes.spacing);
        panel.add_css_class("zohara-notify-card");

        let head = GtkBox::new(Orientation::Horizontal, sizes.spacing);
        head.append(&label("Notifications", "zohara-notify-summary", Some(1)));
        let clear = Button::with_label("Clear all");
        clear.set_sensitive(!groups.is_empty());
        {
            let center = Rc::clone(&self.center);
            clear.connect_clicked(move |_| center.clear());
        }
        head.append(&clear);
        panel.append(&head);

        if !self.center.owns_name() {
            panel.append(&label(
                "Another program is showing the notifications.",
                "zohara-notify-app",
                None,
            ));
        }
        let list = GtkBox::new(Orientation::Vertical, sizes.spacing);
        if groups.is_empty() {
            list.append(&label("No notifications", "zohara-notify-app", None));
        }
        for items in &groups {
            let Some(newest) = items.first() else {
                continue;
            };
            let hidden = hides(locked, self.hide_when_locked.get(), self.center.program(&newest.app));
            let grouped = items.len() > 1;
            let mut shown = items.len();
            if grouped {
                list.append(&self.group_head(newest, items.len(), sizes, hidden));
                if self.closed_groups.borrow().contains(&newest.app) {
                    shown = 1;
                }
            }
            for n in &items[..shown] {
                list.append(&self.card(n, sizes, View { hidden, locked, grouped }));
            }
            if shown < items.len() {
                list.append(&label(&format!("{} more", items.len() - shown), "zohara-notify-app", None));
            }
        }
        let away = self.center.with_store(|s| s.snoozed());
        if away > 0 {
            list.append(&label(&format!("{away} snoozed"), "zohara-notify-app", None));
        }
        list.set_size_request(sizes.width, -1);
        let scroll = ScrolledWindow::new();
        scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
        scroll.set_propagate_natural_height(true);
        scroll.set_max_content_height(room);
        scroll.set_child(Some(&list));
        panel.append(&scroll);
        self.panel_box.append(&panel);
        // the window is given as little room as it will take, and a scrolling area would take almost none: it is as
        // tall as what it holds, up to the screen's room
        let (_, wanted, _, _) = list.measure(Orientation::Vertical, sizes.width);
        scroll.set_min_content_height(wanted.min(room));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_notification_is_matched_to_the_program_that_sent_it() {
        use super::is_sender;
        assert!(is_sender("claude-desktop.desktop", "Claude", "", "Claude"));
        assert!(is_sender("org.mozilla.firefox.desktop", "Firefox Web Browser", "firefox", ""));
        assert!(is_sender("zohara-settings.desktop", "Settings", "zohara-settings", "x"));
        assert!(!is_sender("claude-desktop.desktop", "Claude", "", ""));
        assert!(!is_sender("org.kde.kate.desktop", "Kate", "", "Claude"));
    }

    use super::*;

    #[test]
    fn the_list_closes_only_after_it_has_had_the_keyboard() {
        assert!(!light_dismiss(false, false, false), "inactive before it was ever active");
        assert!(!light_dismiss(true, true, false));
        assert!(!light_dismiss(true, false, true), "its own menu has the keyboard");
        assert!(light_dismiss(true, false, false));
    }

    #[test]
    fn a_finger_that_rested_on_a_card_did_not_click_it() {
        assert!(super::is_click(true, Duration::from_millis(100)), "a tap");
        assert!(!super::is_click(true, Duration::from_secs(11)), "held to keep it, then lifted");
        assert!(super::is_click(false, Duration::from_secs(11)), "a mouse button is a click however long");
    }

    #[test]
    fn times_read_as_how_long_ago() {
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let after = |s| age(at, at + Duration::from_secs(s));
        assert_eq!(after(59), "now");
        assert_eq!(after(60), "1 min ago");
        assert_eq!(after(5 * 60 + 59), "5 min ago");
        assert_eq!(after(2 * 3600), "2 h ago");
        assert_eq!(after(86_400), "1 day ago");
        assert_eq!(after(3 * 86_400), "3 days ago");
        assert_eq!(age(at, at - Duration::from_secs(600)), "now");
    }

    #[test]
    fn the_lock_hides_text_unless_the_program_is_set_to_show_it() {
        let plain = Program::default();
        let shown = Program { lock_screen: true, ..plain };
        assert!(hides(true, true, plain));
        assert!(!hides(true, true, shown) && !hides(false, true, plain) && !hides(true, false, plain));
    }

    #[test]
    fn a_pop_up_needs_the_program_on_and_to_come_through() {
        let plain = Program::default();
        assert!(pops(plain, false, false, false) && pops(plain, true, false, true));
        assert!(!pops(plain, true, false, false));
        assert!(pops(Program { priority: true, ..plain }, true, false, false));
        assert!(!pops(Program { priority: true, ..plain }, true, true, false), "the screen is shared");
        assert!(!pops(Program { popups: false, ..plain }, false, false, true));
    }

    #[test]
    fn the_markup_written_is_read_by_pango() {
        let runs = markup::body("<b>a <i>b</i></b> &amp; <c> \u{1} \"q\"", 100);
        assert!(pango::parse_markup(&markup::markup(&runs, false), '\0').is_ok());
    }

    #[test]
    fn only_a_progress_bar_is_changed_where_it_is() {
        use notifications::{Request, Store};
        let mut store = Store::default();
        let now = std::time::Instant::now();
        let request = Request { app: "copy", summary: "1 of 9", value: Some(1), timeout: -1, ..Default::default() };
        let (id, _) = store.add(&request, ":1.1", now);
        let rest = Rest {
            open: false,
            locked: false,
            hide: true,
            owns: true,
            left_out: 0,
            away: 0,
            settings_for: None,
            expanded: Vec::new(),
            closed: Vec::new(),
            sizes: Sizes::new(&NotificationSizes::default(), 0, None),
        };
        let old = Scene { cards: vec![(store.get(id).unwrap().clone(), false)], rest: rest.clone() };
        store.add(&Request { replaces: id, value: Some(2), summary: "2 of 9", ..request }, ":1.1", now);
        let mut new = Scene { cards: vec![(store.get(id).unwrap().clone(), false)], rest };
        assert!(old.changes_in_place(&new));
        new.rest.locked = true;
        assert!(!old.changes_in_place(&new));
        new.rest.locked = false;
        new.cards[0].1 = true;
        assert!(!old.changes_in_place(&new), "a text to be left out is drawn anew");
        new.cards.clear();
        assert!(!old.changes_in_place(&new));
    }

    #[test]
    fn unset_sizes_have_defaults_and_the_width_fits_the_screen() {
        let usual = Sizes::new(&NotificationSizes::default(), 0, Some(1280));
        assert_eq!(
            (usual.width, usual.icon, usual.text, usual.radius),
            (360, 40, 13, 12)
        );
        let set = NotificationSizes {
            width: Some(640),
            radius: Some(0),
            ..Default::default()
        };
        let narrow = Sizes::new(&set, 10, Some(480));
        assert_eq!((narrow.width, narrow.radius), (448, 0));
        assert_eq!(Sizes::new(&Default::default(), 10, None).radius, 10);
    }
}
