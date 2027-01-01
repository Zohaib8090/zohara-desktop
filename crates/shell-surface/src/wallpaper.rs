//! The window that chooses the wallpaper (`zohara-shell --wallpaper`, and "Change wallpaper" in the desktop's menu): the
//! picture, how it lies on the screen, and for which screen. Each choice is seen at once: the compositor is asked over
//! its control socket and keeps the choice (`session/wallpaper_choice.rs` there).

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, DropDown, FileDialog, FileFilter, Label, Orientation, gdk, gio, pango,
    prelude::*,
};
use shell_services::control::{self, WALLPAPER_FITS};

/// The compositor has answered a request by then.
const SETTLE: Duration = Duration::from_millis(400);
/// When to look whether a new picture was taken: reading a large one takes a while.
const LOOKS: [u32; 3] = [1, 5, 20];

/// Shows the window and returns once it is closed.
pub fn choose() {
    // one at a time: a second one finds the first and leaves
    let app = Application::builder().application_id("os.zohara.shell.Wallpaper").build();
    app.connect_activate(|app| match app.windows().first() {
        Some(open) => open.present(),
        None => build(app),
    });
    app.run_with_args::<&str>(&[]);
}

/// The connectors of the screens, in GTK's order.
fn screens() -> Vec<String> {
    let Some(display) = gdk::Display::default() else { return Vec::new() };
    let monitors = display.monitors();
    (0..monitors.n_items())
        .filter_map(|i| monitors.item(i).and_downcast::<gdk::Monitor>())
        .filter_map(|m| m.connector().map(|c| c.to_string()))
        .collect()
}

/// The screen a place in the list stands for: the first is every screen.
fn screen_at(screens: &[String], place: u32) -> Option<&str> {
    screens.get((place as usize).checked_sub(1)?).map(String::as_str)
}

fn row(name: &str, what: &impl IsA<gtk4::Widget>) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 12);
    let label = Label::new(Some(name));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    row.append(&label);
    row.append(what);
    row
}

struct Window {
    win: ApplicationWindow,
    screens: Vec<String>,
    screen: DropDown,
    fit: DropDown,
    note: Label,
    /// The folder the last picture came from.
    folder: RefCell<Option<PathBuf>>,
    /// The lists are being set by the window and not by the person.
    quiet: Cell<bool>,
    /// Counts the choices made, so that a look at an earlier one says nothing about a later one.
    choices: Cell<u32>,
}

impl Window {
    fn say(&self, done: bool, words: &str) {
        self.note.set_text(if done { words } else { "This works in the Zohara session only." });
    }

    fn chosen_screen(&self) -> Option<&str> {
        screen_at(&self.screens, self.screen.selected())
    }

    fn chosen_fit(&self) -> Option<&'static str> {
        WALLPAPER_FITS.get(self.fit.selected() as usize).map(|(word, _)| *word)
    }

    /// Shows how it is now on the screen that is chosen (the first one, when every screen is).
    fn show_now(&self) {
        let all = control::wallpapers();
        let now = match self.chosen_screen() {
            Some(name) => all.iter().find(|w| w.screen == name),
            None => all.first(),
        };
        self.quiet.set(true);
        self.fit.set_selected(now.map_or(0, |w| w.fit as u32));
        self.quiet.set(false);
        let name = now.map(|w| w.picture.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_owned());
        self.note.set_text(&name.map_or_else(|| "No picture is chosen.".to_owned(), |n| format!("Now: {n}")));
    }

    fn take(self: &Rc<Self>, picture: &Path) {
        *self.folder.borrow_mut() = picture.parent().map(Path::to_path_buf);
        let done = control::set_wallpaper(self.chosen_screen(), self.chosen_fit(), Some(picture));
        let name = picture.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.say(done, &format!("Chosen: {name}"));
        if !done {
            return;
        }
        // the compositor takes back a picture it cannot read, and then no screen is listed with it
        let (path, choice) = (picture.to_string_lossy().trim().to_owned(), self.another_choice());
        for times in LOOKS {
            let (this, path, name) = (Rc::clone(self), path.clone(), name.clone());
            gtk4::glib::timeout_add_local_once(SETTLE * times, move || {
                if this.choices.get() == choice && !control::wallpapers().iter().any(|w| w.picture == path) {
                    this.note.set_text(&format!("{name} cannot be read as a picture or video."));
                }
            });
        }
    }

    fn another_choice(&self) -> u32 {
        self.choices.set(self.choices.get().wrapping_add(1));
        self.choices.get()
    }
}

fn build(app: &Application) {
    let win = ApplicationWindow::builder().application(app).title("Wallpaper").default_width(420).resizable(false).build();
    let body = GtkBox::new(Orientation::Vertical, 14);
    body.set_margin_top(18);
    body.set_margin_bottom(18);
    body.set_margin_start(18);
    body.set_margin_end(18);
    let picture = Button::with_label("Choose...");
    let words: Vec<&str> = WALLPAPER_FITS.iter().map(|(_, words)| *words).collect();
    let fit = DropDown::from_strings(&words);
    let screens = screens();
    let names: Vec<&str> = std::iter::once("Every screen").chain(screens.iter().map(String::as_str)).collect();
    let screen = DropDown::from_strings(&names);
    let note = Label::new(None);
    note.set_xalign(0.0);
    note.set_wrap(true);
    note.set_wrap_mode(pango::WrapMode::WordChar);
    note.set_max_width_chars(44);
    let reset = Button::with_label("Back to the usual wallpaper");
    reset.set_halign(Align::Start);

    body.append(&row("Picture", &picture));
    body.append(&row("Placement", &fit));
    let screen_row = row("Screen", &screen);
    screen_row.set_visible(screens.len() > 1);
    body.append(&screen_row);
    body.append(&note);
    body.append(&reset);
    win.set_child(Some(&body));

    let this = Rc::new(Window { win, screens, screen, fit, note, folder: RefCell::default(), quiet: Cell::new(false), choices: Cell::new(0) });
    {
        let this = Rc::clone(&this);
        picture.connect_clicked(move |_| ask(&this));
    }
    {
        let of = Rc::clone(&this);
        this.fit.connect_selected_notify(move |_| {
            if !of.quiet.get() {
                of.another_choice();
                let done = control::set_wallpaper(of.chosen_screen(), of.chosen_fit(), None);
                of.say(done, "Seen on the screen now.");
            }
        });
    }
    {
        let this = Rc::clone(&this);
        reset.connect_clicked(move |_| {
            this.another_choice();
            let done = control::reset_wallpaper();
            this.say(done, "The settings file's wallpaper is used again, or else Plasma's.");
            if done {
                // once the compositor has done it
                let this = Rc::clone(&this);
                gtk4::glib::timeout_add_local_once(SETTLE, move || this.show_now());
            }
        });
    }
    {
        let of = Rc::clone(&this);
        this.screen.connect_selected_notify(move |_| of.show_now());
    }
    this.show_now();
    this.win.present();
    picture.grab_focus();
}

/// The file chooser, with the pictures the compositor can show.
fn ask(this: &Rc<Window>) {
    let pictures = FileFilter::new();
    pictures.set_name(Some("Pictures and videos"));
    for kind in ["image/png", "image/jpeg", "image/gif", "video/mp4", "video/webm", "video/x-matroska", "video/quicktime"] {
        pictures.add_mime_type(kind);
    }
    let filters = gio::ListStore::new::<FileFilter>();
    filters.append(&pictures);
    let dialog = FileDialog::builder().title("Choose a wallpaper").modal(true).filters(&filters).build();
    let folder = this.folder.borrow().clone().or_else(|| gtk4::glib::user_special_dir(gtk4::glib::UserDirectory::Pictures));
    if let Some(folder) = folder {
        dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
    }
    let of = Rc::clone(this);
    dialog.open(Some(&this.win), gio::Cancellable::NONE, move |got| {
        // given up: nothing changes
        let Ok(file) = got else { return };
        match file.path() {
            Some(path) => of.take(&path),
            None => of.note.set_text("Only a picture on this computer can be the wallpaper."),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_place_is_every_screen() {
        let screens = vec!["eDP-1".to_owned(), "HDMI-A-1".to_owned()];
        assert_eq!(screen_at(&screens, 0), None);
        assert_eq!(screen_at(&screens, 2), Some("HDMI-A-1"));
        assert_eq!(screen_at(&screens, 9), None);
    }
}
