//! After a screenshot: a card in the corner with the picture small and Copy, Open, Show in folder and Delete, and the same
//! as an entry of the notification list. The card never takes the keyboard (typing goes on in the window in use); by
//! keyboard the buttons are reached in the list (Super+Shift+N), as every notification's are.
//!
//! The card is not over the lock, and the compositor leaves it out of pictures (`screenshot::NAMESPACE`).

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, EventControllerMotion, Label,
    Orientation, Picture, gdk, gdk_pixbuf::Pixbuf, gio, glib, pango,
};
use gtk4_layer_shell::{Edge as LayerEdge, KeyboardMode, Layer, LayerShell};
use notifications::{Center, Request};
use shell_model::preset::{Edge, LookConfig, ThemeMode};
use shell_model::screenshot::{self as model, Report, Written};
use shell_services::shot;

use crate::{SurfaceEventCallback, shot_edit};

const TICK_MS: u32 = 250;

/// The keys and labels of the buttons, on the card and in the list.
const ACTIONS: [(&str, &str); 5] =
    [("copy", "Copy"), ("edit", "Edit"), ("open", "Open"), ("folder", "Show in folder"), ("delete", "Delete")];

/// The small picture's pixels, made off the thread that draws.
struct Small {
    width: i32,
    height: i32,
    stride: i32,
    alpha: bool,
    pixels: Vec<u8>,
}

/// Reads the picture at a small size. `None` for anything that is not the file that was written, of a sensible size.
fn read_small(path: &Path, written: &Written) -> Option<Small> {
    if !shot::unchanged(path, written) {
        return None;
    }
    let (_, width, height) = Pixbuf::file_info(path)?;
    if !model::may_decode(written.size, width, height) {
        return None;
    }
    let small = Pixbuf::from_file_at_scale(path, model::SMALL.0, model::SMALL.1, true).ok()?;
    Some(Small {
        width: small.width(),
        height: small.height(),
        stride: small.rowstride(),
        alpha: small.has_alpha(),
        pixels: small.read_pixel_bytes().to_vec(),
    })
}

fn texture(small: Small) -> gdk::MemoryTexture {
    let format = if small.alpha { gdk::MemoryFormat::R8g8b8a8 } else { gdk::MemoryFormat::R8g8b8 };
    let stride = usize::try_from(small.stride).unwrap_or(0);
    gdk::MemoryTexture::new(small.width, small.height, format, &glib::Bytes::from_owned(small.pixels), stride)
}

fn css(look: &LookConfig) -> String {
    let (r, g, b, fg) = match look.mode {
        ThemeMode::Dark => (28, 30, 40, "#ffffff"),
        ThemeMode::Light => (242, 244, 248, "#111111"),
    };
    format!(
        "window.zohara-shot {{ background: transparent; color: {fg}; }} \
         window.zohara-shot box.zohara-shot-card {{ background-color: rgba({r}, {g}, {b}, 0.97); color: {fg}; \
           border-radius: 12px; padding: 12px; border: 1px solid rgba(127, 127, 127, 0.35); }} \
         window.zohara-shot label.zohara-shot-count {{ background-color: rgba({r}, {g}, {b}, 0.92); color: {fg}; \
           border-radius: 48px; min-width: 96px; min-height: 96px; font-size: 44px; }} \
         window.zohara-shot button {{ min-height: 0; min-width: 0; padding: 4px 8px; color: inherit; \
           background: rgba(127, 127, 127, 0.18); border-color: transparent; box-shadow: none; border-radius: 8px; }} \
         window.zohara-shot button:hover {{ background: rgba(127, 127, 127, 0.38); }}"
    )
}

fn label(text: &str) -> Label {
    let label = Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.set_wrap(true);
    label.set_wrap_mode(pango::WrapMode::WordChar);
    label.set_max_width_chars(36);
    label
}

pub struct ShotCard {
    app: Application,
    win: ApplicationWindow,
    css: CssProvider,
    center: Rc<Center>,
    on_event: Option<SurfaceEventCallback>,
    /// Milliseconds the card still stays.
    left: Cell<u32>,
    resting: Cell<bool>,
    /// Counts the cards: a picture read for an older one is dropped.
    turn: Cell<u64>,
    /// The file the card shows now.
    shown: RefCell<Option<PathBuf>>,
    /// The count before a delayed picture: its window and the running timer.
    count: ApplicationWindow,
    number: Label,
    counting: RefCell<Option<glib::SourceId>>,
}

impl ShotCard {
    pub fn new(app: &Application, look: &LookConfig, bar_edge: Edge, center: Rc<Center>, on_event: Option<SurfaceEventCallback>) -> Rc<Self> {
        let win = ApplicationWindow::builder().application(app).build();
        win.init_layer_shell();
        win.set_namespace(Some(model::NAMESPACE));
        win.set_layer(Layer::Overlay);
        win.set_exclusive_zone(0);
        // an overlay that can have the keyboard is given it when it appears
        win.set_keyboard_mode(KeyboardMode::None);
        win.add_css_class("zohara-shot");
        let css = CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(&display, &css, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
        let count = ApplicationWindow::builder().application(app).build();
        count.init_layer_shell();
        count.set_namespace(Some(model::NAMESPACE));
        count.set_layer(Layer::Overlay);
        count.set_keyboard_mode(KeyboardMode::None);
        count.add_css_class("zohara-shot");
        let number = Label::new(None);
        number.add_css_class("zohara-shot-count");
        count.set_child(Some(&number));
        let this = Rc::new(Self {
            app: app.clone(),
            count,
            number,
            counting: RefCell::default(),
            win,
            css,
            center,
            on_event,
            left: Cell::new(0),
            resting: Cell::new(false),
            turn: Cell::new(0),
            shown: RefCell::new(None),
        });
        this.apply(look, bar_edge);
        let over = EventControllerMotion::new();
        let weak = Rc::downgrade(&this);
        over.connect_enter(move |_, _, _| {
            if let Some(this) = weak.upgrade() {
                this.resting.set(true);
                this.event("shot:resting");
            }
        });
        let weak = Rc::downgrade(&this);
        over.connect_leave(move |_| {
            if let Some(this) = weak.upgrade() {
                this.resting.set(false);
            }
        });
        this.win.add_controller(over);
        let weak = Rc::downgrade(&this);
        glib::timeout_add_local(Duration::from_millis(TICK_MS.into()), move || {
            let Some(this) = weak.upgrade() else { return glib::ControlFlow::Break };
            this.tick();
            glib::ControlFlow::Continue
        });
        this
    }

    /// Takes on the look of the preset, and stands by the bar, on the side the notifications do not use.
    pub fn apply(&self, look: &LookConfig, bar_edge: Edge) {
        self.css.load_from_string(&css(look));
        let top = matches!(bar_edge, Edge::Top);
        self.win.set_anchor(LayerEdge::Left, true);
        self.win.set_anchor(LayerEdge::Top, top);
        self.win.set_anchor(LayerEdge::Bottom, !top);
        for side in [LayerEdge::Left, LayerEdge::Top, LayerEdge::Bottom] {
            self.win.set_margin(side, 8);
        }
    }

    fn event(&self, what: &str) {
        if let Some(cb) = &self.on_event {
            cb(what);
        }
    }

    fn tick(&self) {
        if !self.win.is_visible() {
            return;
        }
        if shell_services::control::locked() {
            self.close();
            return;
        }
        match model::time_left(self.left.get(), TICK_MS, self.resting.get()) {
            Some(left) => self.left.set(left),
            None => self.close(),
        }
    }

    /// Counts the seconds before a delayed picture. The compositor takes it; this only shows the wait, and is not in
    /// the picture.
    pub fn count(self: &Rc<Self>, seconds: u8) {
        self.stop_count();
        self.close();
        if seconds == 0 {
            return;
        }
        let left = Cell::new(seconds);
        self.number.set_text(&seconds.to_string());
        self.count.set_visible(true);
        self.event(&format!("shot:count {seconds}"));
        let weak = Rc::downgrade(self);
        let timer = glib::timeout_add_local(Duration::from_secs(1), move || {
            let Some(this) = weak.upgrade() else { return glib::ControlFlow::Break };
            left.set(left.get().saturating_sub(1));
            if left.get() == 0 || shell_services::control::locked() {
                // gone by itself: not to be removed again
                this.counting.borrow_mut().take();
                this.count.set_visible(false);
                return glib::ControlFlow::Break;
            }
            this.number.set_text(&left.get().to_string());
            this.event(&format!("shot:count {}", left.get()));
            glib::ControlFlow::Continue
        });
        *self.counting.borrow_mut() = Some(timer);
    }

    /// Takes the count off the screen (the lock: the compositor gives the picture up too).
    pub fn stop_count(&self) {
        if let Some(timer) = self.counting.borrow_mut().take() {
            timer.remove();
        }
        self.count.set_visible(false);
    }

    pub fn close(&self) {
        if self.win.is_visible() {
            self.win.set_visible(false);
            self.win.set_child(None::<&gtk4::Widget>);
            self.resting.set(false);
            self.shown.borrow_mut().take();
            self.event("shot:closed");
        }
    }

    /// Acts on what the screenshot script said.
    pub fn tell(self: &Rc<Self>, report: Report) {
        // the count goes on: a picture by key meanwhile does not take back the delayed one
        let locked = shell_services::control::locked();
        let card = model::shows_card(&report, locked, shell_services::system::quiet());
        match &report {
            Report::Saved { path, note, written, .. } => {
                self.event("shot:saved");
                // a note that no card says is said by a popup
                let file = Some((path.as_path(), *written));
                let entry = self.list(file, "Screenshot saved", note, !card && !note.is_empty());
                if card {
                    self.show("Screenshot saved", note, Some((path, *written, entry)));
                }
            }
            Report::Failed(why) => {
                self.event("shot:failed");
                self.list(None, "The screenshot was not saved", why, !card);
                if card {
                    self.show("The screenshot was not saved", why, None);
                }
            }
        }
    }

    /// The entry of the notification list; its id.
    fn list(self: &Rc<Self>, file: Option<(&Path, Written)>, summary: &str, note: &str, popup: bool) -> u32 {
        let path = file.map(|(path, _)| path);
        let name = path.and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let body = [name.as_str(), note].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("\n");
        let actions = match path {
            Some(_) => ACTIONS.iter().flat_map(|(key, text)| [*key, *text]).collect(),
            None => Vec::new(),
        };
        let request = Request { app: "Screenshot", icon: "camera-photo", summary, body: &body, actions, urgency: 1, timeout: -1, ..Default::default() };
        let (weak, file) = (Rc::downgrade(self), file.map(|(path, written)| (path.to_path_buf(), written)));
        self.center.post_own(
            &request,
            popup,
            Rc::new(move |id, key| {
                if let (Some(this), Some((path, written))) = (weak.upgrade(), file.clone()) {
                    this.act(key, path, written, id);
                }
            }),
        )
    }

    /// Does what a button says, off the thread that draws. `entry` is the picture's entry in the list.
    fn act(self: &Rc<Self>, key: &str, path: PathBuf, written: Written, entry: u32) {
        if key == "edit" {
            // the editor reads only this file, and leaves it alone until the person saves over it
            self.event("shot:edit");
            match shot_edit::open(&self.app, path.clone(), written) {
                // the card stands over the editor's own buttons: it goes, and the list keeps the picture
                Ok(()) => {
                    if self.shown.borrow().as_deref() == Some(path.as_path()) {
                        self.close();
                    }
                }
                Err(why) => {
                    self.list(None, why, "", true);
                }
            }
            return;
        }
        let key = key.to_owned();
        let uri = gio::File::for_path(&path).uri().to_string();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let (what, file) = (key.clone(), path.clone());
            // `None`: another file has the picture's name now, or none has, and it is left alone
            let done = gio::spawn_blocking(move || {
                let same = what == "folder" || shot::unchanged(&file, &written);
                same.then(|| match what.as_str() {
                    "copy" => shot::copy(&file),
                    "open" => shot::open(&file),
                    "folder" => shot::show_in_folder(&file, &uri),
                    "delete" => shot::trash(&file),
                    _ => false,
                })
            })
            .await
            .unwrap_or(Some(false));
            let Some(this) = weak.upgrade() else { return };
            let changed = done.is_none();
            let done = done == Some(true);
            this.event(&format!("shot:{key}:{}", if done { "done" } else { "failed" }));
            if !done {
                let why = match key.as_str() {
                    _ if changed => "The file was moved or changed, so nothing was done with it.",
                    "delete" => "It could not be moved to the trash, so the file stays.",
                    "copy" => "The picture could not be put on the clipboard.",
                    _ => "The picture could not be opened.",
                };
                // the card says it if it still shows this picture, else a popup
                if this.shown.borrow().as_deref() == Some(path.as_path()) {
                    this.show(why, "", Some((&path, written, entry)));
                } else {
                    this.list(None, why, "", true);
                }
                return;
            }
            if key == "delete" {
                // the entry goes too: its picture is in the trash
                this.center.dismiss(entry);
                if this.shown.borrow().as_deref() == Some(path.as_path()) {
                    this.close();
                }
            }
        });
    }

    fn button(self: &Rc<Self>, key: &'static str, text: &str, path: &Path, written: Written, entry: u32) -> Button {
        let button = Button::with_label(text);
        // the row fills the card
        button.set_hexpand(true);
        let (weak, path) = (Rc::downgrade(self), path.to_path_buf());
        button.connect_clicked(move |button| {
            if let Some(this) = weak.upgrade() {
                // a second press would find the file gone
                button.set_sensitive(key != "delete");
                this.act(key, path.clone(), written, entry);
            }
        });
        button
    }

    /// Puts the card up, with the picture and its buttons when there is a file (and its entry in the list).
    fn show(self: &Rc<Self>, title: &str, note: &str, file: Option<(&Path, Written, u32)>) {
        let turn = self.turn.get() + 1;
        self.turn.set(turn);
        *self.shown.borrow_mut() = file.map(|(path, ..)| path.to_path_buf());
        let card = GtkBox::new(Orientation::Vertical, 8);
        card.add_css_class("zohara-shot-card");
        card.set_size_request(model::SMALL.0, -1);
        let head = GtkBox::new(Orientation::Horizontal, 8);
        head.append(&label(title));
        let close = Button::with_label("✕");
        close.set_tooltip_text(Some("Close"));
        let weak = Rc::downgrade(self);
        close.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.close();
            }
        });
        head.append(&close);
        card.append(&head);
        if !note.is_empty() {
            card.append(&label(note));
        }
        if let Some((path, written, entry)) = file {
            let picture = Picture::new();
            picture.set_size_request(model::SMALL.0, model::SMALL.1);
            picture.set_content_fit(gtk4::ContentFit::Contain);
            card.append(&picture);
            let row = GtkBox::new(Orientation::Horizontal, 6);
            row.set_homogeneous(false);
            for (key, text) in ACTIONS {
                row.append(&self.button(key, text, path, written, entry));
            }
            card.append(&row);
            let (weak, path) = (Rc::downgrade(self), path.to_path_buf());
            glib::spawn_future_local(async move {
                let small = gio::spawn_blocking(move || read_small(&path, &written)).await.ok().flatten();
                let Some(this) = weak.upgrade() else { return };
                if let (Some(small), true) = (small, this.turn.get() == turn) {
                    picture.set_paintable(Some(&texture(small)));
                    this.event("shot:picture");
                }
            });
        }
        self.win.set_child(Some(&card));
        // a layer window does not shrink by itself
        self.win.set_default_size(1, 1);
        self.left.set(model::SHOWN_MS);
        self.win.set_visible(true);
        self.event("shot:card");
    }
}
