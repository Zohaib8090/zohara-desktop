//! Tells the person when a settings file cannot be used: the compositor's (`compositor.toml`, which it reports in a file
//! of its own) and the shell's (`desktop.toml`). A notification with a button that opens the file; it goes by itself once
//! the file is right again.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk4::{gio, glib};
use notifications::{Center, Request};
use shell_model::settings_notice::{Trouble, parse};

const LOOK: Duration = Duration::from_secs(1);

/// The notification of one settings file: at most one at a time.
pub struct Teller {
    center: Rc<Center>,
    log: Option<Rc<dyn Fn(&str)>>,
    shown: Cell<Option<u32>>,
    said: RefCell<Option<Trouble>>,
}

impl Teller {
    pub fn new(center: Rc<Center>, log: Option<Rc<dyn Fn(&str)>>) -> Rc<Self> {
        Rc::new(Self { center, log, shown: Cell::new(None), said: RefCell::default() })
    }

    /// Says what is wrong now, or takes the notification away when nothing is.
    pub fn tell(&self, now: Option<Trouble>) {
        if *self.said.borrow() == now {
            return;
        }
        if let Some(old) = self.shown.take() {
            self.center.dismiss(old);
        }
        if let Some(trouble) = &now {
            let (summary, body) = trouble.words();
            let request = Request {
                app: "Zohara settings",
                icon: "dialog-warning",
                summary: &summary,
                body: &body,
                actions: vec!["open", "Open the file"],
                // a refused file stays on the screen until it is dealt with
                urgency: if trouble.refused { 2 } else { 1 },
                timeout: -1,
                ..Default::default()
            };
            let path = PathBuf::from(&trouble.path);
            // also in do not disturb: the person has just changed the file
            let id = self.center.post_own(&request, true, Rc::new(move |_, _| open(path.clone())));
            self.shown.set(Some(id));
        }
        if let Some(log) = &self.log {
            log(match &now {
                None => "settings:fine",
                Some(t) if t.refused => "settings:refused",
                Some(_) => "settings:partly",
            });
        }
        *self.said.borrow_mut() = now;
    }

    /// The shell's own file: why it is not used, if it is not.
    pub fn tell_own(&self, path: &Path, wrong: Option<String>) {
        self.tell(wrong.map(|why| Trouble { refused: true, path: path.display().to_string(), why }));
    }
}

/// In the program for text files, off the thread that draws.
fn open(path: PathBuf) {
    glib::spawn_future_local(async move {
        let _ = gio::spawn_blocking(move || shell_services::shot::open(&path)).await;
    });
}

/// Follows what the compositor says about its file, for as long as the shell runs.
pub fn watch(teller: Rc<Teller>) {
    let look = move || {
        if let Some(text) = shell_services::control::settings_notice() {
            teller.tell(parse(&text));
        }
    };
    look();
    glib::timeout_add_local(LOOK, move || {
        look();
        glib::ControlFlow::Continue
    });
}
