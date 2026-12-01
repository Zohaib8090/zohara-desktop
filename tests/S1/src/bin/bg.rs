//! Maximized GTK4 window drawing a high-contrast 10x10 black/white checkerboard.
//! Used by tests/S1.sh as the background behind the layer-shell bar.

use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow, DrawingArea};

fn main() {
    let app = Application::builder()
        .application_id("org.zohara.s1.bg")
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();

    app.connect_activate(|app| {
        let area = DrawingArea::new();
        area.set_draw_func(|_area, cr, width, height| {
            let cell = 10;
            let cols = (width + cell - 1) / cell;
            let rows = (height + cell - 1) / cell;
            for r in 0..rows {
                for c in 0..cols {
                    if (r + c) % 2 == 0 {
                        cr.set_source_rgb(1.0, 1.0, 1.0);
                    } else {
                        cr.set_source_rgb(0.0, 0.0, 0.0);
                    }
                    cr.rectangle(
                        f64::from(c * cell),
                        f64::from(r * cell),
                        f64::from(cell),
                        f64::from(cell),
                    );
                    let _ = cr.fill();
                }
            }
        });

        let win = ApplicationWindow::builder()
            .application(app)
            .title("zohara-s1-checkerboard")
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

