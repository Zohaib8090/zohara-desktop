//! The picture editor, opened from a screenshot card's or the list's Edit button: pen, highlighter, arrow, box, text,
//! blur and crop on the picture, with undo and redo, then Copy, Save (over the file, after asking) or Save as a new
//! file beside it, and Close, which asks when there are changes. The marks are drawn on a copy the size of the
//! window while the person works and applied to the full picture only when it is copied or saved. The blur is real
//! pixelation, so nothing can be undone in the saved file. Only the file the editor was opened on is read, and a file
//! that changed since the screenshot is not written over. The window is hidden while the screen is locked.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gdk::prelude::GdkCairoContextExt;
use gtk4::prelude::*;
use gtk4::{
    AlertDialog, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, DrawingArea, Entry, EventControllerKey,
    GestureDrag, Label, Orientation, Popover, ToggleButton, cairo, gdk, gdk_pixbuf::Pixbuf, gio, glib,
};
use shell_model::markup::{self as mk, Mark, Markup, Point, Rect, Tool};
use shell_model::screenshot::{self as model, Written};
use shell_services::shot;

/// The longest side of the copy drawn in the window. Marks are kept at full size and drawn scaled.
const PREVIEW_SIDE: i32 = 1000;
/// Room on the screen for the window's title, tools and buttons, and the bar.
const AROUND: (i32, i32) = (40, 200);

const TOOLS: [(Tool, &str); 7] = [
    (Tool::Pen, "Pen"),
    (Tool::Highlighter, "Highlight"),
    (Tool::Arrow, "Arrow"),
    (Tool::Box, "Box"),
    (Tool::Text, "Text"),
    (Tool::Blur, "Blur"),
    (Tool::Crop, "Crop"),
];
const COLOUR_NAMES: [&str; 6] = ["Red", "Blue", "Green", "Yellow", "Black", "White"];
const SIZE_NAMES: [(&str, &str); 3] = [("S", "Thin"), ("M", "Medium"), ("L", "Thick")];

fn css() -> String {
    let mut rules = String::from("window.zohara-edit button.zohara-tool:checked { background: rgba(127, 127, 127, 0.45); }");
    rules.push_str(" window.zohara-edit button.zohara-colour:checked { outline: 3px solid rgba(127, 127, 127, 0.9); outline-offset: 1px; }");
    for (i, c) in mk::COLOURS.iter().enumerate() {
        let (r, g, b) = ((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8);
        rules.push_str(&format!(
            " button.zohara-colour-{i} {{ background: rgb({r}, {g}, {b}); min-width: 18px; min-height: 18px; border-radius: 9px; }}"
        ));
    }
    rules
}

fn width_of(index: u8) -> f64 {
    mk::WIDTHS[usize::from(index).min(mk::WIDTHS.len() - 1)]
}

fn colour_of(index: u8) -> [f64; 3] {
    mk::COLOURS[usize::from(index).min(mk::COLOURS.len() - 1)]
}

/// A copy of the picture at `width` by `height`, drawn scaled. `None` when the copy cannot be made.
fn scaled_copy(pixbuf: &Pixbuf, width: i32, height: i32) -> Option<cairo::ImageSurface> {
    let source_w = f64::from(pixbuf.width().max(1));
    let source_h = f64::from(pixbuf.height().max(1));
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).ok()?;
    {
        let cr = cairo::Context::new(&surface).ok()?;
        cr.scale(f64::from(width) / source_w, f64::from(height) / source_h);
        cr.set_source_pixbuf(pixbuf, 0.0, 0.0);
        cr.paint().ok()?;
    }
    surface.flush();
    Some(surface)
}

fn scaled(point: Point, by: f64) -> Point {
    (point.0 * by, point.1 * by)
}

/// Pixelates a rectangle of the picture itself, so the pixels are gone from the file.
fn blur(target: &mut cairo::ImageSurface, rect: Rect, block: i32) {
    target.flush();
    let (width, height) = (target.width(), target.height());
    let stride = usize::try_from(target.stride()).unwrap_or(0);
    if let Ok(mut data) = target.data() {
        mk::pixelate(&mut data, stride, width, height, rect, block);
    }
    target.mark_dirty();
}

/// Draws the marks in order on `target`, which is the picture scaled by `scale`. Blur is applied to what is under it
/// at that point, so a mark drawn after a blur is on top of it.
fn draw(target: &mut cairo::ImageSurface, scale: f64, block: i32, marks: &[Mark]) {
    let (width, height) = (target.width(), target.height());
    for mark in marks {
        match mark {
            Mark::Blur { a, b } => {
                let rect = mk::rect_of(scaled(*a, scale), scaled(*b, scale), width, height);
                blur(target, rect, block);
            }
            Mark::Crop { .. } => {}
            other => {
                let Ok(cr) = cairo::Context::new(&*target) else { return };
                cr.scale(scale, scale);
                paint(&cr, other);
            }
        }
    }
    target.flush();
}

/// One mark that is not a blur or a crop, in picture pixels (the context is already scaled).
fn paint(cr: &cairo::Context, mark: &Mark) {
    cr.set_line_cap(cairo::LineCap::Round);
    cr.set_line_join(cairo::LineJoin::Round);
    match mark {
        Mark::Pen { colour, width, points } => stroke(cr, *colour, 1.0, width_of(*width), points),
        Mark::Highlighter { colour, width, points } => stroke(cr, *colour, 0.35, width_of(*width) * 3.0, points),
        Mark::Arrow { colour, width, from, to } => {
            let line = width_of(*width);
            let [left, right] = mk::arrow_head(*from, *to, line * 4.0);
            stroke(cr, *colour, 1.0, line, &[*from, *to]);
            stroke(cr, *colour, 1.0, line, &[left, *to, right]);
        }
        Mark::Box { colour, width, a, b } => {
            let (x, y) = (a.0.min(b.0), a.1.min(b.1));
            set_colour(cr, *colour, 1.0);
            cr.set_line_width(width_of(*width));
            cr.rectangle(x, y, (a.0 - b.0).abs(), (a.1 - b.1).abs());
            let _ = cr.stroke();
        }
        Mark::Text { colour, at, text } => {
            set_colour(cr, *colour, 1.0);
            cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
            cr.set_font_size(24.0);
            cr.move_to(at.0, at.1);
            let _ = cr.show_text(text);
        }
        Mark::Blur { .. } | Mark::Crop { .. } => {}
    }
}

fn set_colour(cr: &cairo::Context, colour: u8, alpha: f64) {
    let c = colour_of(colour);
    cr.set_source_rgba(c[0], c[1], c[2], alpha);
}

fn stroke(cr: &cairo::Context, colour: u8, alpha: f64, width: f64, points: &[Point]) {
    let Some((first, rest)) = points.split_first() else { return };
    set_colour(cr, colour, alpha);
    cr.set_line_width(width);
    cr.move_to(first.0, first.1);
    for point in rest {
        cr.line_to(point.0, point.1);
    }
    let _ = cr.stroke();
}

/// The largest the picture is drawn: the usual side, less where the first screen is small.
fn room() -> (i32, i32) {
    let screen = gdk::Display::default()
        .and_then(|d| d.monitors().item(0))
        .and_then(|m| m.downcast::<gdk::Monitor>().ok())
        .map(|m| m.geometry());
    let most = |side: i32, around: i32| (side - around).clamp(200, PREVIEW_SIDE);
    screen.map_or((PREVIEW_SIDE, PREVIEW_SIDE), |g| (most(g.width(), AROUND.0), most(g.height(), AROUND.1)))
}

pub struct Editor {
    win: ApplicationWindow,
    area: DrawingArea,
    popover: Popover,
    entry: Entry,
    undo: Button,
    redo: Button,
    status: Label,
    path: PathBuf,
    written: Cell<Written>,
    pixbuf: Pixbuf,
    width: i32,
    height: i32,
    scale: f64,
    /// The copy drawn in the window, the size of the window's picture.
    base: cairo::ImageSurface,
    markup: RefCell<Markup>,
    /// The marks as they were when last saved (or opened): the picture has changes when they differ.
    saved: RefCell<Markup>,
    tool: Cell<Tool>,
    colour: Cell<u8>,
    size: Cell<u8>,
    /// Set while a press has a mark of its own to drag (none for text, or when the picture is full of marks).
    drawing: Cell<bool>,
    text_at: Cell<Point>,
    /// Set once the person has chosen to close without saving.
    allowed: Cell<bool>,
    /// Set while the window is hidden for the lock.
    hidden: Cell<bool>,
}

/// Opens the editor on `path`. `Err` says why it did not open, for the card to say.
pub fn open(app: &Application, path: PathBuf, written: Written) -> Result<(), &'static str> {
    if shell_services::control::locked() {
        return Err("The screen is locked, so the picture is not opened.");
    }
    if !shot::unchanged(&path, &written) {
        return Err("The file was moved or changed, so nothing was done with it.");
    }
    let (_, width, height) = Pixbuf::file_info(&path).ok_or("The picture could not be read.")?;
    if !model::may_decode(written.size, width, height) {
        return Err("The picture is too large to edit.");
    }
    let pixbuf = Pixbuf::from_file(&path).map_err(|_| "The picture could not be read.")?;
    let (width, height) = (pixbuf.width(), pixbuf.height());
    let (most_w, most_h) = room();
    let (pw, ph, scale) = mk::fit(width, height, most_w, most_h);
    let base = scaled_copy(&pixbuf, pw.max(1), ph.max(1)).ok_or("The picture could not be drawn.")?;

    let win = ApplicationWindow::builder().application(app).title("Edit screenshot").build();
    win.add_css_class("zohara-edit");
    let provider = CssProvider::new();
    provider.load_from_string(&css());
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(&display, &provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }

    let root = GtkBox::new(Orientation::Vertical, 6);
    root.set_margin_start(8);
    root.set_margin_end(8);
    root.set_margin_top(8);
    root.set_margin_bottom(8);

    let tools = GtkBox::new(Orientation::Horizontal, 4);
    let mut first: Option<ToggleButton> = None;
    let mut tool_buttons = Vec::new();
    for (tool, text) in TOOLS {
        let button = ToggleButton::with_label(text);
        button.add_css_class("zohara-tool");
        if let Some(group) = first.as_ref() {
            button.set_group(Some(group));
        } else {
            button.set_active(true);
            first = Some(button.clone());
        }
        tools.append(&button);
        tool_buttons.push((tool, button));
    }
    let sep = Label::new(Some("  "));
    tools.append(&sep);
    let mut colour_buttons = Vec::new();
    let mut colour_group: Option<ToggleButton> = None;
    for (i, name) in COLOUR_NAMES.iter().enumerate() {
        let button = ToggleButton::new();
        button.add_css_class("zohara-colour");
        button.add_css_class(&format!("zohara-colour-{i}"));
        button.set_tooltip_text(Some(name));
        if let Some(group) = colour_group.as_ref() {
            button.set_group(Some(group));
        } else {
            button.set_active(true);
            colour_group = Some(button.clone());
        }
        tools.append(&button);
        colour_buttons.push(button);
    }
    let mut size_buttons = Vec::new();
    let mut size_group: Option<ToggleButton> = None;
    for (text, tip) in SIZE_NAMES {
        let button = ToggleButton::with_label(text);
        button.set_tooltip_text(Some(tip));
        if let Some(group) = size_group.as_ref() {
            button.set_group(Some(group));
        } else {
            size_group = Some(button.clone());
        }
        tools.append(&button);
        size_buttons.push(button);
    }
    if let Some(button) = size_buttons.get(1) {
        button.set_active(true);
    }
    let undo = Button::with_label("Undo");
    let redo = Button::with_label("Redo");
    tools.append(&undo);
    tools.append(&redo);

    let area = DrawingArea::new();
    area.set_content_width(base.width());
    area.set_content_height(base.height());
    area.set_halign(gtk4::Align::Center);

    let actions = GtkBox::new(Orientation::Horizontal, 6);
    let copy = Button::with_label("Copy");
    let save = Button::with_label("Save");
    let save_as = Button::with_label("Save as new file");
    let close = Button::with_label("Close");
    let status = Label::new(None);
    status.set_hexpand(true);
    status.set_xalign(0.0);
    // a long file name is cut with dots, so the window does not grow
    status.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    status.set_max_width_chars(40);
    for button in [&copy, &save, &save_as, &close] {
        actions.append(button);
    }
    actions.append(&status);

    let entry = Entry::new();
    entry.set_placeholder_text(Some("Text, then Enter"));
    entry.set_max_length(i32::try_from(mk::MOST_TEXT).unwrap_or(200));
    let popover = Popover::new();
    popover.set_child(Some(&entry));
    popover.set_parent(&area);
    popover.set_autohide(true);

    root.append(&tools);
    root.append(&area);
    root.append(&actions);
    win.set_child(Some(&root));

    let this = Rc::new(Editor {
        win: win.clone(),
        area: area.clone(),
        popover: popover.clone(),
        entry: entry.clone(),
        undo: undo.clone(),
        redo: redo.clone(),
        status: status.clone(),
        path,
        written: Cell::new(written),
        pixbuf,
        width,
        height,
        scale,
        base,
        markup: RefCell::default(),
        saved: RefCell::default(),
        tool: Cell::new(Tool::Pen),
        colour: Cell::new(0),
        size: Cell::new(1),
        drawing: Cell::new(false),
        text_at: Cell::new((0.0, 0.0)),
        allowed: Cell::new(false),
        hidden: Cell::new(false),
    });
    let weak = Rc::downgrade(&this);

    // tools, colours and sizes
    for (tool, button) in tool_buttons {
        let weak = weak.clone();
        button.connect_toggled(move |b| {
            if let (true, Some(this)) = (b.is_active(), weak.upgrade()) {
                this.tool.set(tool);
            }
        });
    }
    for (i, button) in colour_buttons.iter().enumerate() {
        let weak = weak.clone();
        button.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.colour.set(u8::try_from(i).unwrap_or(0));
            }
        });
    }
    for (i, button) in size_buttons.iter().enumerate() {
        let weak = weak.clone();
        button.connect_toggled(move |b| {
            if let (true, Some(this)) = (b.is_active(), weak.upgrade()) {
                this.size.set(u8::try_from(i).unwrap_or(1));
            }
        });
    }

    // drawing: a press starts the mark, a drag moves it, the release ends it
    let weak_draw = weak.clone();
    area.set_draw_func(move |_, cr, _, _| {
        if let Some(this) = weak_draw.upgrade() {
            this.paint_window(cr);
        }
    });
    let drag = GestureDrag::new();
    let weak_begin = weak.clone();
    drag.connect_drag_begin(move |_, x, y| {
        if let Some(this) = weak_begin.upgrade() {
            this.begin(this.point(x, y));
        }
    });
    let weak_update = weak.clone();
    drag.connect_drag_update(move |g, dx, dy| {
        let Some(this) = weak_update.upgrade() else { return };
        if let Some((x, y)) = g.start_point() {
            this.update(this.point(x + dx, y + dy));
        }
    });
    let weak_end = weak.clone();
    drag.connect_drag_end(move |g, dx, dy| {
        let Some(this) = weak_end.upgrade() else { return };
        if let Some((x, y)) = g.start_point() {
            this.end(this.point(x + dx, y + dy), dx.hypot(dy) > 2.0);
        }
    });
    area.add_controller(drag);

    // the text box
    let weak_text = weak.clone();
    entry.connect_activate(move |_| {
        if let Some(this) = weak_text.upgrade() {
            this.add_text();
        }
    });

    // buttons
    let weak_undo = weak.clone();
    undo.connect_clicked(move |_| {
        if let Some(this) = weak_undo.upgrade() {
            this.markup.borrow_mut().undo();
            this.changed();
        }
    });
    let weak_redo = weak.clone();
    redo.connect_clicked(move |_| {
        if let Some(this) = weak_redo.upgrade() {
            this.markup.borrow_mut().redo();
            this.changed();
        }
    });
    let weak_copy = weak.clone();
    copy.connect_clicked(move |_| {
        if let Some(this) = weak_copy.upgrade() {
            this.copy();
        }
    });
    let weak_save = weak.clone();
    save.connect_clicked(move |_| {
        if let Some(this) = weak_save.upgrade() {
            this.save_over();
        }
    });
    let weak_save_as = weak.clone();
    save_as.connect_clicked(move |_| {
        if let Some(this) = weak_save_as.upgrade() {
            this.save_as();
        }
    });
    let weak_close = weak.clone();
    close.connect_clicked(move |_| {
        if let Some(this) = weak_close.upgrade() {
            this.win.close();
        }
    });

    // keys: Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z, Ctrl+S; not while the text box has the keys
    let keys = EventControllerKey::new();
    let weak_keys = weak.clone();
    keys.connect_key_pressed(move |_, key, _, state| {
        let Some(this) = weak_keys.upgrade() else { return glib::Propagation::Proceed };
        if !state.contains(gdk::ModifierType::CONTROL_MASK) || this.popover.is_visible() {
            return glib::Propagation::Proceed;
        }
        let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
        match key.to_lower() {
            gdk::Key::z if shift => this.redo_mark(),
            gdk::Key::z => this.undo_mark(),
            gdk::Key::y => this.redo_mark(),
            gdk::Key::s => this.save_over(),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    });
    win.add_controller(keys);

    // closing with changes asks first
    let weak_close_request = weak.clone();
    win.connect_close_request(move |_| {
        let Some(this) = weak_close_request.upgrade() else { return glib::Propagation::Proceed };
        if this.allowed.get() || !this.has_changes() {
            return glib::Propagation::Proceed;
        }
        glib::spawn_future_local(async move {
            let dialog = AlertDialog::builder()
                .message("Close the picture without saving?")
                .detail("The changes made in the editor are lost.")
                .buttons(["Keep editing", "Discard"])
                .cancel_button(0)
                .default_button(0)
                .build();
            if dialog.choose_future(Some(&this.win)).await == Ok(1) {
                this.allowed.set(true);
                this.win.close();
            }
        });
        glib::Propagation::Stop
    });

    // the window goes away with the lock and comes back after it; the timer ends with the window
    let closed = Rc::new(Cell::new(false));
    let closed_flag = closed.clone();
    let text_box = popover.clone();
    win.connect_destroy(move |_| {
        closed_flag.set(true);
        text_box.unparent();
    });
    let keep = this.clone();
    glib::timeout_add_local(Duration::from_millis(250), move || {
        if closed.get() {
            return glib::ControlFlow::Break;
        }
        let locked = shell_services::control::locked();
        if locked && keep.win.is_visible() {
            keep.hidden.set(true);
            keep.win.set_visible(false);
        } else if !locked && keep.hidden.replace(false) {
            keep.win.set_visible(true);
        }
        glib::ControlFlow::Continue
    });

    // nothing to take back yet
    this.changed();
    win.present();
    Ok(())
}

impl Editor {
    /// A point of the window in picture pixels.
    fn point(&self, x: f64, y: f64) -> Point {
        (x / self.scale, y / self.scale)
    }

    fn has_changes(&self) -> bool {
        *self.markup.borrow() != *self.saved.borrow()
    }

    fn begin(&self, p: Point) {
        self.drawing.set(false);
        let (colour, size) = (self.colour.get(), self.size.get());
        let mark = match self.tool.get() {
            Tool::Pen => Mark::Pen { colour, width: size, points: vec![p] },
            Tool::Highlighter => Mark::Highlighter { colour, width: size, points: vec![p] },
            Tool::Arrow => Mark::Arrow { colour, width: size, from: p, to: p },
            Tool::Box => Mark::Box { colour, width: size, a: p, b: p },
            Tool::Blur => Mark::Blur { a: p, b: p },
            Tool::Crop => Mark::Crop { a: p, b: p },
            // a text mark is made when the text is typed
            Tool::Text => return,
        };
        self.drawing.set(self.markup.borrow_mut().push(mark));
        self.changed();
    }

    fn update(&self, p: Point) {
        if !self.drawing.get() {
            return;
        }
        let mut markup = self.markup.borrow_mut();
        match self.tool.get() {
            Tool::Pen | Tool::Highlighter => {
                markup.extend(p);
            }
            Tool::Text => {}
            _ => {
                markup.drag_last(p);
            }
        }
        drop(markup);
        self.area.queue_draw();
    }

    fn end(&self, p: Point, moved: bool) {
        if self.tool.get() == Tool::Text && !moved {
            // a click puts the text box where it was made
            self.text_at.set(p);
            let at = gdk::Rectangle::new((p.0 * self.scale) as i32, (p.1 * self.scale) as i32, 1, 1);
            self.popover.set_pointing_to(Some(&at));
            self.entry.set_text("");
            self.popover.popup();
            self.entry.grab_focus();
        } else {
            if self.drawing.replace(false) {
                self.markup.borrow_mut().drop_empty();
            }
            self.changed();
        }
    }

    fn add_text(&self) {
        let text = shell_model::markup::tidy_text(&self.entry.text());
        self.popover.popdown();
        if text.is_empty() {
            return;
        }
        let mark = Mark::Text { colour: self.colour.get(), at: self.text_at.get(), text };
        self.markup.borrow_mut().push(mark);
        self.changed();
    }

    fn undo_mark(&self) {
        self.markup.borrow_mut().undo();
        self.changed();
    }

    fn redo_mark(&self) {
        self.markup.borrow_mut().redo();
        self.changed();
    }

    /// After a change: the window is drawn again, the undo and redo buttons and the title follow.
    fn changed(&self) {
        self.undo.set_sensitive(self.markup.borrow().can_undo());
        self.redo.set_sensitive(self.markup.borrow().can_redo());
        self.refresh_title();
        self.area.queue_draw();
    }

    fn refresh_title(&self) {
        let name = self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mark = if self.has_changes() { " *" } else { "" };
        self.win.set_title(Some(&format!("Edit screenshot: {name}{mark}")));
    }

    fn say(&self, text: &str) {
        self.status.set_text(text);
    }

    /// The window's picture: the copy with the marks drawn on it, the blur included, and the crop taken off.
    fn paint_window(&self, cr: &cairo::Context) {
        let Ok(mut shown) = cairo::ImageSurface::create(cairo::Format::ARgb32, self.base.width(), self.base.height()) else {
            return;
        };
        if let Ok(copy) = cairo::Context::new(&shown) {
            let _ = copy.set_source_surface(&self.base, 0.0, 0.0);
            let _ = copy.paint();
        }
        let block = (f64::from(mk::block_for(self.width, self.height)) * self.scale).round().max(1.0) as i32;
        draw(&mut shown, self.scale, block, self.markup.borrow().marks());
        let _ = cr.set_source_surface(&shown, 0.0, 0.0);
        let _ = cr.paint();
        // what the crop leaves out is darkened while the crop is chosen
        if let Some(rect) = self.markup.borrow().crop(self.width, self.height) {
            let (x, y) = (f64::from(rect.x) * self.scale, f64::from(rect.y) * self.scale);
            let (w, h) = (f64::from(rect.w) * self.scale, f64::from(rect.h) * self.scale);
            cr.set_fill_rule(cairo::FillRule::EvenOdd);
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.5);
            cr.rectangle(0.0, 0.0, f64::from(self.base.width()), f64::from(self.base.height()));
            cr.rectangle(x, y, w, h);
            let _ = cr.fill();
        }
    }

    /// The full picture with every mark applied at full size, and cropped. `None` when it cannot be made.
    // the copy is opaque, so its pixels need no change of format (the replacement wants a texture)
    #[allow(deprecated)]
    fn full_picture(&self) -> Option<Pixbuf> {
        let mut full = scaled_copy(&self.pixbuf, self.width, self.height)?;
        let markup = self.markup.borrow();
        draw(&mut full, 1.0, mk::block_for(self.width, self.height), markup.marks());
        let rect = markup.crop(self.width, self.height).unwrap_or(Rect { x: 0, y: 0, w: self.width, h: self.height });
        let cropped = cairo::ImageSurface::create(cairo::Format::ARgb32, rect.w, rect.h).ok()?;
        {
            let cr = cairo::Context::new(&cropped).ok()?;
            cr.set_source_surface(&full, f64::from(-rect.x), f64::from(-rect.y)).ok()?;
            cr.paint().ok()?;
        }
        cropped.flush();
        gdk::pixbuf_get_from_surface(&cropped, 0, 0, rect.w, rect.h)
    }

    fn copy(self: &Rc<Self>) {
        let Some(picture) = self.full_picture() else {
            self.say("The picture could not be made.");
            return;
        };
        let this = self.clone();
        glib::spawn_future_local(async move {
            let Ok(bytes) = picture.save_to_bufferv("png", &[]) else {
                this.say("The picture could not be made.");
                return;
            };
            let done = gio::spawn_blocking(move || shot::copy_png(&bytes)).await.unwrap_or(false);
            this.say(if done { "Copied." } else { "The picture could not be put on the clipboard." });
        });
    }

    /// Writes the picture over its file, after the person says so. A file that changed since the screenshot is left.
    fn save_over(self: &Rc<Self>) {
        let this = self.clone();
        glib::spawn_future_local(async move {
            let dialog = AlertDialog::builder()
                .message("Replace the screenshot?")
                .detail("The picture in its file is changed. This cannot be undone from here.")
                .buttons(["Cancel", "Replace"])
                .cancel_button(0)
                .default_button(0)
                .build();
            if dialog.choose_future(Some(&this.win)).await != Ok(1) {
                return;
            }
            if !shot::unchanged(&this.path, &this.written.get()) {
                this.say("The file was moved or changed, so it is not written over.");
                return;
            }
            let Some(bytes) = this.full_png() else { return };
            match shot::write_over(&this.path, &this.written.get(), &bytes) {
                Some(written) => {
                    this.written.set(written);
                    this.saved.replace(this.markup.borrow().clone());
                    this.say("Saved.");
                    this.changed();
                }
                None => this.say("The picture could not be saved. The file is as it was."),
            }
        });
    }

    /// The full picture as a PNG file's bytes; says so when it cannot be made.
    fn full_png(&self) -> Option<Vec<u8>> {
        let bytes = self.full_picture().and_then(|p| p.save_to_bufferv("png", &[]).ok());
        if bytes.is_none() {
            self.say("The picture could not be made.");
        }
        bytes
    }

    /// Writes a new picture beside the file. The editor stays on the same file.
    fn save_as(self: &Rc<Self>) {
        let Some(bytes) = self.full_png() else { return };
        match shot::write_beside(&self.path, &bytes) {
            Some(target) => {
                self.saved.replace(self.markup.borrow().clone());
                let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.say(&format!("Saved as {name}."));
                self.changed();
            }
            None => self.say("The picture could not be saved."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(surface: &mut cairo::ImageSurface, x: usize, y: usize) -> [u8; 4] {
        surface.flush();
        let stride = usize::try_from(surface.stride()).unwrap();
        let data = surface.data().unwrap();
        let at = y * stride + x * 4;
        [data[at], data[at + 1], data[at + 2], data[at + 3]]
    }

    #[test]
    fn a_blur_mark_pixelates_the_pixels_under_it_and_a_later_mark_is_drawn_on_top() {
        // a 4 by 4 picture, left half black, right half white
        let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 4, 4).unwrap();
        {
            let cr = cairo::Context::new(&surface).unwrap();
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.paint().unwrap();
            cr.set_source_rgb(0.0, 0.0, 0.0);
            cr.rectangle(0.0, 0.0, 2.0, 4.0);
            cr.fill().unwrap();
        }
        let blur_all = [Mark::Blur { a: (0.0, 0.0), b: (4.0, 4.0) }];
        draw(&mut surface, 1.0, 4, &blur_all);
        // one block of 4 by 4: half black and half white averages to a grey, the same for every pixel
        let grey = pixel(&mut surface, 0, 0);
        assert!(grey[0] > 100 && grey[0] < 150, "averaged, got {grey:?}");
        assert_eq!(pixel(&mut surface, 3, 3), grey);
        // a red box drawn after the blur is on top of it, not blurred
        let red_box = [Mark::Box { colour: 0, width: 2, a: (0.0, 0.0), b: (4.0, 4.0) }];
        draw(&mut surface, 1.0, 4, &red_box);
        let edge = pixel(&mut surface, 0, 0);
        assert!(edge[2] > 200 && edge[1] < 60, "red line drawn on top, got {edge:?}");
    }

    #[test]
    fn colours_and_widths_past_their_list_use_the_last() {
        assert_eq!(colour_of(200), mk::COLOURS[5]);
        assert_eq!(width_of(200), mk::WIDTHS[2]);
    }
}
