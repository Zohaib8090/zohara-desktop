//! The small box for running a command (`zohara-shell --run`, Super+R in the Zohara session).

use std::process::{Command, Stdio};

use gtk4::{
    Align, Application, Box as GtkBox, CssProvider, Entry, EventControllerKey, GestureClick, Label,
    Orientation, gdk, glib, prelude::*,
};
use gtk4_layer_shell::{KeyboardMode, LayerShell};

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
    // over the screen the bars leave free, so that a click beside the box closes it. Not over the reserved strips: a
    // docked on-screen keyboard that was there first would lie under this window and could not be typed on
    let win = crate::panel::window(app, "run");
    win.set_keyboard_mode(KeyboardMode::Exclusive);

    let css = CssProvider::new();
    css.load_from_string(
        "window.zohara-run { background-color: rgba(0, 0, 0, 0.01); } \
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
    card.set_halign(Align::Center);
    card.set_valign(Align::Center);
    card.set_hexpand(true);
    card.set_vexpand(true);
    let backdrop = GtkBox::new(Orientation::Vertical, 0);
    backdrop.append(&card);
    win.set_child(Some(&backdrop));
    let outside = GestureClick::new();
    let (win_weak, card_weak, ground) = (win.downgrade(), card.downgrade(), backdrop.downgrade());
    outside.connect_pressed(move |_, _, x, y| {
        let (Some(win), Some(card), Some(ground)) = (win_weak.upgrade(), card_weak.upgrade(), ground.upgrade()) else {
            return;
        };
        let inside = card
            .compute_bounds(&ground)
            .is_some_and(|b| b.contains_point(&gtk4::graphene::Point::new(x as f32, y as f32)));
        if !inside {
            win.close();
        }
    });
    backdrop.add_controller(outside);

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
