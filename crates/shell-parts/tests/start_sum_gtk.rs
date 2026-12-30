//! Enter on a sum in the start menu copies the answer to what the box says now, also when it is pressed before the
//! search has been told of the last characters. Needs a display, so it is ignored in a normal run (see
//! `task_groups_gtk.rs`).

use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use shell_adapter::fakes::FakeAppsService;
use shell_model::preset::LauncherConfig;
use shell_parts::build_start_menu;

fn pump(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        gtk4::glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn copied() -> String {
    let clipboard = gtk4::gdk::Display::default().unwrap().clipboard();
    gtk4::glib::MainContext::default()
        .block_on(clipboard.read_text_future())
        .ok()
        .flatten()
        .map(String::from)
        .unwrap_or_default()
}

#[test]
#[ignore = "needs a display; run under xvfb-run"]
fn enter_copies_the_answer_to_what_is_in_the_box() {
    gtk4::init().unwrap();
    let events = Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let seen = Rc::clone(&events);
    let menu = build_start_menu(
        &LauncherConfig {
            rank_by_use: false,
            emoji: true,
            web_search: "duckduckgo".into(),
            end_programs: true,
            links: vec!["yt=https://example.org/s?q={q}".to_owned()],
            style: "grid".to_owned(),
            width: 520,
            recommended: true,
        },
        &Default::default(),
        Rc::new(FakeAppsService::new(Vec::new())),
        Rc::new(shell_services::start_pins::StartPins::in_memory()),
        Some(Rc::new(move |event: &str| seen.borrow_mut().push(event.to_owned()))),
        None,
    );
    let win = gtk4::Window::new();
    win.set_child(Some(menu.widget()));
    win.present();
    pump(500);

    let entry = menu.search_entry();
    entry.set_text("12+3");
    pump(500);
    // the last character, and Enter at once
    entry.set_text("12+34");
    entry.emit_activate();
    pump(100);
    assert_eq!(copied(), "46");

    // nothing but an emoji matches this: Enter takes it
    entry.set_text("rocket");
    pump(500);
    entry.emit_activate();
    pump(100);
    assert_eq!(copied(), "🚀");

    // the person's own word opens its address
    entry.set_text("yt two cats");
    pump(500);
    entry.emit_activate();
    pump(100);
    assert!(events.borrow().contains(&"url:https://example.org/s?q=two+cats".to_owned()), "{:?}", events.borrow());

    // nothing on the computer matches: the web is searched
    entry.set_text("qzxv plm");
    pump(500);
    entry.emit_activate();
    pump(100);
    assert!(events.borrow().contains(&"url:https://duckduckgo.com/?q=qzxv+plm".to_owned()), "{:?}", events.borrow());

    // `kill name` ends a running program of one's own: here a sleeper made for it
    let copy = std::env::temp_dir().join(format!("zzsleeper{}", std::process::id()));
    std::fs::copy("/usr/bin/sleep", &copy).unwrap();
    let mut sleeper = std::process::Command::new(&copy).arg("60").spawn().unwrap();
    let name = copy.file_name().unwrap().to_str().unwrap().to_owned();
    entry.set_text(&format!("kill {name}"));
    pump(500);
    entry.emit_activate();
    pump(100);
    assert!(events.borrow().contains(&format!("end:{name}")), "{:?}", events.borrow());
    shell_services::running::end(&name).unwrap();
    assert!(!sleeper.wait().unwrap().success());
    std::fs::remove_file(&copy).unwrap();
}
