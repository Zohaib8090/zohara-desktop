//! The card of a program's windows, opened when the pointer rests on its taskbar button: a picture and the title of each
//! window, with a cross to close it. A click shows the window; resting on a picture for a moment peeks at that window (the
//! others are seen through, see the compositor's `peek`). Pictures come from `thumbs_bus` and are made again about once a
//! second while the card is open; nothing is asked for while it is closed, and nothing is shown while the screen is locked.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use gtk4::{
    EventControllerMotion, Orientation,
    glib::{self, ControlFlow, SourceId},
    prelude::*,
};
use shell_model::{
    thumbs::{self as model, Listed},
    WindowInfo,
};
use shell_services::media::{self, Buttons};

use crate::{PartContext, icons, task_title, thumbs_bus::ThumbBus};

/// How long the pointer must rest on the button before the card opens, and on a picture before the peek.
const OPEN_AFTER: Duration = Duration::from_millis(350);
/// The icon shown for a window without a picture.
/// How often, and how many times, an opening card looks for its first pictures.
const FIRST_LOOK: std::time::Duration = std::time::Duration::from_millis(100);
const FIRST_LOOKS: u32 = 20;
/// The card waits for its first pictures before it shows, looked for this often and at most so many times: it then opens
/// with the windows in it, not as an empty box. A window that never gives a picture does not keep the card away.
const PICTURE_WAIT: std::time::Duration = std::time::Duration::from_millis(40);
const PICTURE_WAITS: u32 = 15;
const ICON: i32 = 48;

/// One window's row on the card: its picture, and the program's icon for when there is none.
struct Row {
    window: String,
    /// the card, marked when its window is the one in use
    card: gtk4::Box,
    title: gtk4::Label,
    /// the program and title the capture thread pairs the window by
    listed: RefCell<Listed>,
    picture: gtk4::Picture,
    icon: gtk4::Image,
    /// whether the shell's log has been told of this window's first picture
    told: Cell<bool>,
}

#[derive(Default)]
struct Timers {
    open: Option<SourceId>,
    close: Option<SourceId>,
    peek: Option<SourceId>,
    refresh: Option<SourceId>,
}

struct Inner {
    popover: gtk4::Popover,
    list: gtk4::Grid,
    rows: RefCell<Vec<Row>>,
    bus: Rc<ThumbBus>,
    ctx: PartContext,
    app: Rc<RefCell<String>>,
    timers: RefCell<Timers>,
    /// Set by a click on the button: the card stays shut until the pointer leaves it.
    suppressed: Cell<bool>,
    /// Its pictures are asked for and it is not on the screen yet.
    waiting: Cell<bool>,
    /// The window a picture is peeked at, while one is.
    peeking: RefCell<Option<String>>,
    /// Previous, play or pause, next: for a program that plays media.
    media: gtk4::Box,
    media_shown: RefCell<Option<Buttons>>,
    /// An answer about the players is on its way.
    media_asked: Cell<bool>,
}

/// The card of one button. It is kept with the button, and goes before it.
pub struct Card {
    inner: Rc<Inner>,
}

impl Drop for Card {
    /// The card is a child of its button to GTK: it is let go of before the button is.
    fn drop(&mut self) {
        // an open card goes with its button: the peek is let go of and no more pictures are made
        self.inner.close_now();
        self.inner.stop_timers();
        self.inner.popover.unparent();
    }
}

/// Puts a card on a button for the program the button shows (`app`). None when there is no picture source.
pub fn attach(button: &gtk4::Button, app: Rc<RefCell<String>>, ctx: &PartContext) -> Option<Card> {
    let bus = ctx.thumbs.clone()?;
    let list = gtk4::Grid::new();
    list.set_column_spacing(8);
    list.set_row_spacing(8);
    list.add_css_class("zohara-thumbs");
    let popover = gtk4::Popover::new();
    popover.add_css_class("zohara-thumb-popover");
    popover.set_autohide(false);
    popover.set_has_arrow(false);
    popover.set_position(gtk4::PositionType::Top);
    let content = gtk4::Box::new(Orientation::Vertical, 6);
    let media = gtk4::Box::new(Orientation::Horizontal, 6);
    media.add_css_class("zohara-thumb-media");
    media.set_halign(gtk4::Align::Center);
    media.set_visible(false);
    content.append(&list);
    content.append(&media);
    popover.set_child(Some(&content));
    popover.set_parent(button);
    let inner = Rc::new(Inner {
        popover,
        list,
        rows: RefCell::new(Vec::new()),
        bus,
        ctx: ctx.clone(),
        app,
        timers: RefCell::default(),
        suppressed: Cell::new(false),
        waiting: Cell::new(false),
        peeking: RefCell::new(None),
        media,
        media_shown: RefCell::new(None),
        media_asked: Cell::new(false),
    });

    let enter = EventControllerMotion::new();
    let weak = Rc::downgrade(&inner);
    enter.connect_enter(move |_, _, _| {
        if let Some(inner) = weak.upgrade() {
            inner.cancel_close();
            inner.wait_then_open();
        }
    });
    let weak = Rc::downgrade(&inner);
    enter.connect_leave(move |_| {
        if let Some(inner) = weak.upgrade() {
            inner.suppressed.set(false);
            inner.wait_then_close();
        }
    });
    button.add_controller(enter);

    // any press on the button (the list, the right-click menu) puts the card away, so that it never covers them
    let press = gtk4::GestureClick::new();
    press.set_button(0);
    press.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let weak = Rc::downgrade(&inner);
    press.connect_pressed(move |_, _, _, _| {
        if let Some(inner) = weak.upgrade() {
            inner.suppressed.set(true);
            inner.close_now();
        }
    });
    button.add_controller(press);

    let weak = Rc::downgrade(&inner);
    button.connect_clicked(move |_| {
        if let Some(inner) = weak.upgrade() {
            inner.suppressed.set(true);
            inner.close_now();
        }
    });

    // the pointer moving from the button onto the card keeps it open
    let over = EventControllerMotion::new();
    let weak = Rc::downgrade(&inner);
    over.connect_enter(move |_, _, _| {
        if let Some(inner) = weak.upgrade() {
            inner.cancel_close();
        }
    });
    let weak = Rc::downgrade(&inner);
    over.connect_leave(move |_| {
        if let Some(inner) = weak.upgrade() {
            inner.wait_then_close();
        }
    });
    inner.popover.add_controller(over);

    Some(Card { inner })
}

impl Inner {
    /// The windows of this card's program, as the bar lists them now.
    fn windows(&self) -> Vec<WindowInfo> {
        let app = self.app.borrow().clone();
        let Some(windows) = self.ctx.windows.as_ref() else { return Vec::new() };
        windows.borrow().iter().filter(|w| w.app_id.as_ref().is_some_and(|a| a.0 == app)).cloned().collect()
    }

    /// Waits for the pointer to rest, then opens the card (not while the screen is locked, or after a click).
    fn wait_then_open(self: &Rc<Self>) {
        if self.suppressed.get() || self.popover.is_visible() {
            return;
        }
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(OPEN_AFTER, move || {
            if let Some(inner) = weak.upgrade() {
                inner.timers.borrow_mut().open = None;
                inner.open();
            }
        });
        self.replace_timer(|t| &mut t.open, id);
    }

    /// Whether the button has its menu or its list of windows open. The menu takes the pointer away and gives it back, so
    /// the button is "entered" again under it, and a card that opened then would cover it.
    fn other_popover_open(&self) -> bool {
        let Some(button) = self.popover.parent() else { return false };
        std::iter::successors(button.first_child(), WidgetExt::next_sibling)
            .filter_map(|child| child.downcast::<gtk4::Popover>().ok())
            .any(|other| other != self.popover && other.is_visible())
    }

    fn open(self: &Rc<Self>) {
        if shell_services::control::locked() || self.suppressed.get() || self.other_popover_open() {
            return;
        }
        let windows = self.windows();
        if windows.is_empty() {
            return;
        }
        self.rebuild(&windows);
        for (row, w) in self.rows.borrow().iter().zip(&windows) {
            row.title.set_text(&task_title(w));
            *row.listed.borrow_mut() = listed(w);
        }
        for row in self.rows.borrow().iter() {
            row.told.set(false);
        }
        self.bus.watch(windows.iter().map(listed).collect());
        // what was offered at the last opening may be gone
        self.show_media(None);
        // the card names its windows: the button's name tag would lie over it
        self.tag(false);
        self.waiting.set(true);
        let weak = Rc::downgrade(self);
        let mut waits = 0;
        let id = glib::timeout_add_local(PICTURE_WAIT, move || {
            let Some(inner) = weak.upgrade() else { return ControlFlow::Break };
            waits += 1;
            let all = inner.rows.borrow().iter().all(|row| inner.bus.picture(&row.window).is_some());
            if !all && waits < PICTURE_WAITS {
                return ControlFlow::Continue;
            }
            // the slot forgets this source first: it is gone, and must not be removed again
            inner.timers.borrow_mut().open = None;
            inner.show();
            ControlFlow::Break
        });
        self.replace_timer(|t| &mut t.open, id);
    }

    /// Puts the card on the screen, with whatever pictures are in by now.
    fn show(self: &Rc<Self>) {
        self.waiting.set(false);
        if shell_services::control::locked() || self.suppressed.get() || self.other_popover_open() {
            self.tag(true);
            self.bus.stop();
            return;
        }
        self.popover.popup();
        self.log("thumbs:opened");
        self.refresh();
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local(model::REFRESH, move || {
            let Some(inner) = weak.upgrade() else { return ControlFlow::Break };
            if inner.refresh() {
                ControlFlow::Continue
            } else {
                // the slot forgets this source first: it is gone, and must not be removed again
                inner.timers.borrow_mut().refresh = None;
                ControlFlow::Break
            }
        });
        self.replace_timer(|t| &mut t.refresh, id);
        // the first pictures come a moment after they are asked for: they are looked for often until all are in
        let weak = Rc::downgrade(self);
        let mut looks = 0;
        glib::timeout_add_local(FIRST_LOOK, move || {
            let Some(inner) = weak.upgrade() else { return ControlFlow::Break };
            looks += 1;
            // a card closed meanwhile is left alone: the pictures may be being made for another button's card
            if looks > FIRST_LOOKS || !inner.popover.is_visible() || !inner.refresh() {
                return ControlFlow::Break;
            }
            if inner.rows.borrow().iter().all(|row| row.told.get()) { ControlFlow::Break } else { ControlFlow::Continue }
        });
    }

    /// Lets the button's name tag show, or keeps it away.
    fn tag(&self, shown: bool) {
        if let Some(button) = self.popover.parent() {
            button.set_has_tooltip(shown);
        }
    }

    /// Waits for the pointer to be away for a moment, then closes the card.
    fn wait_then_close(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(model::HIDE_AFTER, move || {
            if let Some(inner) = weak.upgrade() {
                inner.timers.borrow_mut().close = None;
                inner.close_now();
            }
        });
        self.replace_timer(|t| &mut t.close, id);
    }

    fn cancel_close(&self) {
        if let Some(id) = self.timers.borrow_mut().close.take() {
            id.remove();
        }
    }

    /// Closes the card: nothing is asked of the compositor for it after this, and a peek is let go.
    fn close_now(&self) {
        self.stop_timers_but_close();
        self.unpeek();
        // left while its pictures were waited for: the card never showed
        if self.waiting.replace(false) {
            self.tag(true);
            self.bus.stop();
        }
        // only the card that is open stops the pictures: the bus may be working for another button's card
        if self.popover.is_visible() {
            self.popover.popdown();
            self.tag(true);
            self.log("thumbs:closed");
            self.bus.stop();
        }
    }

    /// Tells the shell's event log what the card did (the tests read it).
    fn log(&self, line: &str) {
        if let Some(emit) = &self.ctx.on_event {
            emit(line);
        }
    }

    fn stop_timers_but_close(&self) {
        let mut timers = self.timers.borrow_mut();
        for id in [timers.open.take(), timers.peek.take(), timers.refresh.take()].into_iter().flatten() {
            id.remove();
        }
    }

    fn stop_timers(&self) {
        self.stop_timers_but_close();
        self.cancel_close();
    }

    /// Stores a new timer in its slot, after the old one there (if any) is let go.
    fn replace_timer(&self, slot: impl FnOnce(&mut Timers) -> &mut Option<SourceId>, id: SourceId) {
        let mut timers = self.timers.borrow_mut();
        if let Some(old) = slot(&mut timers).replace(id) {
            old.remove();
        }
    }

    /// Makes one row per window, in the bar's order, when the windows changed.
    /// Returns whether the rows were made again (the windows changed).
    fn rebuild(self: &Rc<Self>, windows: &[WindowInfo]) -> bool {
        let same = {
            let rows = self.rows.borrow();
            rows.len() == windows.len() && rows.iter().zip(windows).all(|(r, w)| r.window == w.id.0)
        };
        if same {
            return false;
        }
        // a row under the pointer goes without being left
        self.unpeek();
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        let mut rows = Vec::new();
        for (at, w) in windows.iter().enumerate() {
            let row = gtk4::Box::new(Orientation::Vertical, 4);
            row.add_css_class("zohara-thumb-card");
            let (width, height) = model::fit(0, 0);
            let picture = gtk4::Picture::new();
            picture.set_size_request(width, height);
            picture.set_content_fit(gtk4::ContentFit::Contain);
            let app = w.app_id.as_ref().map_or("", |a| a.0.as_str());
            let icon = icons::image(None, app, ICON);
            let title = gtk4::Label::new(Some(&task_title(w)));
            title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            title.set_width_chars(1);
            title.set_max_width_chars(1);
            title.set_hexpand(true);
            title.set_xalign(0.0);
            let open = gtk4::Button::new();
            open.set_has_frame(false);
            let column = gtk4::Box::new(Orientation::Vertical, 4);
            column.set_size_request(model::MAX_WIDTH * 3 / 4, -1);
            column.set_valign(gtk4::Align::Center);
            column.append(&picture);
            column.append(&icon);
            open.set_child(Some(&column));
            let show = self.ctx.on_window_click.clone();
            let id = w.id.clone();
            let weak = Rc::downgrade(self);
            open.connect_clicked(move |_| {
                if let Some(inner) = weak.upgrade() {
                    inner.close_now();
                }
                if let Some(ref cb) = show {
                    cb(id.clone());
                }
            });
            // resting on the picture peeks at the window; leaving puts the others back
            let motion = EventControllerMotion::new();
            let window = w.id.0.clone();
            let weak = Rc::downgrade(self);
            let peek_window = window.clone();
            motion.connect_enter(move |_, _, _| {
                if let Some(inner) = weak.upgrade() {
                    inner.wait_then_peek(peek_window.clone());
                }
            });
            let weak = Rc::downgrade(self);
            motion.connect_leave(move |_| {
                if let Some(inner) = weak.upgrade() {
                    inner.unpeek();
                }
            });
            open.add_controller(motion);
            let close = gtk4::Button::from_icon_name("window-close-symbolic");
            close.set_tooltip_text(Some("Close"));
            close.add_css_class("zohara-task-close");
            let shut = self.ctx.on_window_close.clone();
            let id = w.id.clone();
            close.connect_clicked(move |_| {
                if let Some(ref cb) = shut {
                    cb(id.clone());
                }
            });
            // the title and the cross above the picture
            let header = gtk4::Box::new(Orientation::Horizontal, 8);
            header.append(&icons::image(None, app, 18));
            header.append(&title);
            header.append(&close);
            open.set_vexpand(true);
            row.append(&header);
            row.append(&open);
            let (column_at, row_at) = (at % model::PER_ROW, at / model::PER_ROW);
            self.list.attach(&row, column_at as i32, row_at as i32, 1, 1);
            rows.push(Row { window, card: row.clone(), title, listed: RefCell::new(listed(w)), picture, icon, told: Cell::new(false) });
        }
        *self.rows.borrow_mut() = rows;
        true
    }

    /// Puts the newest pictures on the rows; a window without one shows the program's icon instead. A window opened or
    /// closed meanwhile is taken up here. False when the card has been closed, the screen is locked or no window is left:
    /// the capture stops then too.
    fn refresh(self: &Rc<Self>) -> bool {
        let windows = self.windows();
        if shell_services::control::locked() || !self.popover.is_visible() || windows.is_empty() {
            self.unpeek();
            self.popover.popdown();
            self.bus.stop();
            return false;
        }
        // a changed title sets the name tag again
        self.tag(false);
        let mut changed = self.rebuild(&windows);
        // a changed title is paired anew, or the window would lose its picture
        for (row, w) in self.rows.borrow().iter().zip(&windows) {
            let now = listed(w);
            if *row.listed.borrow() != now {
                row.title.set_text(&task_title(w));
                *row.listed.borrow_mut() = now;
                changed = true;
            }
        }
        if changed {
            self.bus.watch(windows.iter().map(listed).collect());
        }
        for row in self.rows.borrow().iter() {
            if windows.iter().any(|w| w.id.0 == row.window && w.active) {
                row.card.add_css_class("zohara-thumb-active");
            } else {
                row.card.remove_css_class("zohara-thumb-active");
            }
            match self.bus.picture(&row.window) {
                Some(picture) => {
                    if !row.told.replace(true) {
                        self.log(&format!("thumbs:picture {}", row.window));
                    }
                    let (width, height) = model::fit(picture.width, picture.height);
                    let bytes = glib::Bytes::from(&picture.bgra[..]);
                    let stride = usize::try_from(picture.width).unwrap_or(0) * 4;
                    let texture = gtk4::gdk::MemoryTexture::new(
                        picture.width,
                        picture.height,
                        gtk4::gdk::MemoryFormat::B8g8r8a8Premultiplied,
                        &bytes,
                        stride,
                    );
                    row.picture.set_size_request(width, height);
                    row.picture.set_paintable(Some(&texture));
                    row.picture.set_visible(true);
                    row.icon.set_visible(false);
                }
                None => {
                    row.picture.set_paintable(None::<&gtk4::gdk::Paintable>);
                    row.picture.set_visible(false);
                    row.icon.set_visible(true);
                }
            }
        }
        self.ask_media();
        true
    }

    /// Asks, off the thread that draws, whether a player is this program's; the answer makes the buttons.
    fn ask_media(self: &Rc<Self>) {
        if self.media_asked.replace(true) {
            return;
        }
        let app = self.app.borrow().clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let asked = app.clone();
            let found = gtk4::gio::spawn_blocking(move || media::buttons_for(&asked)).await.ok().flatten();
            let Some(inner) = weak.upgrade() else { return };
            inner.media_asked.set(false);
            // the button may show another program by now
            if inner.popover.is_visible() && *inner.app.borrow() == app {
                inner.show_media(found);
            }
        });
    }

    /// Makes the media row again when what is offered changed (never otherwise: a button under the pointer stays).
    fn show_media(self: &Rc<Self>, buttons: Option<Buttons>) {
        if *self.media_shown.borrow() == buttons {
            return;
        }
        *self.media_shown.borrow_mut() = buttons.clone();
        while let Some(child) = self.media.first_child() {
            self.media.remove(&child);
        }
        self.media.set_visible(buttons.is_some());
        let Some(b) = buttons else { return };
        let play = b.play.map(|what| {
            let icon = if what == media::Control::Pause { "media-playback-pause-symbolic" } else { "media-playback-start-symbolic" };
            (icon, what)
        });
        let offered = [
            b.previous.then_some(("media-skip-backward-symbolic", media::Control::Previous)),
            play,
            b.next.then_some(("media-skip-forward-symbolic", media::Control::Next)),
        ];
        let mut names = Vec::new();
        for (icon, what) in offered.into_iter().flatten() {
            names.push(format!("{what:?}"));
            let button = gtk4::Button::from_icon_name(icon);
            let player = b.player.clone();
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                let player = player.clone();
                let weak = weak.clone();
                glib::spawn_future_local(async move {
                    let _ = gtk4::gio::spawn_blocking(move || media::control(&player, what)).await;
                    if let Some(inner) = weak.upgrade() {
                        inner.ask_media();
                    }
                });
            });
            self.media.append(&button);
        }
        self.log(&format!("thumbs:media {}", names.join(" ")));
    }

    /// Waits for the pointer to rest on a picture, then peeks at its window.
    fn wait_then_peek(self: &Rc<Self>, window: String) {
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(model::PEEK_AFTER, move || {
            let Some(inner) = weak.upgrade() else { return };
            inner.timers.borrow_mut().peek = None;
            if shell_services::control::locked() {
                return;
            }
            if let Some(ident) = inner.bus.identifier(&window) {
                if model::valid_identifier(&ident) {
                    shell_services::control::peek(Some(&ident));
                    *inner.peeking.borrow_mut() = Some(ident);
                    inner.log(&format!("thumbs:peek {window}"));
                }
            }
        });
        self.replace_timer(|t| &mut t.peek, id);
    }

    /// Lets go of a peek, if one is on, and cancels one that has not begun.
    fn unpeek(&self) {
        if let Some(id) = self.timers.borrow_mut().peek.take() {
            id.remove();
        }
        if self.peeking.borrow_mut().take().is_some() {
            shell_services::control::peek(None);
            self.log("thumbs:unpeek");
        }
    }
}

/// The listed form of a window: its id, program and title, as the bar and the capture thread compare them.
fn listed(w: &WindowInfo) -> Listed {
    Listed {
        id: w.id.0.clone(),
        app_id: w.app_id.as_ref().map(|a| a.0.clone()).unwrap_or_default(),
        title: w.title.clone(),
    }
}
