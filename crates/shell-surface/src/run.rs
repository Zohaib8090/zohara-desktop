//! The small box for running a command (`zohara-shell --run`, Super+R in the Zohara session).

use std::process::{Command, Stdio};

use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, CssProvider, Entry, EventControllerKey, Label,
    Orientation, gdk, glib, prelude::*,
};
use gtk4_layer_shell::{KeyboardMode, Layer, LayerShell};

/// Shows the box and returns once it is closed: Enter runs what was typed, Escape gives up.
pub fn run_dialog() {
    // one at a time: a second Super+R finds the first and leaves
    let app = Application::builder()
        .application_id("os.zohara.shell.Run")
        .build();
    app.connect_activate(|app| {
        if let Some(open) = app.windows().first() {
            open.present();
        } else {
            build(app);
        }
    });
    app.run_with_args::<&str>(&[]);
}

fn build(app: &Application) {
    let win = ApplicationWindow::builder().application(app).build();
    win.init_layer_shell();
    win.set_namespace(Some("zohara-run"));
    win.set_layer(Layer::Overlay);
    win.set_keyboard_mode(KeyboardMode::Exclusive);
    win.add_css_class("zohara-run");

    let css = CssProvider::new();
    css.load_from_string(
        "window.zohara-run { background: transparent; } \
         box.zohara-run-card { background: rgba(32, 32, 40, 0.97); color: #ffffff; \
         border-radius: 12px; padding: 14px; border: 1px solid rgba(255, 255, 255, 0.10); }",
    );
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let card = GtkBox::new(Orientation::Vertical, 8);
    card.add_css_class("zohara-run-card");
    let title = Label::new(Some("Run a command"));
    title.set_xalign(0.0);
    let entry = Entry::new();
    entry.set_width_request(360);
    card.append(&title);
    card.append(&entry);
    win.set_child(Some(&card));

    let close = win.clone();
    entry.connect_activate(move |entry| {
        let typed = entry.text();
        if !typed.trim().is_empty() {
            start(&typed);
        }
        close.close();
    });
    let keys = EventControllerKey::new();
    keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let close = win.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            close.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    win.add_controller(keys);
    win.present();
    entry.grab_focus();
}

/// Runs what it is given and stays until it ends: `pkexec` refuses to work for a program whose parent is gone.
const KEEP_PARENT: &str = "sh -c \"$1\"; exit $?";

/// Through the shell, so that arguments and `~` work as in a terminal; in a session of its own, so it lives on.
fn start(typed: &str) {
    let spawned = Command::new("setsid")
        .args(["--fork", "sh", "-c", KEEP_PARENT, "sh", typed])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if let Err(error) = spawned {
        eprintln!("zohara-shell: could not run it: {error}");
    }
}
