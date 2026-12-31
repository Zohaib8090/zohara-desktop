//! The on-screen keyboard: rows of keys along the bottom of the screen, shown and hidden by Super+Ctrl+O and by
//! `zohara-shell --toggle keyboard`. It never takes the keyboard focus, so the program in use keeps it; the keys reach
//! that program through `osk_keys`. A wide or split one takes room from the windows (an exclusive zone), so the compositor
//! puts it above a bar at the bottom and a maximised window shrinks above it. Nothing is shown while the screen is locked.
//!
//! A key is a label with a drag gesture of its own, not a button: a button's own click handling takes the finger away, and
//! a click gesture gives up after the double-click time, while a key has to be held for as long as the finger is on it.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use gtk4::{Application, ApplicationWindow, CssProvider, GestureDrag, Grid, Label, Orientation, gdk, glib, pango::EllipsizeMode, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use shell_model::osk::{self, Hold, Key, Modifier, Page, Pad};
use shell_model::osk_auto::{self, Field, Now, Step};
use shell_model::keyboard_theme::KeyboardTheme;
use shell_model::osk_shape::{self, Shape};
use shell_model::osk_theme::{self, Sizes};
use shell_model::preset::{LookConfig, ThemeMode};
use shell_services::{control, osk_shape as shape_file, osk_theme as theme_file};

use crate::osk_keys::{Keys, Layout};

/// Left and right of the keys.
const PADDING: i32 = 8;
/// How often the layout, the lock and the text field in focus are looked at.
const POLL: Duration = Duration::from_millis(300);

/// The space the keyboard takes from the windows, in pixels. The same with every theme.
pub const HEIGHT: i32 = osk_theme::HEIGHT;
/// The height of the handle a floating keyboard is dragged by.
const HANDLE: i32 = 28;

struct View {
    key: Key,
    face: Label,
    page: Page,
    row: usize,
}

/// A key held down that repeats: its key, when it went down, and how many times it has been sent.
struct Repeat {
    key: Key,
    since: Instant,
    sent: u32,
    source: glib::SourceId,
}

pub struct Keyboard {
    win: ApplicationWindow,
    letters: Grid,
    symbols: Grid,
    views: Vec<View>,
    pad: RefCell<Pad>,
    layout: RefCell<Option<Layout>>,
    keys: RefCell<Option<Keys>>,
    /// The keys connection is taken once, at the first showing; `true` once it was asked for.
    keys_asked: Cell<bool>,
    repeat: RefCell<Option<Repeat>>,
    shown: Cell<bool>,
    /// Shown by itself (a finger in a text field), not by the person: a real key takes it away.
    by_itself: Cell<bool>,
    /// The text field in focus, as the compositor last said.
    field: RefCell<Option<Field>>,
    /// The field the person closed the keyboard for: it does not come again for that field.
    closed_for: RefCell<Option<String>>,
    /// The rows of keys; its width is the shape's (`lay_out`).
    bar: gtk4::Box,
    /// Empty boxes that hold the middle of a split keyboard open, one for each page: a grid gives empty columns no width.
    spacers: [gtk4::Box; 2],
    /// Wide, floating or split: the Shape key goes round them, and the choice is kept in the state folder.
    shape: Cell<Shape>,
    /// Whether the layout in use has a third level: only then is there an AltGr key.
    third: Cell<bool>,
    /// The strip a floating keyboard is dragged by.
    handle: Label,
    /// Where a floating keyboard stands, from the right and the bottom edge, and where it stood as a drag began.
    place: Cell<(i32, i32)>,
    held_at: Cell<(i32, i32)>,
    /// The CSS of the theme in use, above the normal look's. Empty without one.
    theme_css: CssProvider,
    theme: RefCell<Option<KeyboardTheme>>,
    mode: Cell<ThemeMode>,
    /// Where the choice of a theme is, and when it was last written, as read.
    theme_files: Option<theme_file::Places>,
    theme_stamp: Cell<theme_file::Stamp>,
}

impl Keyboard {
    pub fn new(app: &Application) -> Rc<Self> {
        let win = ApplicationWindow::builder().application(app).build();
        win.init_layer_shell();
        win.set_namespace(Some("zohara-keyboard"));
        win.set_layer(Layer::Overlay);
        win.set_anchor(Edge::Bottom, true);
        win.set_anchor(Edge::Left, true);
        win.set_anchor(Edge::Right, true);
        win.set_keyboard_mode(KeyboardMode::None);
        win.add_css_class("zohara-keyboard");

        let theme_css = CssProvider::new();
        theme_css.connect_parsing_error(|_, _, e| eprintln!("zohara-shell: the keyboard theme's look: {e}"));
        let css = CssProvider::new();
        css.load_from_string(
            "window.zohara-keyboard { background: rgba(28, 28, 34, 0.96); } \
             label.zohara-osk-key { min-height: 52px; font-size: 18px; color: #ffffff; \
             background: rgba(255, 255, 255, 0.10); border-radius: 8px; } \
             label.zohara-osk-key.zohara-osk-special { background: rgba(255, 255, 255, 0.18); } \
             label.zohara-osk-key.zohara-osk-pressed { background: rgba(255, 255, 255, 0.45); } \
             label.zohara-osk-key.zohara-osk-on { background: #3584e4; } \
             label.zohara-osk-key.zohara-osk-locked { background: #1a5fb4; border-bottom: 4px solid #ffffff; } \
             window.zohara-keyboard.zohara-osk-small label.zohara-osk-key { font-size: 14px; } \
             label.zohara-osk-handle { min-height: 28px; color: #ffffff; background: rgba(255, 255, 255, 0.08); }",
        );
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(&display, &css, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
            gtk4::style_context_add_provider_for_display(&display, &theme_css, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
        }

        let letters = Grid::new();
        let symbols = Grid::new();
        let mut views = Vec::new();
        for (page, grid) in [(Page::Letters, &letters), (Page::Symbols, &symbols)] {
            // the space between keys is each key's margin: a grid's own spacing is put between every unit column
            grid.set_column_homogeneous(true);
            grid.set_margin_start(PADDING);
            grid.set_margin_end(PADDING);
            let columns = osk::columns(page);
            // every key there can be; `lay_out` hides those the layout has no use for
            for (row, cells) in osk::rows_with(page, true).iter().enumerate() {
                for (key, start, span) in osk::place(cells, columns) {
                    if key == Key::Gap {
                        continue;
                    }
                    let face = Label::new(None);
                    face.add_css_class("zohara-osk-key");
                    if !matches!(key, Key::Char(_)) {
                        face.add_css_class("zohara-osk-special");
                    }
                    // for themes: the row, Enter, and which keys have a word on them
                    match key {
                        Key::Char(_) => face.add_css_class(&format!("zohara-osk-row{row}")),
                        Key::Special(osk::code::LEFT | osk::code::UP | osk::code::RIGHT | osk::code::DOWN) => {}
                        Key::Special(osk::code::ENTER) => {
                            face.add_css_class("zohara-osk-word");
                            face.add_css_class("zohara-osk-enter");
                        }
                        _ => face.add_css_class("zohara-osk-word"),
                    }
                    face.set_hexpand(true);
                    grid.attach(&face, start as i32, row as i32, span as i32, 1);
                    views.push(View { key, face, page, row });
                }
            }
        }
        let spacers = [Page::Letters, Page::Symbols].map(|page| {
            let spacer = gtk4::Box::new(Orientation::Horizontal, 0);
            spacer.set_visible(false);
            let grid = if page == Page::Letters { &letters } else { &symbols };
            grid.attach(&spacer, (osk::columns(page) / 2) as i32, 0, osk_shape::GAP as i32, 1);
            spacer
        });
        let bar = gtk4::Box::new(Orientation::Vertical, 0);
        let handle = Label::new(Some("\u{2261}"));
        handle.add_css_class("zohara-osk-handle");
        handle.set_visible(false);
        bar.append(&handle);
        bar.append(&letters);
        bar.append(&symbols);
        win.set_child(Some(&bar));
        win.set_visible(false);

        let this = Rc::new(Self {
            win,
            letters,
            symbols,
            views,
            pad: RefCell::new(Pad::default()),
            layout: RefCell::new(None),
            keys: RefCell::new(None),
            keys_asked: Cell::new(false),
            repeat: RefCell::new(None),
            shown: Cell::new(false),
            bar,
            spacers,
            shape: Cell::new(shape_file::load()),
            third: Cell::new(false),
            handle,
            place: Cell::new(shape_file::load_place()),
            held_at: Cell::new((0, 0)),
            by_itself: Cell::new(false),
            field: RefCell::new(None),
            closed_for: RefCell::new(None),
            theme_css,
            theme: RefCell::new(None),
            mode: Cell::new(ThemeMode::Dark),
            theme_files: theme_file::Places::usual(),
            theme_stamp: Cell::new(None),
        });
        this.connect_keys();
        this.connect_handle();
        this.dress();
        this.lay_out();
        this.sync_theme(true);
        this.watch();
        this
    }

    /// The desktop is dark or light: a theme has colours for each. The normal look is dark in both.
    pub fn apply(&self, look: &LookConfig) {
        if self.mode.replace(look.mode) != look.mode {
            self.dress();
        }
    }

    /// The bars were made anew, as a changed look does. The compositor gives the edge of the screen to what came first, so a keyboard that shows would end up
    /// under them: it is put up again, after them.
    pub fn stand_on_the_bars(self: &Rc<Self>) {
        if !self.shown.get() {
            return;
        }
        self.win.set_visible(false);
        let me = Rc::clone(self);
        glib::timeout_add_local_once(Duration::from_millis(150), move || {
            if me.shown.get() {
                me.win.set_visible(true);
            }
        });
    }

    /// Reads which theme is chosen, if that was written since it was last read, or `anyway` (a theme can have been removed).
    fn sync_theme(&self, anyway: bool) {
        let Some(files) = &self.theme_files else { return };
        let stamp = files.stamp();
        if self.theme_stamp.replace(stamp) == stamp && !anyway {
            return;
        }
        let (id, theme) = files.chosen().unzip();
        theme_file::tell(id.as_deref());
        if *self.theme.borrow() != theme {
            *self.theme.borrow_mut() = theme;
            self.dress();
        }
    }

    /// Puts the look on the keys: the theme's, or the normal one. The keyboard stays as high.
    fn dress(&self) {
        let theme = self.theme.borrow();
        let sizes = theme.as_ref().map_or_else(Sizes::normal, Sizes::of);
        self.theme_css.load_from_string(&theme.as_ref().map(|t| osk_theme::css(t, self.mode.get())).unwrap_or_default());
        set_class(&self.win, "zohara-osk-themed", theme.is_some());
        for grid in [&self.letters, &self.symbols] {
            grid.set_row_spacing(sizes.gap as u32);
            grid.set_margin_top(sizes.top);
            grid.set_margin_bottom(sizes.bottom);
        }
        // the keys of a floating keyboard are narrow: a wide gap would leave no room for a word
        let beside = if self.shape.get() == Shape::Floating && theme.is_some() { sizes.gap.min(4) } else { sizes.gap };
        let place = if sizes.corner { 0.0 } else { 0.5 };
        for view in &self.views {
            view.face.set_margin_start(beside / 2);
            view.face.set_margin_end(beside - beside / 2);
            view.face.set_size_request(-1, sizes.key);
            view.face.set_xalign(place);
            view.face.set_yalign(place);
            // a theme's letters can be wide: a word is cut rather than the keyboard made wider than the screen
            let word = theme.is_some() && view.face.has_css_class("zohara-osk-word");
            view.face.set_ellipsize(if word { EllipsizeMode::End } else { EllipsizeMode::None });
        }
    }

    /// Places the keys for the shape in use: a split keyboard leaves a gap in the middle, and a floating one is a small
    /// one in the bottom-right corner, at its own width. Keys are moved, not made again.
    fn lay_out(&self) {
        let shape = self.shape.get();
        for (page, grid) in [(Page::Letters, &self.letters), (Page::Symbols, &self.symbols)] {
            let columns = osk::columns(page);
            for (row, cells) in osk::rows_with(page, self.third.get()).iter().enumerate() {
                for (key, start, span) in osk_shape::place_split(cells, columns, shape.gap()) {
                    if let Some(view) = self.views.iter().find(|v| v.page == page && v.row == row && v.key == key) {
                        grid.remove(&view.face);
                        grid.attach(&view.face, start as i32, row as i32, span as i32, 1);
                    }
                }
            }
        }
        for spacer in &self.spacers {
            spacer.set_visible(shape.gap() > 0);
        }
        let floating = shape == Shape::Floating;
        self.win.set_anchor(Edge::Left, !floating);
        self.win.set_anchor(Edge::Right, true);
        for view in &self.views {
            view.face.set_visible(view.key != Key::Modifier(Modifier::AltGr) || self.third.get());
        }
        self.handle.set_visible(floating);
        self.stand(if floating { self.place.get() } else { (0, 0) });
        self.bar.set_size_request(shape.width(screen_size().0).unwrap_or(-1), -1);
        set_class(&self.win, "zohara-osk-small", floating);
        // a GTK window does not shrink by itself: without this a floating keyboard would keep the wide one's width
        self.win.set_default_size(1, 1);
        // the Shape key is moved while it is held: it must not stay drawn as pressed
        for view in &self.views {
            view.face.remove_css_class("zohara-osk-pressed");
        }
        if self.shown.get() {
            self.take_room();
        }
    }

    /// Puts a floating keyboard that far from the right and the bottom edge, kept on the screen.
    fn stand(&self, place: (i32, i32)) {
        let screen = screen_size();
        let size = (self.shape.get().width(screen.0).unwrap_or(screen.0), HEIGHT + HANDLE);
        let (right, bottom) = osk_shape::clamp_place(place, screen, size);
        self.win.set_margin(Edge::Right, right);
        self.win.set_margin(Edge::Bottom, bottom);
    }

    /// The handle is dragged with a finger or the pointer. The compositor keeps counting from where the press was while
    /// it is held, so the travel is the finger's own also while the keyboard moves under it.
    fn connect_handle(self: &Rc<Self>) {
        let gesture = GestureDrag::new();
        let me = Rc::clone(self);
        gesture.connect_drag_begin(move |_, _, _| me.held_at.set((me.win.margin(Edge::Right), me.win.margin(Edge::Bottom))));
        let me = Rc::clone(self);
        gesture.connect_drag_update(move |_, x, y| me.stand(me.dragged(x, y)));
        let me = Rc::clone(self);
        gesture.connect_drag_end(move |_, x, y| {
            me.stand(me.dragged(x, y));
            let place = (me.win.margin(Edge::Right), me.win.margin(Edge::Bottom));
            me.place.set(place);
            if !shape_file::save_place(place) {
                eprintln!("zohara-shell: the on-screen keyboard's place is not kept");
            }
        });
        self.handle.add_controller(gesture);
    }

    /// The place after the finger has gone this far from where it took the handle.
    fn dragged(&self, x: f64, y: f64) -> (i32, i32) {
        let from = self.held_at.get();
        (from.0.saturating_sub(x.round() as i32), from.1.saturating_sub(y.round() as i32))
    }

    /// A wide or split keyboard takes its height from the windows; a floating one lies over them.
    fn take_room(&self) {
        self.win.set_exclusive_zone(if self.shape.get() == Shape::Floating { 0 } else { HEIGHT });
    }

    /// The Shape key: the next shape, kept for the next time.
    fn cycle_shape(&self) {
        let next = self.shape.get().next();
        self.shape.set(next);
        if !shape_file::save(next) {
            eprintln!("zohara-shell: the on-screen keyboard's shape is not kept");
        }
        self.dress();
        self.lay_out();
        self.refresh();
    }

    /// Looks at the compositor's facts every `POLL`, for as long as the shell runs: the keyboard comes and goes by itself
    /// (`osk_auto`), and while it shows, the layout and the lock are looked at.
    fn watch(self: &Rc<Self>) {
        let me = Rc::clone(self);
        glib::timeout_add_local(POLL, move || me.tick());
    }

    /// Hooks each key's press and release. A drag gesture begins when the finger or the button goes down and ends when it
    /// comes up, however long that is; each key has its own, so several fingers type at once.
    fn connect_keys(self: &Rc<Self>) {
        for view in &self.views {
            let key = view.key;
            let gesture = GestureDrag::new();
            let me = Rc::clone(self);
            let face = view.face.clone();
            gesture.connect_drag_begin(move |_, _, _| me.press(key, &face));
            let me = Rc::clone(self);
            let face = view.face.clone();
            gesture.connect_drag_end(move |_, _, _| me.release(key, &face));
            let me = Rc::clone(self);
            let face = view.face.clone();
            gesture.connect_cancel(move |_, _| me.release(key, &face));
            view.face.add_controller(gesture);
        }
    }

    pub fn toggle(self: &Rc<Self>) {
        if self.shown.get() {
            self.close_for_field();
            self.hide();
        } else {
            self.show();
        }
    }

    /// The person closed it: it does not come again for the field in focus (until the focus moves).
    fn close_for_field(&self) {
        let id = self.field.borrow().as_ref().map(|f| f.id.clone());
        *self.closed_for.borrow_mut() = id;
    }

    /// Shows the keyboard, unless the screen is locked. The keys connection is taken the first time.
    pub fn show(self: &Rc<Self>) {
        if self.shown.get() || control::locked() {
            return;
        }
        self.by_itself.set(false);
        self.sync_theme(true);
        self.sync_layout();
        if !self.keys_asked.replace(true) {
            match shell_parts::guard::take_keys_connection() {
                Some(fd) => match Keys::start(fd) {
                    Ok(keys) => *self.keys.borrow_mut() = Some(keys),
                    Err(e) => eprintln!("zohara-shell: the on-screen keyboard cannot send keys: {e}"),
                },
                None => eprintln!("zohara-shell: the on-screen keyboard has no keys connection; it shows but cannot type"),
            }
        }
        self.shown.set(true);
        self.take_room();
        self.refresh();
        self.win.set_visible(true);
    }

    /// Hides the keyboard and turns any sticky key off.
    pub fn hide(self: &Rc<Self>) {
        self.stop_repeat();
        self.pad.borrow_mut().release_all();
        for view in &self.views {
            view.face.remove_css_class("zohara-osk-pressed");
        }
        self.shown.set(false);
        self.by_itself.set(false);
        self.win.set_exclusive_zone(0);
        self.win.set_visible(false);
    }

    /// Each poll: a locked screen hides the keyboard; the text field in focus brings it or takes it away (`osk_auto`);
    /// while shown, a changed layout gets its labels.
    fn tick(self: &Rc<Self>) -> glib::ControlFlow {
        let locked = control::locked();
        if locked && self.shown.get() {
            self.hide();
        }
        let facts = control::text_input();
        osk_auto::track_closed(&mut self.closed_for.borrow_mut(), facts.field.as_ref());
        *self.field.borrow_mut() = facts.field.clone();
        let now = Now { shown: self.shown.get(), by_itself: self.by_itself.get() };
        match osk_auto::decide(now, &facts, self.closed_for.borrow().as_deref(), locked) {
            Step::Show => {
                self.show();
                self.by_itself.set(self.shown.get());
            }
            Step::Hide => self.hide(),
            Step::Keep => {}
        }
        // also while it is hidden: Settings says at once whether the chosen theme is on
        self.sync_theme(false);
        if self.shown.get() && self.sync_layout() {
            self.refresh();
        }
        glib::ControlFlow::Continue
    }

    /// Reads the layout in use and compiles it when it has changed. True when it has (the labels change).
    fn sync_layout(&self) -> bool {
        let (code, variant) = control::keyboard_code().unwrap_or_default();
        if self.layout.borrow().as_ref().is_some_and(|l| l.is(&code, &variant)) {
            return false;
        }
        let Some(layout) = Layout::new(&code, &variant) else {
            eprintln!("zohara-shell: the on-screen keyboard has no keymap for {code:?} {variant:?}");
            return false;
        };
        let third = layout.third_level();
        *self.layout.borrow_mut() = Some(layout);
        if self.third.replace(third) != third {
            if !third {
                self.pad.borrow_mut().drop_altgr();
            }
            self.lay_out();
        }
        true
    }

    fn send(&self, events: &[shell_model::osk::Event]) {
        if events.is_empty() {
            return;
        }
        if let Some(keys) = self.keys.borrow_mut().as_mut() {
            keys.send(events);
        }
    }

    fn press(self: &Rc<Self>, key: Key, face: &Label) {
        // asked at each press, not at the last poll: a password shows no press, so no picture of the screen has one
        if !control::text_input().field.is_some_and(|f| f.secret) {
            face.add_css_class("zohara-osk-pressed");
        }
        match key {
            // the layout key and hide change nothing a program could see
            Key::Layout => {
                control::next_keyboard_layout();
                self.refresh_soon();
            }
            Key::Hide => {
                self.close_for_field();
                self.hide();
            }
            Key::Shape => self.cycle_shape(),
            Key::Gap => {}
            _ => {
                self.stop_repeat();
                self.tap(key);
                if osk::repeats(key) {
                    self.start_repeat(key);
                }
            }
        }
    }

    fn release(&self, key: Key, face: &Label) {
        face.remove_css_class("zohara-osk-pressed");
        if self.repeat.borrow().as_ref().is_some_and(|r| r.key == key) {
            self.stop_repeat();
        }
    }

    fn tap(&self, key: Key) {
        let events = self.pad.borrow_mut().tap(key);
        self.send(&events);
        self.refresh();
    }

    /// A held key sends itself again: once the delay has passed, then at the repeat interval.
    fn start_repeat(self: &Rc<Self>, key: Key) {
        let me = Rc::clone(self);
        let source = glib::timeout_add_local(osk::REPEAT_EVERY, move || {
            // how many are due now, read and counted before any key is sent (sending may change the repeat)
            let (key, new) = {
                let mut slot = me.repeat.borrow_mut();
                let Some(current) = slot.as_mut() else {
                    return glib::ControlFlow::Break;
                };
                let due = osk::repeats_by(current.since.elapsed());
                let new = due.saturating_sub(current.sent);
                current.sent = due;
                (current.key, new)
            };
            for _ in 0..new {
                me.tap(key);
            }
            glib::ControlFlow::Continue
        });
        *self.repeat.borrow_mut() = Some(Repeat { key, since: Instant::now(), sent: 0, source });
    }

    fn stop_repeat(&self) {
        if let Some(repeat) = self.repeat.borrow_mut().take() {
            repeat.source.remove();
        }
    }

    /// Sends the layout change's labels a moment later: the compositor makes the change and writes the file.
    fn refresh_soon(self: &Rc<Self>) {
        let me = Rc::clone(self);
        glib::timeout_add_local_once(Duration::from_millis(120), move || {
            if me.sync_layout() {
                me.refresh();
            }
        });
    }

    /// The labels and the shown page, from the sticky keys and the layout in use.
    fn refresh(&self) {
        let pad = *self.pad.borrow();
        let shifted = pad.shift != Hold::Off;
        let altgr = pad.altgr != Hold::Off;
        let layout = self.layout.borrow();
        let mark = control::keyboard_layout().map_or_else(|| "--".to_owned(), |l| l.mark);
        for view in &self.views {
            let text = match view.key {
                Key::Char(code) => match layout.as_ref().map(|l| l.label(code, shifted, altgr)) {
                    // with AltGr a key shows exactly what it types
                    Some(text) if !altgr && text.chars().count() == 1 && text.chars().all(char::is_alphabetic) => text.to_uppercase(),
                    Some(text) => text,
                    None => String::new(),
                },
                Key::Special(code) => special_label(code).to_owned(),
                Key::Modifier(m) => {
                    set_class(&view.face, "zohara-osk-on", pad.held(m) == Hold::Once);
                    set_class(&view.face, "zohara-osk-locked", pad.held(m) == Hold::Locked);
                    modifier_label(m).to_owned()
                }
                Key::Page(Page::Symbols) => "123".to_owned(),
                Key::Page(Page::Letters) => "ABC".to_owned(),
                Key::Layout => mark.clone(),
                Key::Hide => "Hide".to_owned(),
                Key::Shape => self.shape.get().label().to_owned(),
                Key::Gap => String::new(),
            };
            view.face.set_label(&text);
        }
        self.letters.set_visible(pad.page == Page::Letters);
        self.symbols.set_visible(pad.page == Page::Symbols);
    }
}

fn special_label(code: u32) -> &'static str {
    match code {
        osk::code::ESC => "Esc",
        osk::code::BACKSPACE => "Back",
        osk::code::TAB => "Tab",
        osk::code::ENTER => "Enter",
        osk::code::SPACE => "Space",
        osk::code::LEFT => "\u{2190}",
        osk::code::UP => "\u{2191}",
        osk::code::RIGHT => "\u{2192}",
        osk::code::DOWN => "\u{2193}",
        _ => "",
    }
}

fn modifier_label(m: Modifier) -> &'static str {
    match m {
        Modifier::Shift => "Shift",
        Modifier::Ctrl => "Ctrl",
        Modifier::Alt => "Alt",
        Modifier::Super => "Super",
        Modifier::AltGr => "AltGr",
    }
}

/// Puts a class on a widget or takes it off.
fn set_class(widget: &impl gtk4::prelude::IsA<gtk4::Widget>, name: &str, on: bool) {
    if on {
        widget.add_css_class(name);
    } else {
        widget.remove_css_class(name);
    }
}

/// The size of the first screen, for the floating keyboard's width and place. A default when none is known.
fn screen_size() -> (i32, i32) {
    gdk::Display::default()
        .and_then(|display| display.monitors().item(0))
        .and_then(|monitor| monitor.downcast::<gdk::Monitor>().ok())
        .map_or((1280, 800), |monitor| (monitor.geometry().width(), monitor.geometry().height()))
}
