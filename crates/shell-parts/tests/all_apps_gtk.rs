//! "All apps" in real GTK: it starts at its top with the keyboard on the way back, and the way back works. Needs a
//! display, so it is ignored in a normal run (see `task_groups_gtk.rs`).

use std::cell::RefCell;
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

fn find<T: IsA<gtk4::Widget>>(root: &gtk4::Widget, wanted: &dyn Fn(&T) -> bool) -> Option<T> {
    if let Some(found) = root.downcast_ref::<T>()
        && wanted(found)
    {
        return Some(found.clone());
    }
    let mut child = root.first_child();
    while let Some(c) = child {
        if let Some(found) = find(&c, wanted) {
            return Some(found);
        }
        child = c.next_sibling();
    }
    None
}

#[test]
#[ignore = "needs a display; run under xvfb-run"]
fn all_apps_starts_at_the_top_with_the_keyboard_on_back() {
    gtk4::init().unwrap();
    let apps = (0..60)
        .map(|i| AppEntry {
            id: AppId::from(format!("program{i}").as_str()),
            name: format!("Program {i}"),
            icon: None,
            categories: vec![format!("Kind{}", i % 20)],
            wm_class: None,
        })
        .collect();
    let events: Rc<RefCell<Vec<String>>> = Rc::default();
    let seen = Rc::clone(&events);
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
        Rc::new(FakeAppsService::new(apps)),
        Rc::new(shell_services::start_pins::StartPins::in_memory()),
        Some(Rc::new(move |e: &str| seen.borrow_mut().push(e.to_owned()))),
        None,
    );
    let win = gtk4::Window::new();
    win.set_child(Some(menu.widget()));
    win.present();
    pump(500);

    let root = menu.widget().clone().upcast::<gtk4::Widget>();
    let scroll = find::<gtk4::ScrolledWindow>(&root, &|_| true).unwrap();
    let az = find::<gtk4::Button>(&root, &|b| b.label().as_deref() == Some("A to Z")).unwrap();
    scroll.vadjustment().set_value(400.0);
    pump(100);
    assert!(
        scroll.vadjustment().value() > 0.0,
        "the menu did not scroll"
    );
    az.emit_clicked();
    pump(500);
    assert_eq!(scroll.vadjustment().value(), 0.0, "opened scrolled down");
    let back = gtk4::prelude::GtkWindowExt::focus(&win)
        .and_downcast::<gtk4::Button>()
        .expect("nothing has the keyboard");
    assert_eq!(back.label().as_deref(), Some("← Back"));
    back.emit_clicked();
    pump(300);
    assert!(events.borrow().iter().any(|e| e == "all-apps:closed"));
    assert!(find::<gtk4::Button>(&root, &|b| b.label().as_deref() == Some("A to Z")).is_some());
}
