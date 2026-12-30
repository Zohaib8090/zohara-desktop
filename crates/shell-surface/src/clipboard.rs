//! Clipboard history: the last copies, newest first, in a card by the taskbar's corner like quick settings. Choosing
//! one puts it on the clipboard again and closes the card. Nothing is shown while the screen is locked: the compositor
//! does not send the key then, and closes the card when the lock starts.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, ContentFit, CssProvider, EventControllerKey,
    GestureClick, Label, Orientation, Overlay, Picture, PolicyType, PropagationPhase, ScrolledWindow,
    gdk::{self, gdk_pixbuf::Pixbuf},
    gio, glib,
    prelude::*,
};
use shell_model::{
    clipboard::{self, Clip, History},
    preset::{Edge, LookConfig},
};

use crate::{SurfaceEventCallback, clipboard_watch, panel};

const NAME: &str = "clipboard";
/// The tallest and the widest a picture's small copy may be: it fills the card's width, or this height.
const PICTURE_HEIGHT: i32 = 160;
const PICTURE_WIDTH: i32 = 300;
/// Characters a row of text may ask to be wide, so that a long copy does not widen the card.
const ROW_CHARS: i32 = 32;

/// A kept picture's bytes and its small copy, if it could be decoded.
type Small = (Arc<Vec<u8>>, Option<gdk::Texture>);

pub struct ClipboardPanel {
    win: ApplicationWindow,
    card: GtkBox,
    body: GtkBox,
    css: CssProvider,
    on_event: Option<SurfaceEventCallback>,
    history: RefCell<History>,
    /// The row the arrow keys are on.
    selected: Cell<usize>,
    /// The buttons that choose a row, in order, so the arrow keys can move the focus.
    rows: RefCell<Vec<Button>>,
    /// Small copies of the pictures, so that each is decoded once and not at every drawing.
    small: RefCell<Vec<Small>>,
}

impl ClipboardPanel {
    /// Starts reading copies at once, so that the history is there when the card is first opened.
    pub fn new(
        app: &Application,
        look: &LookConfig,
        bar_edge: Edge,
        on_event: Option<SurfaceEventCallback>,
    ) -> Rc<Self> {
        let win = panel::window(app, NAME);
        let backdrop = GtkBox::new(Orientation::Vertical, 0);
        let card = GtkBox::new(Orientation::Vertical, 10);
        card.add_css_class(&format!("zohara-{NAME}-card"));
        card.set_width_request(340);
        card.set_halign(Align::End);
        card.set_hexpand(true);
        card.set_vexpand(true);
        let body = GtkBox::new(Orientation::Vertical, 10);
        card.append(&body);
        backdrop.append(&card);
        win.set_child(Some(&backdrop));

        let this = Rc::new(Self {
            win,
            card,
            body,
            css: panel::provider(),
            on_event,
            history: RefCell::new(History::default()),
            selected: Cell::new(0),
            rows: RefCell::new(Vec::new()),
            small: RefCell::new(Vec::new()),
        });
        this.apply(look, bar_edge);
        this.wire(&backdrop);
        this.listen(clipboard_watch::start());
        this
    }

    /// Takes on the look of the preset, and stands by the bar.
    pub fn apply(&self, look: &LookConfig, bar_edge: Edge) {
        self.css.load_from_string(&panel::css(look, NAME));
        let top = matches!(bar_edge, Edge::Top);
        self.card
            .set_valign(if top { Align::Start } else { Align::End });
        self.card.set_margin_top(8);
        self.card.set_margin_bottom(8);
        self.card.set_margin_end(8);
        self.card.set_margin_start(8);
    }

    /// A click outside the card, or Escape, closes it; the arrow keys, Enter and Delete work on the list.
    fn wire(self: &Rc<Self>, backdrop: &GtkBox) {
        let outside = GestureClick::new();
        {
            let weak = Rc::downgrade(self);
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
        // capture, so that the focused row does not take Enter or the arrows first
        keys.set_propagation_phase(PropagationPhase::Capture);
        {
            let weak = Rc::downgrade(self);
            keys.connect_key_pressed(move |_, key, _, _| {
                let Some(this) = weak.upgrade() else {
                    return glib::Propagation::Proceed;
                };
                let len = this.history.borrow().len();
                match key {
                    gdk::Key::Escape => this.close(),
                    gdk::Key::Up | gdk::Key::Down if len > 0 => {
                        this.select(clipboard::step(
                            this.selected.get(),
                            len,
                            key == gdk::Key::Down,
                        ));
                    }
                    gdk::Key::Return | gdk::Key::KP_Enter if len > 0 => {
                        this.put_back(this.selected.get());
                    }
                    gdk::Key::Delete if len > 0 => this.remove(this.selected.get()),
                    _ => return glib::Propagation::Proceed,
                }
                glib::Propagation::Stop
            });
        }
        self.win.add_controller(keys);
    }

    /// Reads the copies that come in, keeping them, and redraws the card if it is open.
    fn listen(self: &Rc<Self>, copies: std::sync::mpsc::Receiver<Clip>) {
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(100), move || {
            let Some(this) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let mut changed = false;
            while let Ok(clip) = copies.try_recv() {
                changed |= this.history.borrow_mut().push(clip);
            }
            if changed && this.win.is_visible() {
                this.draw();
            }
            glib::ControlFlow::Continue
        });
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
        self.selected.set(0);
        self.win.present();
        self.event("clipboard:opened");
        self.draw();
        if let Some(first) = self.rows.borrow().first() {
            first.grab_focus();
        }
    }

    pub fn close(&self) {
        if !self.win.is_visible() {
            return;
        }
        self.win.set_visible(false);
        self.event("clipboard:closed");
    }

    /// Draws the list again from the history.
    fn draw(self: &Rc<Self>) {
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        let title = Label::new(Some("Clipboard"));
        title.set_xalign(0.0);
        self.body.append(&title);

        let history = self.history.borrow();
        // forget the small copies of pictures that are no longer kept
        self.small
            .borrow_mut()
            .retain(|(bytes, _)| Arc::strong_count(bytes) > 1);
        let mut rows = Vec::new();
        if history.is_empty() {
            let none = Label::new(Some("Nothing copied yet"));
            none.set_xalign(0.0);
            self.body.append(&none);
        }
        let list = GtkBox::new(Orientation::Vertical, 6);
        for (index, clip) in history.iter().enumerate() {
            let (row, choose) = self.row(index, clip);
            list.append(&row);
            rows.push(choose);
        }
        let scroll = ScrolledWindow::new();
        scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
        scroll.set_propagate_natural_height(true);
        scroll.set_max_content_height(480);
        scroll.set_child(Some(&list));
        if !history.is_empty() {
            self.body.append(&scroll);
        }
        drop(history);

        let len = rows.len();
        self.selected
            .set(clipboard::after_remove(self.selected.get(), len));
        for (i, row) in rows.iter().enumerate() {
            if i == self.selected.get() {
                row.add_css_class("on");
            }
        }
        *self.rows.borrow_mut() = rows;

        if len > 0 {
            let clear = Button::with_label("Clear all");
            let weak = Rc::downgrade(self);
            clear.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.history.borrow_mut().clear();
                    this.draw();
                }
            });
            self.body.append(&clear);
        }
    }

    /// One row: the copy itself (a choice) and its remove button. Returns the row and its choice button.
    fn row(self: &Rc<Self>, index: usize, clip: &Clip) -> (GtkBox, Button) {
        let line = GtkBox::new(Orientation::Horizontal, 6);
        let choose = Button::new();
        choose.set_hexpand(true);
        match clip {
            Clip::Text(text) => {
                let label = Label::new(Some(&clipboard::preview(text)));
                label.set_xalign(0.0);
                label.set_single_line_mode(true);
                label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                label.set_max_width_chars(ROW_CHARS);
                choose.set_child(Some(&label));
            }
            Clip::Picture(bytes) => match self.small_copy(bytes) {
                // the small copy is no larger than a row may be, so the picture stands as large as that copy
                Some(texture) => {
                    let picture = Picture::for_paintable(&texture);
                    picture.set_content_fit(ContentFit::Contain);
                    choose.set_child(Some(&picture));
                }
                None => choose.set_child(Some(&Label::new(Some("Picture")))),
            },
        }
        let weak = Rc::downgrade(self);
        choose.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.put_back(index);
            }
        });
        let remove = Button::from_icon_name("window-close-symbolic");
        remove.set_tooltip_text(Some("Remove"));
        let weak = Rc::downgrade(self);
        remove.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.remove(index);
            }
        });
        remove.add_css_class("circular");
        remove.set_valign(Align::Center);
        if matches!(clip, Clip::Picture(_)) {
            // on the picture's corner, so that the picture has the whole width
            remove.set_halign(Align::End);
            remove.set_valign(Align::Start);
            remove.set_margin_top(4);
            remove.set_margin_end(4);
            remove.add_css_class("osd");
            let over = Overlay::new();
            over.set_child(Some(&choose));
            over.add_overlay(&remove);
            over.set_hexpand(true);
            line.append(&over);
        } else {
            line.append(&choose);
            line.append(&remove);
        }
        (line, choose)
    }

    /// The picture scaled down to a row, decoded the first time it is shown.
    fn small_copy(&self, bytes: &Arc<Vec<u8>>) -> Option<gdk::Texture> {
        let mut small = self.small.borrow_mut();
        if let Some((_, texture)) = small.iter().find(|(kept, _)| Arc::ptr_eq(kept, bytes)) {
            return texture.clone();
        }
        let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from(bytes.as_slice()));
        let texture = Pixbuf::from_stream_at_scale(
            &stream,
            PICTURE_WIDTH,
            PICTURE_HEIGHT,
            true,
            gio::Cancellable::NONE,
        )
        .ok()
        .map(|pixbuf| gdk::Texture::for_pixbuf(&pixbuf));
        small.push((Arc::clone(bytes), texture.clone()));
        texture
    }

    /// Moves the arrow keys' row and the focus to it.
    fn select(&self, index: usize) {
        self.selected.set(index);
        for (i, row) in self.rows.borrow().iter().enumerate() {
            if i == index {
                row.add_css_class("on");
                row.grab_focus();
            } else {
                row.remove_css_class("on");
            }
        }
    }

    /// Puts a copy on the clipboard again and closes the card.
    fn put_back(&self, index: usize) {
        let Some(clip) = self.history.borrow().get(index).cloned() else {
            return;
        };
        if let Some(display) = gdk::Display::default() {
            let clipboard = display.clipboard();
            match clip {
                Clip::Text(text) => clipboard.set_text(&text),
                // the bytes as they were copied: encoding them again would make a second, different entry
                Clip::Picture(bytes) => {
                    let png = glib::Bytes::from(bytes.as_slice());
                    let content = gdk::ContentProvider::for_bytes("image/png", &png);
                    if clipboard.set_content(Some(&content)).is_err() {
                        eprintln!("shell-surface: could not put a picture on the clipboard");
                    }
                }
            }
        }
        self.close();
    }

    fn remove(self: &Rc<Self>, index: usize) {
        self.history.borrow_mut().remove(index);
        self.draw();
        if let Some(row) = self.rows.borrow().get(self.selected.get()) {
            row.grab_focus();
        }
    }
}
