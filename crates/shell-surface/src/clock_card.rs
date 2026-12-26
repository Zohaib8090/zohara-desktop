//! The clock's card: a month of days (today marked, a cursor, week numbers, the first day of the week from the locale
//! or the person's choice), the date in full, and the focus timer below. A click on the clock opens it. The arrows move
//! the cursor's day, Page Up and Down the month, Home goes to today, Escape closes; the wheel changes the month; a click
//! outside closes it. The timer's run is in shell-services; this card only starts, stops and shows it.

use std::{cell::Cell, rc::Rc, time::Duration};

use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, Entry, EventControllerKey,
    EventControllerScroll, EventControllerScrollFlags, GestureClick, Grid, Label, Orientation,
    PropagationPhase, gdk, gio, glib, prelude::*,
};
use shell_model::{
    calendar::{self, Choices, Day},
    focus,
    preset::{Edge, LookConfig},
};
use shell_services::focus as run;

use crate::{SurfaceEventCallback, panel};

const NAME: &str = "clock-card";

/// How far a finger travels on a touchpad for one month.
const POINTS_A_MONTH: f64 = 60.0;

pub struct ClockCard {
    win: ApplicationWindow,
    card: GtkBox,
    css: gtk4::CssProvider,
    on_event: Option<SurfaceEventCallback>,
    /// The day the cursor is on. Its month is the one shown.
    cursor: Cell<Day>,
    choices: Cell<Choices>,
    /// Wheel movement that is not yet a whole month.
    wheel: Cell<f64>,
    title: Label,
    today_line: Label,
    days: Grid,
    prev: Button,
    next: Button,
    today_button: Button,
    week_button: Button,
    first_button: Button,
    /// The buttons that start a run (the three lengths and "Start" for the typed one).
    starts: Vec<Button>,
    own: Entry,
    status: Label,
    stop: Button,
}

/// Today, as a day.
fn today() -> Day {
    match glib::DateTime::now_local() {
        Ok(now) => calendar::day_of(now.year(), now.month() as u32, now.day_of_month() as u32),
        Err(_) => 0,
    }
}

/// The first of the month a day is in.
fn month_start(day: Day) -> Day {
    let (year, month, _) = calendar::date_of(day);
    calendar::day_of(year, month, 1)
}

/// A day as the locale writes it (`%a`, `%B %Y`, ...). Empty when the day cannot be made.
fn name(day: Day, format: &str) -> String {
    let (year, month, day) = calendar::date_of(day);
    // noon: in some places a day has no midnight
    glib::DateTime::from_local(year, month as i32, day as i32, 12, 0, 0.0)
        .ok()
        .and_then(|t| t.format(format).ok())
        .map(|s| s.to_string())
        .unwrap_or_default()
}

/// The territory of the locale in the environment (`LC_ALL`, then `LC_TIME`, then `LANG`).
fn territory() -> Option<String> {
    ["LC_ALL", "LC_TIME", "LANG"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|v| !v.is_empty()))
        .and_then(|locale| calendar::territory_of(&locale))
}

fn clear(grid: &Grid) {
    while let Some(child) = grid.first_child() {
        grid.remove(&child);
    }
}

impl ClockCard {
    pub fn new(app: &Application, look: &LookConfig, bar_edge: Edge, on_event: Option<SurfaceEventCallback>) -> Rc<Self> {
        let win = panel::window(app, NAME);
        let backdrop = GtkBox::new(Orientation::Vertical, 0);
        backdrop.set_halign(Align::Fill);
        backdrop.set_valign(Align::Fill);
        let card = GtkBox::new(Orientation::Vertical, 10);
        card.add_css_class(&format!("zohara-{NAME}-card"));
        card.set_width_request(330);
        // a vertical box gives a child only its own height: without this the card stands at the top of the screen
        card.set_vexpand(true);
        card.set_widget_name("clock-card");
        card.set_margin_top(8);
        card.set_margin_bottom(8);
        card.set_margin_start(8);
        card.set_margin_end(8);

        // the month's head: arrows, its name, Today
        let head = GtkBox::new(Orientation::Horizontal, 6);
        let prev = Button::with_label("<");
        let next = Button::with_label(">");
        let title = Label::new(None);
        title.set_hexpand(true);
        let today_button = Button::with_label("Today");
        head.append(&prev);
        head.append(&title);
        head.append(&next);
        head.append(&today_button);

        let days = Grid::new();
        days.set_column_spacing(4);
        days.set_row_spacing(2);
        days.set_halign(Align::Center);

        let today_line = Label::new(None);
        today_line.set_halign(Align::Start);
        today_line.set_wrap(true);

        let options = GtkBox::new(Orientation::Horizontal, 6);
        let week_button = Button::new();
        let first_button = Button::new();
        options.append(&week_button);
        options.append(&first_button);

        // the focus timer: three lengths, then a typed one
        let timer_title = Label::new(Some("Focus timer"));
        timer_title.set_halign(Align::Start);
        let lengths = GtkBox::new(Orientation::Horizontal, 6);
        let mut starts = Vec::new();
        for minutes in focus::CHOICES {
            let button = Button::with_label(&format!("{minutes} min"));
            button.set_widget_name(&format!("clock-{minutes}"));
            lengths.append(&button);
            starts.push(button);
        }
        let own = Entry::new();
        own.set_placeholder_text(Some("min"));
        own.set_max_length(3);
        own.set_width_chars(4);
        let own_start = Button::with_label("Start");
        own.set_widget_name("clock-own");
        own_start.set_widget_name("clock-start");
        lengths.append(&own);
        lengths.append(&own_start);
        starts.push(own_start);

        let status_row = GtkBox::new(Orientation::Horizontal, 6);
        let status = Label::new(None);
        status.set_hexpand(true);
        status.set_halign(Align::Start);
        let stop = Button::with_label("Stop");
        stop.set_widget_name("clock-stop");
        status_row.append(&status);
        status_row.append(&stop);

        card.append(&head);
        card.append(&days);
        card.append(&today_line);
        card.append(&options);
        card.append(&timer_title);
        card.append(&lengths);
        card.append(&status_row);
        backdrop.append(&card);
        win.set_child(Some(&backdrop));

        let this = Rc::new(Self {
            win,
            card,
            css: panel::provider(),
            on_event,
            cursor: Cell::new(today()),
            choices: Cell::new(run::load_card_choices()),
            wheel: Cell::new(0.0),
            title,
            today_line,
            days,
            prev,
            next,
            today_button,
            week_button,
            first_button,
            starts,
            own,
            status,
            stop,
        });
        this.apply(look, bar_edge);
        this.wire(&backdrop);
        this.draw();
        this.refresh_timer();
        // a run that ran out while the shell was not running is told now
        if run::resume() {
            // a moment later: at start the notification service may not have its name yet
            let weak = Rc::downgrade(&this);
            glib::timeout_add_seconds_local_once(3, move || {
                if let Some(this) = weak.upgrade() {
                    this.tell_end();
                }
            });
        }
        this.start_ticking();
        this
    }

    /// Takes on the look of the preset, with the classes of the days, and stands in the corner by the bar's clock.
    pub fn apply(&self, look: &LookConfig, bar_edge: Edge) {
        self.card.set_halign(if bar_edge == Edge::Left { Align::Start } else { Align::End });
        self.card.set_valign(if bar_edge == Edge::Top { Align::Start } else { Align::End });
        self.css.load_from_string(&format!(
            "{}{}",
            panel::css(look, NAME),
            format!(
                "box.zohara-{NAME}-card label.clock-day {{ min-width: 26px; padding: 3px 0; }} \
                 box.zohara-{NAME}-card label.clock-today {{ background: {accent}; color: #ffffff; border-radius: 999px; }} \
                 box.zohara-{NAME}-card label.clock-cursor {{ outline: 1px solid rgba(127, 127, 127, 0.7); border-radius: 999px; }} \
                 box.zohara-{NAME}-card label.clock-other, box.zohara-{NAME}-card label.clock-week {{ opacity: 0.55; }}",
                accent = look.accent
            )
        ));
    }

    fn wire(self: &Rc<Self>, backdrop: &GtkBox) {
        // a click outside the card closes it
        let outside = GestureClick::new();
        {
            let weak = Rc::downgrade(self);
            let card = self.card.clone();
            let backdrop = backdrop.clone();
            outside.connect_pressed(move |_, _, x, y| {
                let Some(this) = weak.upgrade() else {
                    return;
                };
                let inside = card.compute_bounds(&backdrop).is_some_and(|b| {
                    b.contains_point(&gtk4::graphene::Point::new(x as f32, y as f32))
                });
                if !inside {
                    this.close();
                }
            });
        }
        backdrop.add_controller(outside);

        // the keys come first, so the arrows move the day whatever has the focus (but not the typed length)
        let keys = EventControllerKey::new();
        keys.set_propagation_phase(PropagationPhase::Capture);
        {
            let weak = Rc::downgrade(self);
            keys.connect_key_pressed(move |_, key, _, _| match weak.upgrade() {
                Some(this) => this.key(key),
                None => glib::Propagation::Proceed,
            });
        }
        self.win.add_controller(keys);

        let wheel = EventControllerScroll::new(EventControllerScrollFlags::VERTICAL);
        {
            let weak = Rc::downgrade(self);
            wheel.connect_scroll(move |c, _, dy| {
                if let Some(this) = weak.upgrade() {
                    // a touchpad gives points, a wheel gives notches
                    let points = c.unit() == gdk::ScrollUnit::Surface;
                    this.scrolled(if points { dy / POINTS_A_MONTH } else { dy });
                }
                glib::Propagation::Stop
            });
        }
        self.card.add_controller(wheel);

        self.on_press(&self.prev, |this| this.shift(-1));
        self.on_press(&self.next, |this| this.shift(1));
        self.on_press(&self.today_button, |this| this.move_to(today()));
        self.on_press(&self.week_button, |this| {
            let mut c = this.choices.get();
            c.week_numbers = !c.week_numbers;
            this.save_choices(c);
        });
        self.on_press(&self.first_button, |this| {
            let mut c = this.choices.get();
            c.first = c.first.next();
            this.save_choices(c);
        });
        for (i, button) in self.starts.iter().enumerate() {
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(this) = weak.upgrade() {
                    if i < focus::CHOICES.len() {
                        this.start_run(focus::CHOICES[i]);
                    } else {
                        this.start_typed();
                    }
                }
            });
        }
        {
            let weak = Rc::downgrade(self);
            self.own.connect_activate(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.start_typed();
                }
            });
        }
        self.on_press(&self.stop, |this| {
            if run::stop() {
                this.event("focus:stopped");
            }
            this.refresh_timer();
        });
    }

    /// Runs `action` on this card when the button is clicked.
    fn on_press(self: &Rc<Self>, button: &Button, action: fn(&Rc<Self>)) {
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                action(&this);
            }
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
        self.cursor.set(today());
        self.wheel.set(0.0);
        self.draw();
        self.status.set_text("");
        self.refresh_timer();
        // the arrows move the day from the start, not the length field used last time
        GtkWindowExt::set_focus(&self.win, None::<&gtk4::Widget>);
        self.win.present();
        self.event("clock:opened");
        self.tell_places();
    }

    /// For the tests: where the card and its timer's controls are, told once they have their places. Only with an
    /// event log.
    fn tell_places(self: &Rc<Self>) {
        if self.on_event.is_none() {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(400), move || {
            let Some(this) = weak.upgrade().filter(|this| this.win.is_visible()) else {
                return;
            };
            let mut found = Vec::new();
            panel::places(this.win.upcast_ref(), this.win.upcast_ref(), "clock-", &mut found);
            this.event(&format!("clock:at {}", found.join(" ")));
        });
    }

    pub fn close(&self) {
        if !self.win.is_visible() {
            return;
        }
        self.win.set_visible(false);
        self.event("clock:closed");
    }

    fn save_choices(self: &Rc<Self>, c: Choices) {
        self.choices.set(c);
        run::save_card_choices(c);
        self.draw();
    }

    fn move_to(self: &Rc<Self>, day: Day) {
        self.cursor.set(day);
        self.draw();
    }

    fn shift(self: &Rc<Self>, months: i32) {
        self.move_to(calendar::shift_month(self.cursor.get(), months));
    }

    fn scrolled(self: &Rc<Self>, dy: f64) {
        let total = self.wheel.get() + dy;
        if total.abs() < 1.0 {
            self.wheel.set(total);
            return;
        }
        let steps = total.trunc();
        self.wheel.set(total - steps);
        self.shift(steps as i32);
    }

    /// The keys of the card. True is "handled": the key is not passed on.
    fn key(self: &Rc<Self>, key: gdk::Key) -> glib::Propagation {
        if key == gdk::Key::Escape {
            self.close();
            return glib::Propagation::Stop;
        }
        // the typed length keeps its own keys
        // (the focus is on the field's inner text widget, so the field's own `has_focus` is never true)
        if GtkWindowExt::focus(&self.win).is_some_and(|f| f.is_ancestor(&self.own)) {
            return glib::Propagation::Proceed;
        }
        let cursor = self.cursor.get();
        let day = if key == gdk::Key::Left {
            cursor - 1
        } else if key == gdk::Key::Right {
            cursor + 1
        } else if key == gdk::Key::Up {
            cursor - 7
        } else if key == gdk::Key::Down {
            cursor + 7
        } else if key == gdk::Key::Page_Up {
            calendar::shift_month(cursor, -1)
        } else if key == gdk::Key::Page_Down {
            calendar::shift_month(cursor, 1)
        } else if key == gdk::Key::Home {
            today()
        } else {
            return glib::Propagation::Proceed;
        };
        self.move_to(day);
        glib::Propagation::Stop
    }

    /// Fills the card for the month of the cursor.
    fn draw(self: &Rc<Self>) {
        let cursor = self.cursor.get();
        let (year, month, _) = calendar::date_of(cursor);
        let choices = self.choices.get();
        let asked = (choices.first == calendar::FirstDay::Locale).then(run::locale_first_weekday).flatten();
        let first = asked.unwrap_or_else(|| choices.first.start(territory().as_deref()));
        let cells = calendar::grid(year, month, first);
        let today = today();
        let column = i32::from(choices.week_numbers);

        self.title.set_text(&name(month_start(cursor), "%B %Y"));
        self.today_line.set_text(&name(today, "%A, %-e %B %Y"));
        self.week_button.set_label(if choices.week_numbers { "Week numbers: on" } else { "Week numbers: off" });
        self.first_button.set_label(&format!("First day: {}", first_label(choices.first)));

        clear(&self.days);
        for (col, day) in cells[..7].iter().enumerate() {
            let label = Label::new(Some(&name(*day, "%a")));
            label.add_css_class("clock-week");
            self.days.attach(&label, col as i32 + column, 0, 1, 1);
        }
        for (row, week) in cells.chunks(7).enumerate() {
            let line = row as i32 + 1;
            if choices.week_numbers {
                let number = Label::new(Some(&calendar::row_week(week[0]).to_string()));
                number.add_css_class("clock-week");
                self.days.attach(&number, 0, line, 1, 1);
            }
            for (col, day) in week.iter().enumerate() {
                let label = Label::new(Some(&calendar::date_of(*day).2.to_string()));
                label.add_css_class("clock-day");
                if *day == today {
                    label.add_css_class("clock-today");
                }
                if *day == cursor {
                    label.add_css_class("clock-cursor");
                }
                if !calendar::in_month(*day, year, month) {
                    label.add_css_class("clock-other");
                }
                // a click on a day puts the cursor there
                let click = GestureClick::new();
                let weak = Rc::downgrade(self);
                let day = *day;
                click.connect_released(move |_, _, _, _| {
                    if let Some(this) = weak.upgrade() {
                        this.move_to(day);
                    }
                });
                label.add_controller(click);
                self.days.attach(&label, col as i32 + column, line, 1, 1);
            }
        }
    }

    fn start_run(self: &Rc<Self>, minutes: u32) {
        if run::start(minutes) {
            self.event(&format!("focus:started:{minutes}"));
        }
        self.refresh_timer();
        // the Stop button has a place only now
        self.tell_places();
    }

    /// The typed length, or a line that says what is wanted.
    fn start_typed(self: &Rc<Self>) {
        match focus::parse_minutes(&self.own.text()) {
            Some(minutes) => {
                self.own.set_text("");
                self.start_run(minutes);
            }
            None => self.status.set_text(&format!("Type 1 to {} minutes", focus::MOST_MINUTES)),
        }
    }

    /// Shows the run: its minutes left, or that none runs. A run blocks the lengths until it ends or is stopped.
    fn refresh_timer(&self) {
        let left = run::seconds_left();
        let running = left.is_some();
        match left {
            Some(seconds) => self.status.set_text(&format!("Focus: {} left", focus::minutes_text(seconds))),
            // what was said about a typed length stays until the card is opened again
            None if self.status.text().starts_with("Type ") => {}
            None => self.status.set_text("No focus run"),
        }
        for button in &self.starts {
            button.set_sensitive(!running);
        }
        self.own.set_sensitive(!running);
        self.stop.set_visible(running);
    }

    /// Once a second: a run that is up is ended and told, and the minutes left are kept current.
    fn start_ticking(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_secs(1), move || {
            let Some(this) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if run::tick() {
                this.tell_end();
                this.event("focus:ended");
            }
            this.refresh_timer();
            glib::ControlFlow::Continue
        });
    }

    /// The notice at the end of a run.
    fn tell_end(&self) {
        let Some(app) = gio::Application::default() else {
            return;
        };
        let notice = gio::Notification::new(focus::DONE_TITLE);
        notice.set_body(Some(focus::DONE_BODY));
        app.send_notification(Some("focus-timer"), &notice);
    }
}

/// The name of a first day in the card's button.
fn first_label(first: calendar::FirstDay) -> &'static str {
    match first {
        calendar::FirstDay::Locale => "from the locale",
        calendar::FirstDay::Monday => "Monday",
        calendar::FirstDay::Sunday => "Sunday",
        calendar::FirstDay::Saturday => "Saturday",
    }
}

