//! The administrator password dialog: a dimmed screen with one card in the middle, for polkit's request (see
//! `shell_parts::polkit_bus`). It takes the keyboard exclusively, so typed keys reach nothing else while it is up. The
//! message, the action and the details are plain text as polkit sent them. Allow does nothing for half a second after
//! the dialog shows. Escape means "not now" and cancels the request. The password is read from the field once, sent to
//! the answer, and the field is emptied. The window's namespace is left out of pictures (`shots::left_out`).

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, DropDown, Entry, EventControllerKey, Expander,
    InputPurpose, Label, Orientation, ToggleButton, gdk, glib, prelude::*,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use shell_model::polkit::ALLOW_WAIT_MS;
use shell_parts::polkit_bus::Asked;

/// The layer-shell name of the dialog; pictures leave it out.
pub const NAMESPACE: &str = "zohara-admin";

/// The width of the card, in points (the power menu's width is a fixed one too).
const CARD_WIDTH: i32 = 440;

/// What the dialog sends back.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    /// the person allowed the request, for this user (id) and with this password
    Allow { uid: u32, password: Vec<u8> },
    /// an answer to a question polkit's helper asked
    Reply(Vec<u8>),
    /// no, or Escape
    Cancel,
}

/// What the field is for at the moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// the password of the user chosen, for the request
    Password,
    /// a question of the helper; a hidden one is answered in dots
    Question { hidden: bool },
}

pub struct AdminDialog {
    win: ApplicationWindow,
    title: Label,
    message: Label,
    details: GtkBox,
    users: DropDown,
    /// the user ids in the order of the drop-down
    uids: RefCell<Vec<u32>>,
    field: Entry,
    show: ToggleButton,
    say: Label,
    allow: Button,
    cancel: Button,
    mode: Cell<Mode>,
    /// counts the requests shown, so that a late timer does not enable the wrong one
    serial: Cell<u64>,
    on_answer: Rc<dyn Fn(Answer)>,
}

impl AdminDialog {
    pub fn new(app: &Application, on_answer: Rc<dyn Fn(Answer)>) -> Rc<Self> {
        let win = ApplicationWindow::builder().application(app).build();
        win.init_layer_shell();
        win.set_namespace(Some(NAMESPACE));
        win.set_layer(Layer::Overlay);
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            win.set_anchor(edge, true);
        }
        win.set_keyboard_mode(KeyboardMode::Exclusive);
        // the whole screen is dimmed, the bars' room too
        win.set_exclusive_zone(-1);
        win.add_css_class("zohara-admin");
        win.set_visible(false);

        let css = CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(&display, &css, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
        css.load_from_string(CSS);

        let card = GtkBox::new(Orientation::Vertical, 10);
        card.add_css_class("zohara-admin-card");
        card.set_width_request(CARD_WIDTH);
        card.set_halign(Align::Center);
        card.set_valign(Align::Center);
        // a vertical box gives a child only its own height without this, and the card would stand at the top
        card.set_vexpand(true);

        let title = Label::new(Some("Authentication is required"));
        title.add_css_class("zohara-admin-title");
        title.set_halign(Align::Start);
        title.set_wrap(true);
        let message = Label::new(None);
        message.set_halign(Align::Start);
        wrap(&message);

        let details = GtkBox::new(Orientation::Vertical, 4);
        let expander = Expander::new(Some("Details"));
        expander.set_child(Some(&details));

        let users = DropDown::from_strings(&[] as &[&str]);
        users.set_halign(Align::Start);
        let user_row = labelled("Sign in as", &users);

        let field = Entry::new();
        field.set_visibility(false);
        field.set_input_purpose(InputPurpose::Password);
        field.set_placeholder_text(Some("Password"));
        field.set_hexpand(true);
        let show = ToggleButton::with_label("Show");
        let secret = GtkBox::new(Orientation::Horizontal, 6);
        secret.append(&field);
        secret.append(&show);

        let say = Label::new(None);
        say.add_css_class("zohara-admin-say");
        say.set_halign(Align::Start);
        wrap(&say);

        let cancel = Button::with_label("Cancel");
        let allow = Button::with_label("Allow");
        allow.add_css_class("suggested-action");
        allow.set_sensitive(false);
        let buttons = GtkBox::new(Orientation::Horizontal, 8);
        buttons.set_halign(Align::End);
        buttons.append(&cancel);
        buttons.append(&allow);

        card.append(&title);
        card.append(&message);
        card.append(&expander);
        card.append(&user_row);
        card.append(&secret);
        card.append(&say);
        card.append(&buttons);
        let backdrop = GtkBox::new(Orientation::Vertical, 0);
        backdrop.append(&card);
        win.set_child(Some(&backdrop));

        let this = Rc::new(Self {
            win,
            title,
            message,
            details,
            users,
            uids: RefCell::default(),
            field,
            show,
            say,
            allow,
            cancel,
            mode: Cell::new(Mode::Password),
            serial: Cell::new(0),
            on_answer,
        });
        this.connect();
        this
    }

    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.allow.connect_clicked({
            let weak = weak.clone();
            move |_| with(&weak, |this| this.allow_pressed())
        });
        self.cancel.connect_clicked({
            let weak = weak.clone();
            move |_| with(&weak, |this| this.answer(Answer::Cancel))
        });
        self.field.connect_activate({
            let weak = weak.clone();
            move |_| with(&weak, |this| this.allow_pressed())
        });
        self.show.connect_toggled({
            let weak = weak.clone();
            move |button| with(&weak, |this| this.field.set_visibility(button.is_active()))
        });
        let keys = EventControllerKey::new();
        let escape = weak;
        keys.connect_key_pressed(move |_, key, _, _| match escape.upgrade() {
            Some(this) if key == gdk::Key::Escape => {
                this.answer(Answer::Cancel);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
        self.win.add_controller(keys);
        // the compositor closes the surface when its screen goes: that is a no, and the window is kept for the next
        // request
        let weak = Rc::downgrade(self);
        self.win.connect_close_request(move |_| {
            if let Some(this) = weak.upgrade() {
                this.hide();
                this.answer(Answer::Cancel);
            }
            glib::Propagation::Stop
        });
    }

    /// A request is on the screen: the person's user is chosen, the field asks for the password, Allow waits a moment.
    pub fn show_request(self: &Rc<Self>, asked: &Asked) {
        self.mode.set(Mode::Password);
        // the last request's "Show", or a shown question, must not show this password
        self.show.set_active(false);
        self.field.set_visibility(false);
        self.title.set_text("Authentication is required");
        self.message.set_text(if asked.message.is_empty() { "An administrator password is needed." } else { &asked.message });
        self.fill_details(asked);
        let names: Vec<&str> = asked.users.iter().map(|(_, name)| name.as_str()).collect();
        let model = gtk4::StringList::new(&names);
        self.users.set_model(Some(&model));
        *self.uids.borrow_mut() = asked.users.iter().map(|(uid, _)| *uid).collect();
        let at = asked.pick.and_then(|pick| asked.users.iter().position(|(uid, _)| *uid == pick)).unwrap_or(0);
        self.users.set_selected(at as u32);
        self.users.set_sensitive(asked.users.len() > 1);
        self.field.set_text("");
        self.field.set_placeholder_text(Some("Password"));
        self.allow.set_label("Allow");
        self.say.set_text("");
        self.start_allow_timer();
        self.show_window();
    }

    /// The helper asks something: its question is the label, and the answer goes back the same way.
    pub fn show_question(self: &Rc<Self>, hidden: bool, text: &str) {
        self.mode.set(Mode::Question { hidden });
        self.field.set_text("");
        self.show.set_visible(hidden);
        self.field.set_visibility(!hidden || self.show.is_active());
        self.field.set_placeholder_text(Some(if text.is_empty() { "Answer" } else { text }));
        self.users.set_sensitive(false);
        self.allow.set_label("Send");
        self.allow.set_sensitive(true);
        self.field.set_editable(true);
        self.say.set_text("");
        self.show_window();
    }

    /// The password was not right: the field asks for it again, whatever the helper asked last.
    pub fn retry(&self, text: &str) {
        self.mode.set(Mode::Password);
        self.show.set_active(false);
        self.show.set_visible(true);
        self.field.set_visibility(false);
        self.field.set_text("");
        self.field.set_placeholder_text(Some("Password"));
        self.users.set_sensitive(self.uids.borrow().len() > 1);
        self.allow.set_label("Allow");
        self.allow.set_sensitive(true);
        self.field.set_editable(true);
        // what the helper said (a locked account, say) is kept above ours
        let before = self.say.text();
        let both = if before.is_empty() { text.to_owned() } else { format!("{before}\n{text}") };
        self.say.set_text(&both);
        self.field.grab_focus();
    }

    /// A message from the helper, under the field. The field keeps what was typed.
    pub fn say(&self, text: &str) {
        self.say.set_text(text);
    }

    /// Takes the dialog away. Its field is emptied first.
    pub fn hide(&self) {
        self.field.set_text("");
        self.serial.set(self.serial.get() + 1);
        self.win.set_visible(false);
    }

    fn show_window(&self) {
        self.show.set_visible(matches!(self.mode.get(), Mode::Password | Mode::Question { hidden: true }));
        self.win.set_visible(true);
        self.win.present();
        self.field.grab_focus();
    }

    fn fill_details(&self, asked: &Asked) {
        while let Some(child) = self.details.first_child() {
            self.details.remove(&child);
        }
        let action = Label::new(Some(&format!("Action: {}", asked.action)));
        action.set_halign(Align::Start);
        wrap(&action);
        self.details.append(&action);
        for (key, value) in &asked.details {
            let line = Label::new(Some(&format!("{key}: {value}")));
            line.set_halign(Align::Start);
            wrap(&line);
            line.set_selectable(true);
            self.details.append(&line);
        }
    }

    /// Allow waits for `ALLOW_WAIT_MS` after a request shows, and the field takes no text: keys meant for another window
    /// do not land in it, and a key held down from before does not pass. A timer that
    /// is older than the request (or than a hide) does nothing.
    fn start_allow_timer(self: &Rc<Self>) {
        self.allow.set_sensitive(false);
        self.field.set_editable(false);
        self.serial.set(self.serial.get() + 1);
        let (serial, weak) = (self.serial.get(), Rc::downgrade(self));
        glib::timeout_add_local_once(Duration::from_millis(ALLOW_WAIT_MS), move || {
            with(&weak, |this| {
                if this.serial.get() == serial {
                    this.allow.set_sensitive(true);
                    this.field.set_editable(true);
                }
            })
        });
    }

    fn allow_pressed(&self) {
        if !self.allow.is_sensitive() {
            return;
        }
        match self.mode.get() {
            Mode::Password => {
                let uid = self.uids.borrow().get(self.users.selected() as usize).copied();
                let Some(uid) = uid else {
                    return self.say.set_text("No user is chosen.");
                };
                let password = self.take_field();
                // what the helper said before is of the attempt before
                self.say.set_text("");
                self.answer(Answer::Allow { uid, password });
            }
            Mode::Question { .. } => {
                let answer = self.take_field();
                self.answer(Answer::Reply(answer));
            }
        }
    }

    /// The field's text as bytes, emptied. The copy held by the toolkit is not wiped; only ours is.
    fn take_field(&self) -> Vec<u8> {
        let text = self.field.text();
        let bytes = text.as_bytes().to_vec();
        self.field.set_text("");
        bytes
    }

    fn answer(&self, answer: Answer) {
        (self.on_answer)(answer);
    }
}

/// Long text wraps inside the card, a long path too; it does not make the card as wide as the screen.
fn wrap(label: &Label) {
    label.set_wrap(true);
    label.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    label.set_max_width_chars(40);
    label.set_xalign(0.0);
}

/// Runs `f` on the dialog, if it still lives.
fn with(weak: &std::rc::Weak<AdminDialog>, f: impl FnOnce(&AdminDialog)) {
    if let Some(this) = weak.upgrade() {
        f(&this);
    }
}

/// A row of a caption and a control.
fn labelled(caption: &str, control: &impl IsA<gtk4::Widget>) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 8);
    let text = Label::new(Some(caption));
    text.add_css_class("zohara-admin-caption");
    row.append(&text);
    row.append(control);
    row
}

const CSS: &str = "window.zohara-admin { background-color: rgba(0, 0, 0, 0.55); } \
    box.zohara-admin-card { background-color: @theme_bg_color; color: @theme_fg_color; border-radius: 12px; \
      padding: 18px; border: 1px solid rgba(127, 127, 127, 0.35); } \
    label.zohara-admin-title { font-weight: bold; font-size: 1.15em; } \
    label.zohara-admin-say { color: #c01c28; }";
