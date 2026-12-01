//! Prototype layer-shell bar binary for milestone S1.

use gtk4::Application;
use gtk4::prelude::*;
use shell_surface::build_bar_prototype;

fn main() {
    let app = Application::builder()
        .application_id("org.zohara.bar.prototype")
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();

    app.connect_activate(|app| {
        let _win = build_bar_prototype(app);
    });

    app.run_with_args::<String>(&[]);
}
