//! The window with a slider for every size of the desktop. It edits the person's preset file through `preset::edit`;
//! the shell and the compositor see the file change and apply it themselves.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Adjustment, Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider,
    EventControllerScroll, EventControllerScrollFlags, HeaderBar, Label, Orientation,
    PropagationPhase, Scale, ScrolledWindow, SizeGroup, SizeGroupMode,
};
use preset::edit::{self, Section, SizesFile, Target};

/// Told what the window did (`settings:opened`, `settings:saved:<size>` ...).
pub type Log = Rc<dyn Fn(&str)>;

const APP_ID: &str = "org.zohara.DesktopSizes";
/// How long a slider rests before the file is written.
const SETTLE: Duration = Duration::from_millis(200);

struct Row {
    target: Target,
    scale: Scale,
    number: Label,
    reset: Option<Button>,
}

struct Window {
    file: RefCell<SizesFile>,
    content: GtkBox,
    scroller: ScrolledWindow,
    notice: GtkBox,
    notice_text: Label,
    start_again: Button,
    status: Label,
    undo: Button,
    reset_all: Button,
    /// Keeps the names one width, so that the sliders line up.
    names: SizeGroup,
    rows: RefCell<Vec<Row>>,
    shape: RefCell<Vec<Section>>,
    /// The file as it was last shown.
    seen: RefCell<Option<String>>,
    /// Set while the window moves its own sliders.
    filling: Cell<bool>,
    pending: RefCell<Option<(Target, u16)>>,
    timer: RefCell<Option<glib::SourceId>>,
    log: Log,
}

/// Opens the window and returns when it is closed. `base` is the setup in use while there is no file.
pub fn run(path: PathBuf, base: String, log: Log) {
    let app = Application::builder()
        .application_id(APP_ID)
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| {
        build(app, SizesFile::new(path.clone(), base.clone()), log.clone())
    });
    app.run_with_args::<String>(&[]);
}

fn style() {
    let css = CssProvider::new();
    css.load_from_string(
        "window.zohara-sizes .zs-card { border-radius: 14px; padding: 12px 14px; \
           background: alpha(currentColor, 0.06); } \
         window.zohara-sizes .zs-title { font-weight: bold; } \
         window.zohara-sizes .zs-notice { border-radius: 14px; padding: 12px 14px; \
           background: alpha(#e5a50a, 0.22); } \
         window.zohara-sizes button { border-radius: 10px; } \
         window.zohara-sizes scale.zs-unset { opacity: 0.55; }",
    );
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn label(text: &str, class: Option<&str>) -> Label {
    let label = Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    if let Some(class) = class {
        label.add_css_class(class);
    }
    label
}

fn build(app: &Application, file: SizesFile, log: Log) {
    style();
    let window = ApplicationWindow::builder()
        .application(app)
        .title("Desktop sizes")
        // fits a 1280x800 screen with a bar; the list scrolls
        .default_width(760)
        .default_height(620)
        .build();
    window.add_css_class("zohara-sizes");

    let header = HeaderBar::new();
    let undo = Button::with_mnemonic("_Undo");
    let reset_all = Button::with_mnemonic("_Reset all");
    reset_all.set_tooltip_text(Some("Leave every size automatic (Undo takes it back)"));
    header.pack_start(&undo);
    header.pack_end(&reset_all);
    window.set_titlebar(Some(&header));

    let notice = GtkBox::new(Orientation::Vertical, 8);
    notice.add_css_class("zs-notice");
    notice.set_visible(false);
    let notice_text = label("", None);
    let start_again = Button::with_label("Keep a copy and start from the standard setup");
    start_again.set_halign(Align::Start);
    notice.append(&notice_text);
    notice.append(&start_again);

    let content = GtkBox::new(Orientation::Vertical, 10);
    let scroller = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vexpand(true)
        .child(&content)
        .build();
    let status = label("", None);

    let page = GtkBox::new(Orientation::Vertical, 10);
    page.set_margin_top(12);
    page.set_margin_bottom(12);
    page.set_margin_start(12);
    page.set_margin_end(12);
    page.append(&notice);
    page.append(&scroller);
    page.append(&status);
    window.set_child(Some(&page));

    let ui = Rc::new(Window {
        file: RefCell::new(file),
        content,
        scroller,
        notice,
        notice_text,
        start_again,
        status,
        undo,
        reset_all,
        names: SizeGroup::new(SizeGroupMode::Horizontal),
        rows: RefCell::new(Vec::new()),
        shape: RefCell::new(Vec::new()),
        seen: RefCell::new(None),
        filling: Cell::new(false),
        pending: RefCell::new(None),
        timer: RefCell::new(None),
        log,
    });

    {
        let ui = Rc::clone(&ui);
        ui.clone().undo.connect_clicked(move |_| {
            flush(&ui);
            let done = ui.file.borrow_mut().undo();
            match done {
                Ok(()) => {
                    ui.status.set_text("Undone");
                    (ui.log)("settings:undone");
                }
                Err(e) => ui.status.set_text(&e),
            }
            refresh(&ui);
        });
    }
    {
        let ui = Rc::clone(&ui);
        ui.clone().reset_all.connect_clicked(move |_| {
            flush(&ui);
            let done = ui.file.borrow_mut().change(edit::reset_all);
            report(&ui, done, "settings:reset-all");
            refresh(&ui);
        });
    }
    {
        let ui = Rc::clone(&ui);
        ui.clone().start_again.connect_clicked(move |_| {
            let done = ui.file.borrow_mut().keep_copy_and_start_again();
            match done {
                Ok(copy) => {
                    ui.status
                        .set_text(&format!("The old file is kept as {}", copy.display()));
                    (ui.log)("settings:started-again");
                }
                Err(e) => ui.status.set_text(&e),
            }
            refresh(&ui);
        });
    }
    {
        let ui = Rc::clone(&ui);
        window.connect_close_request(move |_| {
            flush(&ui);
            (ui.log)("settings:closed");
            glib::Propagation::Proceed
        });
    }
    // something else may write the file while the window is open
    {
        let ui = Rc::downgrade(&ui);
        glib::timeout_add_local(Duration::from_millis(700), move || {
            let Some(ui) = ui.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if ui.pending.borrow().is_none() {
                let now = std::fs::read_to_string(ui.file.borrow().path()).ok();
                if now.is_some() && now != *ui.seen.borrow() {
                    refresh(&ui);
                }
            }
            glib::ControlFlow::Continue
        });
    }

    refresh(&ui);
    window.present();
    if let Some(first) = ui.rows.borrow().first() {
        first.scale.grab_focus();
    }
    (ui.log)("settings:opened");
}

fn report(ui: &Window, done: Result<bool, String>, event: &str) {
    match done {
        Ok(true) => {
            ui.status.set_text("Saved");
            (ui.log)(event);
        }
        Ok(false) => {}
        Err(e) => {
            ui.status.set_text(&e);
            (ui.log)(&format!("settings:refused:{e}"));
        }
    }
}

/// Writes the size that is waiting, if one is.
fn flush(ui: &Rc<Window>) {
    if let Some(timer) = ui.timer.borrow_mut().take() {
        timer.remove();
    }
    write_pending(ui);
}

fn write_pending(ui: &Rc<Window>) {
    let Some((target, value)) = ui.pending.borrow_mut().take() else {
        return;
    };
    let done = ui
        .file
        .borrow_mut()
        .change(|text| edit::set(text, &target, Some(value)));
    report(
        ui,
        done,
        &format!("settings:saved:{}:{value}", target.name()),
    );
    refresh(ui);
}

fn queue(ui: &Rc<Window>, target: &Target, value: u16) {
    let other = ui
        .pending
        .borrow()
        .as_ref()
        .is_some_and(|(waiting, _)| waiting != target);
    if other {
        flush(ui);
    }
    *ui.pending.borrow_mut() = Some((target.clone(), value));
    if let Some(timer) = ui.timer.borrow_mut().take() {
        timer.remove();
    }
    let later = Rc::clone(ui);
    *ui.timer.borrow_mut() = Some(glib::timeout_add_local_once(SETTLE, move || {
        later.timer.borrow_mut().take();
        write_pending(&later);
    }));
}

/// Shows what the file says now.
fn refresh(ui: &Rc<Window>) {
    let loaded = ui.file.borrow().load();
    *ui.seen.borrow_mut() = std::fs::read_to_string(ui.file.borrow().path()).ok();
    let (text, preset) = match loaded {
        Ok(loaded) => loaded,
        Err(why) => {
            ui.notice_text.set_text(&format!(
                "{} cannot be used, so nothing here is changed: {why}",
                ui.file.borrow().path().display()
            ));
            if !ui.notice.is_visible() {
                (ui.log)("settings:broken");
            }
            ui.notice.set_visible(true);
            ui.status.set_text("");
            ui.content.set_sensitive(false);
            ui.reset_all.set_sensitive(false);
            ui.undo.set_sensitive(ui.file.borrow().can_undo());
            return;
        }
    };
    ui.notice.set_visible(false);
    ui.content.set_sensitive(true);
    ui.reset_all.set_sensitive(true);
    ui.undo.set_sensitive(ui.file.borrow().can_undo());
    let sections = edit::layout(&preset);
    if *ui.shape.borrow() != sections {
        fill(ui, &sections);
        *ui.shape.borrow_mut() = sections;
    }
    ui.filling.set(true);
    for row in ui.rows.borrow().iter() {
        show(row, edit::value(&text, &row.target));
    }
    ui.filling.set(false);
}

fn show(row: &Row, value: Option<u16>) {
    let range = row.target.field().range;
    row.scale.set_value(f64::from(value.unwrap_or(range.min)));
    match value {
        Some(v) => {
            row.number.set_text(&v.to_string());
            row.scale.remove_css_class("zs-unset");
        }
        None => {
            row.number.set_text("automatic");
            row.scale.add_css_class("zs-unset");
        }
    }
    if let Some(reset) = &row.reset {
        reset.set_sensitive(value.is_some());
    }
}

/// The slider was moved, or a button pressed, to `value`.
fn moved(ui: &Rc<Window>, at: usize, value: u16) {
    let target = {
        let rows = ui.rows.borrow();
        let Some(row) = rows.get(at) else { return };
        ui.filling.set(true);
        show(row, Some(value));
        ui.filling.set(false);
        row.target.clone()
    };
    queue(ui, &target, value);
}

fn fill(ui: &Rc<Window>, sections: &[Section]) {
    ui.rows.borrow_mut().clear();
    while let Some(child) = ui.content.first_child() {
        ui.content.remove(&child);
    }
    for section in sections {
        let card = GtkBox::new(Orientation::Vertical, 6);
        card.add_css_class("zs-card");
        card.append(&label(&section.title, Some("zs-title")));
        for target in &section.rows {
            let row = row(ui, target, ui.rows.borrow().len(), &card);
            ui.rows.borrow_mut().push(row);
        }
        ui.content.append(&card);
    }
}

fn row(ui: &Rc<Window>, target: &Target, at: usize, card: &GtkBox) -> Row {
    let field = target.field();
    let line = GtkBox::new(Orientation::Horizontal, 8);
    let name = label(field.label, None);
    name.set_width_chars(16);
    name.set_max_width_chars(24);
    ui.names.add_widget(&name);
    let adjustment = Adjustment::new(
        f64::from(field.range.min),
        f64::from(field.range.min),
        f64::from(field.range.max),
        1.0,
        4.0,
        0.0,
    );
    let scale = Scale::new(Orientation::Horizontal, Some(&adjustment));
    scale.set_hexpand(true);
    scale.set_round_digits(0);
    scale.set_draw_value(false);
    scale.set_size_request(160, -1);
    let less = Button::with_label("−");
    let more = Button::with_label("+");
    let number = Label::new(None);
    number.set_width_chars(9);
    line.append(&name);
    line.append(&less);
    line.append(&scale);
    line.append(&more);
    line.append(&number);
    let reset = target.optional().then(|| {
        let reset = Button::with_label("Reset");
        reset.set_tooltip_text(Some("Leave it automatic"));
        line.append(&reset);
        reset
    });
    if reset.is_none() {
        // the same room, so that the sliders line up
        let space = Button::with_label("Reset");
        space.set_opacity(0.0);
        space.set_sensitive(false);
        space.set_focusable(false);
        line.append(&space);
    }
    card.append(&line);

    {
        let ui = Rc::downgrade(ui);
        scale.connect_value_changed(move |scale| {
            let Some(ui) = ui.upgrade() else { return };
            if !ui.filling.get() {
                moved(&ui, at, scale.value().round() as u16);
            }
        });
    }
    // the wheel scrolls the list; it does not change the size it happens to be over
    let wheel = EventControllerScroll::new(EventControllerScrollFlags::VERTICAL);
    wheel.set_propagation_phase(PropagationPhase::Capture);
    {
        let list = ui.scroller.vadjustment();
        wheel.connect_scroll(move |wheel, _, dy| {
            let step = if wheel.unit() == gdk::ScrollUnit::Wheel {
                40.0
            } else {
                1.0
            };
            list.set_value(list.value() + dy * step);
            glib::Propagation::Stop
        });
    }
    scale.add_controller(wheel);
    for (button, by) in [(&less, -1i32), (&more, 1)] {
        let ui = Rc::downgrade(ui);
        let range = field.range;
        button.connect_clicked(move |_| {
            let Some(ui) = ui.upgrade() else { return };
            let now = {
                let rows = ui.rows.borrow();
                let Some(row) = rows.get(at) else { return };
                let unset = row.scale.has_css_class("zs-unset");
                let now = row.scale.value().round() as i32;
                // from automatic, either button starts at the smallest
                if unset { now } else { now + by }
            };
            let value = now.clamp(i32::from(range.min), i32::from(range.max));
            moved(&ui, at, value as u16);
        });
    }
    if let Some(reset) = &reset {
        let ui = Rc::downgrade(ui);
        let target = target.clone();
        reset.connect_clicked(move |_| {
            let Some(ui) = ui.upgrade() else { return };
            flush(&ui);
            let done = ui
                .file
                .borrow_mut()
                .change(|text| edit::set(text, &target, None));
            report(&ui, done, &format!("settings:reset:{}", target.name()));
            refresh(&ui);
        });
    }
    Row {
        target: target.clone(),
        scale,
        number,
        reset,
    }
}
