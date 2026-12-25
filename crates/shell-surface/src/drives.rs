//! USB drives and memory cards: a card by the bar with what is plugged in, Open and Eject; and a notification with the
//! same buttons when one is plugged in. Nothing is opened by itself. `shell_parts::udisks_bus` does the work.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::{Align, Application, Box as GtkBox, Button, Image, Label, Orientation, gio, glib, pango, prelude::*};
use notifications::{Center, Request};
use shell_model::{
    drives::{Drive, Volume, arrived, size_text},
    preset::{Edge, LookConfig},
};
use shell_parts::udisks_bus::Udisks;

use crate::{SurfaceEventCallback, card::{Card, clear}};

const NAME: &str = "drives";
const APP: &str = "Drives";
const ICON: &str = "drive-removable-media";

pub struct DrivesPanel {
    card: Rc<Card>,
    disks: Udisks,
    center: Rc<Center>,
    on_event: Option<SurfaceEventCallback>,
    /// What went wrong last, or that a drive can be pulled out.
    note: RefCell<Option<String>>,
    /// The drives a notification was made for, or that were there at the start. None before the first reading.
    known: RefCell<Option<Vec<String>>>,
    /// The notifications of the drives that are there: a drive's path, the notification.
    told: RefCell<Vec<(String, u32)>>,
}

impl DrivesPanel {
    pub fn new(app: &Application, look: &LookConfig, bar_edge: Edge, center: Rc<Center>, on_event: Option<SurfaceEventCallback>) -> Rc<Self> {
        let card = Card::new(app, NAME);
        card.card.set_width_request(360);
        let this = Rc::new(Self {
            card,
            disks: Udisks::start(),
            center,
            on_event,
            note: RefCell::default(),
            known: RefCell::default(),
            told: RefCell::default(),
        });
        this.apply(look, bar_edge);
        let weak = Rc::downgrade(&this);
        this.card.on_leave(move || {
            if let Some(this) = weak.upgrade() {
                this.close();
            }
        });
        let weak = Rc::downgrade(&this);
        this.disks.on_change(move || {
            if let Some(this) = weak.upgrade() {
                this.changed();
            }
        });
        this
    }

    /// Takes on the look of the preset, and stands by the bar's end.
    pub fn apply(&self, look: &LookConfig, bar_edge: Edge) {
        self.card.look(look, "box.zohara-drives-card label.about { opacity: 0.7; }");
        let card = &self.card.card;
        card.set_halign(Align::End);
        card.set_valign(if matches!(bar_edge, Edge::Top) { Align::Start } else { Align::End });
        card.set_margin_top(8);
        card.set_margin_bottom(8);
        card.set_margin_start(8);
        card.set_margin_end(8);
    }

    fn event(&self, what: &str) {
        if let Some(cb) = &self.on_event {
            cb(what);
        }
    }

    /// Whether anything is plugged in that can be ejected.
    pub fn any(&self) -> bool {
        !self.disks.drives().is_empty()
    }

    pub fn toggle(self: &Rc<Self>) {
        if self.card.win.is_visible() { self.close() } else { self.open() }
    }

    pub fn open(self: &Rc<Self>) {
        *self.note.borrow_mut() = None;
        self.draw();
        self.card.win.present();
        self.event("drives:opened");
    }

    pub fn close(&self) {
        if self.card.win.is_visible() {
            self.card.win.set_visible(false);
            self.event("drives:closed");
        }
    }

    fn changed(self: &Rc<Self>) {
        let now = self.disks.drives();
        self.event(&format!("drives:now:{}", now.len()));
        // a drive that is gone takes its notification with it: its buttons would do nothing
        let gone: Vec<u32> = {
            let mut told = self.told.borrow_mut();
            let (there, gone): (Vec<_>, Vec<_>) = told.drain(..).partition(|(path, _)| now.iter().any(|d| d.path == *path));
            *told = there;
            gone.into_iter().map(|(_, id)| id).collect()
        };
        for id in gone {
            self.center.dismiss(id);
        }
        if self.disks.ready() {
            let first = self.known.borrow().is_none();
            let new = arrived(self.known.borrow_mut().get_or_insert_with(Vec::new), &now);
            // those that were in at the start are no news
            if !first {
                for drive in &new {
                    self.tell(drive);
                }
            }
        }
        if self.card.win.is_visible() {
            self.draw();
        }
    }

    /// The notification of a drive that was plugged in.
    fn tell(self: &Rc<Self>, drive: &Drive) {
        let only = drive.only_volume().map(|v| v.path.clone());
        // with several volumes, or a locked one, the card is where to choose
        let mut actions = vec![if only.is_some() { "open" } else { "show" }, if only.is_some() { "Open" } else { "Show" }];
        actions.extend(["eject", "Eject"]);
        let about = drive.about();
        let request = Request { app: APP, icon: ICON, summary: &drive.name, body: &about, actions, urgency: 1, timeout: -1, ..Default::default() };
        let (weak, path) = (Rc::downgrade(self), drive.path.clone());
        let popup = !self.center.quiet_on();
        let id = self.center.post_own(&request, popup, Rc::new(move |id, key| {
            let Some(this) = weak.upgrade() else { return };
            match (key, &only) {
                ("open", Some(volume)) => {
                    this.center.dismiss(id);
                    this.open_volume(volume);
                }
                ("eject", _) => this.eject(&path),
                _ => {
                    this.center.dismiss(id);
                    this.open();
                }
            }
        }));
        self.told.borrow_mut().push((drive.path.clone(), id));
        self.event("drives:told");
    }

    /// A line of the shell's own in the notifications.
    fn say(&self, summary: &str, body: &str) {
        let request = Request { app: APP, icon: ICON, summary, body, urgency: 1, timeout: -1, ..Default::default() };
        self.center.post_own(&request, !self.center.quiet_on(), Rc::new(|_, _| {}));
    }

    /// What came of a press: on the card while it is open, else as a notification.
    fn result(self: &Rc<Self>, summary: &str, body: &str) {
        if self.card.win.is_visible() {
            *self.note.borrow_mut() = Some(format!("{summary}\n{body}"));
            self.draw();
        } else {
            self.say(summary, body);
        }
    }

    fn open_volume(self: &Rc<Self>, volume: &str) {
        let weak = Rc::downgrade(self);
        self.disks.open(volume, move |opened| {
            let Some(this) = weak.upgrade() else { return };
            match opened {
                Ok(folder) => {
                    this.event("drives:open:done");
                    this.close();
                    this.show_folder(folder);
                }
                Err(why) => {
                    this.event("drives:open:failed");
                    this.result("The drive was not opened", &why);
                }
            }
        });
    }

    /// In the file manager, off the thread that draws.
    fn show_folder(self: &Rc<Self>, folder: PathBuf) {
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let shown = folder.clone();
            let done = gio::spawn_blocking(move || shell_services::shot::open(&shown)).await.unwrap_or(false);
            if let (false, Some(this)) = (done, weak.upgrade()) {
                this.say("No file manager could be started", &format!("The drive is open at {}", folder.display()));
            }
        });
    }

    fn eject(self: &Rc<Self>, drive: &str) {
        let name = self.disks.drives().iter().find(|d| d.path == drive).map_or_else(|| "The drive".to_owned(), |d| d.name.clone());
        let weak = Rc::downgrade(self);
        self.event("drives:eject:asked");
        self.disks.eject(drive, move |done| {
            let Some(this) = weak.upgrade() else { return };
            match done {
                Ok(()) => {
                    this.event("drives:eject:done");
                    this.result(&format!("{name} can be pulled out"), "Everything on it is saved and closed.");
                }
                Err(why) => {
                    this.event("drives:eject:failed");
                    this.result(&format!("{name} was not ejected"), &why);
                }
            }
        });
    }

    fn draw(self: &Rc<Self>) {
        let card = &self.card.card;
        clear(card);
        let title = Label::new(Some("USB drives"));
        title.add_css_class("title-4");
        title.set_xalign(0.0);
        card.append(&title);
        if let Some(note) = self.note.borrow().as_deref() {
            card.append(&line(note, false));
        }
        let drives = self.disks.drives();
        if drives.is_empty() {
            let none = if self.disks.missing() { "Drives cannot be listed: the program udisks2 is not there." } else { "No USB drive or memory card is plugged in." };
            card.append(&line(none, true));
        }
        for drive in &drives {
            card.append(&self.drive(drive));
        }
    }

    fn drive(self: &Rc<Self>, drive: &Drive) -> GtkBox {
        let out = GtkBox::new(Orientation::Vertical, 6);
        let head = GtkBox::new(Orientation::Horizontal, 8);
        head.append(&Image::from_icon_name(ICON));
        let words = GtkBox::new(Orientation::Vertical, 0);
        words.set_hexpand(true);
        words.append(&line(&drive.name, false));
        let ejecting = self.disks.is_ejecting(&drive.path);
        words.append(&line(&if ejecting { "Saving what is left. Leave it in...".to_owned() } else { size_text(drive.size) }, true));
        head.append(&words);
        let eject = Button::with_label("Eject");
        eject.set_valign(Align::Center);
        eject.set_sensitive(!ejecting);
        let (weak, path) = (Rc::downgrade(self), drive.path.clone());
        eject.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.eject(&path);
            }
        });
        head.append(&eject);
        out.append(&head);
        for volume in &drive.volumes {
            out.append(&self.volume(volume, ejecting));
        }
        if drive.volumes.is_empty() {
            out.append(&line("There is nothing on it that can be opened.", true));
        }
        out
    }

    fn volume(self: &Rc<Self>, volume: &Volume, ejecting: bool) -> GtkBox {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.set_margin_start(24);
        let words = GtkBox::new(Orientation::Vertical, 0);
        words.set_hexpand(true);
        words.append(&line(&volume.name, false));
        let about = match volume.mounts.first() {
            _ if volume.locked => "Encrypted. Unlock it in the file manager.".to_owned(),
            Some(folder) => format!("{}, open at {folder}", size_text(volume.size)),
            None => size_text(volume.size),
        };
        words.append(&line(&about, true));
        row.append(&words);
        if !volume.locked {
            let open = Button::with_label("Open");
            open.set_valign(Align::Center);
            open.set_sensitive(!ejecting);
            let (weak, path) = (Rc::downgrade(self), volume.path.clone());
            open.connect_clicked(move |button| {
                if let Some(this) = weak.upgrade() {
                    // the disk may be checked first: a second press would open it twice
                    button.set_sensitive(false);
                    this.open_volume(&path);
                }
            });
            row.append(&open);
        }
        row
    }
}

/// A label with words that may be long; `about` ones are paler.
fn line(text: &str, about: bool) -> Label {
    let label = Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(pango::WrapMode::WordChar);
    label.set_max_width_chars(36);
    if about {
        label.add_css_class("about");
    }
    label
}
