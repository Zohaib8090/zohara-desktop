//! Minimal GTK4 window that sets its title from argv[1] and stays open for argv[2] seconds.
//! Used by tests/A1.sh to open two named windows on the private KWin.

use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let title = args.get(1).cloned().unwrap_or_else(|| "ZoharaTestWindow".to_owned());
    let secs: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(30);

    let app = Application::builder()
        .application_id("org.zohara.test.window")
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();

    let title2 = title.clone();
    app.connect_activate(move |app| {
        let win = ApplicationWindow::builder()
            .application(app)
            .title(&title2)
            .default_width(400)
            .default_height(300)
            .build();
        win.present();

        // Close after `secs` seconds.
        let win2 = win.clone();
        gtk4::glib::timeout_add_seconds_local(secs as u32, move || {
            win2.close();
            gtk4::glib::ControlFlow::Break
        });
    });

    // GTK takes argv; pass our args so GTK doesn't complain about unknown flags.
    let glib_args: Vec<&str> = std::env::args().map(|_| "").collect();
    // Actually just run with no args to gtk.
    let _ = glib_args;
    app.run_with_args::<String>(&[]);
}
