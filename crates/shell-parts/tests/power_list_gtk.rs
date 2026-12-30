//! The start menu's Power list in real GTK: "Restart to firmware settings" asks first, every time the list is opened.
//! Needs a display, so it is ignored in a normal run:
//! `GDK_BACKEND=x11 GSK_RENDERER=cairo xvfb-run cargo test -p shell-parts --test power_list_gtk -- --ignored`

use std::cell::RefCell;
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

fn button(root: &gtk4::Widget, label: &str) -> Option<gtk4::Button> {
    if let Some(found) = root.downcast_ref::<gtk4::Button>()
        && found.label().as_deref() == Some(label)
    {
        return Some(found.clone());
    }
    let mut child = root.first_child();
    while let Some(c) = child {
        if let Some(found) = button(&c, label) {
            return Some(found);
        }
        child = c.next_sibling();
    }
    None
}

// one test function: GTK is used from one thread only
#[test]
#[ignore = "needs a display; run under xvfb-run"]
fn a_first_press_on_the_firmware_entry_is_forgotten_when_the_list_is_opened_again() {
    gtk4::init().unwrap();
    let sent: Rc<RefCell<Vec<String>>> = Rc::default();
    let sink = Rc::clone(&sent);
    let menu = build_start_menu(
        &LauncherConfig { style: "grid".to_owned(), width: 520, recommended: true, rank_by_use: false, emoji: true, web_search: "duckduckgo".into(), links: Vec::new(), end_programs: true },
        &Default::default(),
        Rc::new(FakeAppsService::new(vec![])),
        Rc::new(shell_services::start_pins::StartPins::in_memory()),
        Some(Rc::new(move |e: &str| sink.borrow_mut().push(e.to_owned()))),
        None,
    );
    let win = gtk4::Window::new();
    win.set_child(Some(menu.widget()));
    win.present();
    pump(300);
    let root: gtk4::Widget = menu.widget().clone().upcast();
    let power = button(&root, "Power").expect("the Power button");
    let power_events = |sent: &RefCell<Vec<String>>| sent.borrow().iter().filter(|e| e.starts_with("power:")).cloned().collect::<Vec<_>>();

    // pressed once, then the list is left
    power.emit_clicked();
    let entry = button(&root, "Restart to firmware settings").expect("the firmware entry");
    entry.emit_clicked();
    assert!(power_events(&sent).is_empty(), "the first press only asks");
    pump(700);

    // opened again: it asks again
    power.emit_clicked();
    entry.emit_clicked();
    assert!(power_events(&sent).is_empty(), "one press after reopening must ask, not restart: {:?}", power_events(&sent));
    pump(700);

    // the second press of the same opening does it
    entry.emit_clicked();
    assert_eq!(power_events(&sent), ["power:restart-firmware"]);
}
