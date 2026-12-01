//! Maximized GTK4 probe window for S2.
//! Writes its allocated `<width> <height>` to argv[1] whenever resized.

use std::fs;
use std::path::PathBuf;

use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow, DrawingArea};

fn main() {
    let out_path = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "/dev/stdout".to_owned()),
    );

    let app = Application::builder()
        .application_id("org.zohara.s2.probe")
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();

    app.connect_activate(move |app| {
        let area = DrawingArea::new();
        let out = out_path.clone();
        area.connect_resize(move |_, w, h| {
            let _ = fs::write(&out, format!("{w} {h}\n"));
        });
        area.set_draw_func(|_, cr, w, h| {
            cr.set_source_rgb(0.0, 0.8, 0.2);
            cr.rectangle(0.0, 0.0, f64::from(w), f64::from(h));
            let _ = cr.fill();
        });

        let win = ApplicationWindow::builder()
            .application(app)
            .title("zohara-s2-probe")
            .decorated(false)
            .child(&area)
            .build();
        win.maximize();
        win.present();

        let win_clone = win.clone();
        gtk4::glib::timeout_add_seconds_local(30, move || {
            win_clone.close();
            gtk4::glib::ControlFlow::Break
        });
    });

    app.run_with_args::<String>(&[]);
}

