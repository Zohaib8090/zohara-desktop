//! Enter in the start menu's search box starts the likeliest program, also when it is pressed before the search has been
//! told of the last characters, and starts nothing for a sum, an empty box or words that match nothing. Needs a display,
//! so it is ignored in a normal run (see `task_groups_gtk.rs`).

use std::cell::Cell;
use std::process::Command;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use shell_adapter::{AppEntry, fakes::FakeAppsService};
use shell_model::AppId;
use shell_model::preset::LauncherConfig;
use shell_parts::build_start_menu;

fn pump(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        gtk4::glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
#[ignore = "needs a display; run under xvfb-run"]
fn enter_starts_the_first_program_found() {
    gtk4::init().unwrap();
    let app = |id: &str, name: &str| AppEntry {
        id: AppId::from(id),
        name: name.to_owned(),
        icon: None,
        categories: Vec::new(),
        wm_class: None,
    };
    let apps = Rc::new(FakeAppsService::new(vec![
        app("other", "My Files"),
        app("files", "Files"),
        app("seven", "7 Wonders 12+3"),
    ]));
    let closed = Rc::new(Cell::new(0));
    let count = Rc::clone(&closed);
    let menu = build_start_menu(
        &LauncherConfig {
            rank_by_use: false,
            emoji: true,
            web_search: "duckduckgo".into(),
            end_programs: true,
            links: Vec::new(),
            style: "grid".to_owned(),
            width: 520,
            recommended: true,
        },
        &Default::default(),
        apps.clone(),
        Rc::new(shell_services::start_pins::StartPins::in_memory()),
        None,
        Some(Rc::new(move || count.set(count.get() + 1))),
    );
    let win = gtk4::Window::new();
    win.set_child(Some(menu.widget()));
    win.present();
    pump(500);

    let entry = menu.search_entry();
    for nothing in ["", "  ", "12+3", "no such program"] {
        entry.set_text(nothing);
        entry.emit_activate();
        pump(50);
    }
    assert!(apps.launched().is_empty(), "{:?}", apps.launched());
    assert_eq!(closed.get(), 0);

    // the last characters, and Enter at once
    entry.set_text("fi");
    pump(500);
    entry.set_text("files");
    entry.emit_activate();
    assert_eq!(apps.launched(), [AppId::from("files")]);
    assert_eq!(closed.get(), 1);

    // Down goes into what was found and Right moves on to the next one, with real keys (xdotool under Xvfb)
    let key = |name: &str| {
        assert!(Command::new("xdotool").args(["key", name]).status().expect("xdotool").success());
        pump(300);
    };
    entry.set_text("files");
    entry.grab_focus();
    pump(500);
    for name in ["Down", "Right", "Return"] {
        key(name);
    }
    assert_eq!(apps.launched(), [AppId::from("files"), AppId::from("other")]);
}
