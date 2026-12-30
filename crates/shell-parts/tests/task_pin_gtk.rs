//! Pin and Unpin from a task button's menu, and the click on the window in use that minimises it, in real GTK.
//! Needs a display, so it is ignored in a normal run:
//! `GDK_BACKEND=x11 GSK_RENDERER=cairo xvfb-run cargo test -p shell-parts --test task_pin_gtk -- --ignored`

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use shell_adapter::fakes::FakeAppsService;
use shell_adapter::{AppEntry, AppsService};
use shell_model::preset::PartSpec;
use shell_model::{AppId, WindowId, WindowInfo};
use shell_parts::{PartContext, build_part_with_context};

fn pump(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        gtk4::glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn window(id: &str, app: &str, active: bool) -> WindowInfo {
    WindowInfo {
        id: WindowId(id.to_owned()),
        title: id.to_owned(),
        app_id: Some(AppId::from(app)),
        workspace_id: None,
        output_id: None,
        active,
        minimized: false,
        maximized: false,
        fullscreen: false,
    }
}

fn all(root: &gtk4::Widget, wanted: &dyn Fn(&gtk4::Widget) -> bool, out: &mut Vec<gtk4::Widget>) {
    if wanted(root) {
        out.push(root.clone());
    }
    let mut child = root.first_child();
    while let Some(c) = child {
        all(&c, wanted, out);
        child = c.next_sibling();
    }
}

fn tips(bar: &gtk4::Box, class: &str) -> Vec<String> {
    let mut found = Vec::new();
    all(bar.upcast_ref(), &|w| w.has_css_class(class), &mut found);
    found
        .iter()
        .map(|b| b.tooltip_text().map(String::from).unwrap_or_default())
        .collect()
}

fn button(bar: &gtk4::Box, tip: &str) -> gtk4::Button {
    let mut found = Vec::new();
    all(
        bar.upcast_ref(),
        &|w| w.has_css_class("zohara-task-btn") && w.tooltip_text().as_deref() == Some(tip),
        &mut found,
    );
    found.remove(0).downcast().unwrap()
}

/// Opens the button's menu, clicks the item with these words and says whether there was one.
fn pick(button: &gtk4::Button, words: &str) -> bool {
    let mut menus = Vec::new();
    all(button.upcast_ref(), &|w| w.is::<gtk4::Popover>(), &mut menus);
    let menu = menus.remove(0).downcast::<gtk4::Popover>().unwrap();
    menu.popup();
    pump(300);
    let mut items = Vec::new();
    let is = |w: &gtk4::Widget| {
        w.downcast_ref::<gtk4::Button>()
            .and_then(|b| b.child())
            .and_downcast::<gtk4::Label>()
            .is_some_and(|l| l.text() == words)
    };
    all(menu.upcast_ref(), &is, &mut items);
    let there = !items.is_empty();
    if there {
        items.remove(0).downcast::<gtk4::Button>().unwrap().emit_clicked();
    }
    menu.popdown();
    pump(500);
    there
}

// one test function: GTK is used from one thread only
#[test]
#[ignore = "needs a display; run under xvfb-run"]
fn pin_and_unpin_from_the_menu_and_a_click_on_the_window_in_use() {
    gtk4::init().unwrap();
    let windows = Rc::new(RefCell::new(vec![window("one", "term", false), window("two", "mail", true)]));
    let entry = |id: &str| AppEntry {
        id: AppId::from(id),
        name: id.to_owned(),
        icon: None,
        categories: Vec::new(),
        wm_class: None,
    };
    let fake = Rc::new(FakeAppsService::new(vec![entry("org.example.term"), entry("files")]));
    let changes: Rc<RefCell<Vec<(String, bool)>>> = Rc::default();
    let (shown, minimised): (Rc<RefCell<Vec<String>>>, Rc<RefCell<Vec<String>>>) = Default::default();
    let (c, s, m) = (Rc::clone(&changes), Rc::clone(&shown), Rc::clone(&minimised));
    let ctx = PartContext {
        windows: Some(Rc::clone(&windows)),
        apps: Some(Rc::clone(&fake) as Rc<dyn AppsService>),
        on_window_click: Some(Rc::new(move |id| s.borrow_mut().push(id.0))),
        on_window_minimise: Some(Rc::new(move |id| m.borrow_mut().push(id.0))),
        on_pin: Some(Rc::new(move |app: &str, pin: bool| c.borrow_mut().push((app.to_owned(), pin)))),
        pin_changes: Some(Rc::clone(&changes)),
        ..Default::default()
    };
    let tasks = build_part_with_context(
        &PartSpec::Tasks {
            pinned: vec!["files".to_owned()],
            group: false,
            thumbnails: false,
        },
        &ctx,
    );
    let bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    bar.append(&tasks);
    let win = gtk4::Window::new();
    win.set_default_size(900, 48);
    win.set_child(Some(&bar));
    win.present();
    pump(500);

    // the window in use is marked, and a click on its button minimises it
    assert_eq!(tips(&bar, "zohara-task-active"), ["two"]);
    button(&bar, "one").emit_clicked();
    button(&bar, "two").emit_clicked();
    assert_eq!((shown.borrow().join(","), minimised.borrow().join(",")), ("one".into(), "two".into()));
    windows.borrow_mut()[1].minimized = true;
    windows.borrow_mut()[1].active = false;
    pump(400);
    assert!(tips(&bar, "zohara-task-active").is_empty(), "a minimised window is not in use");
    button(&bar, "two").emit_clicked();
    assert_eq!(shown.borrow().join(","), "one,two", "a click brings a minimised window back");
    windows.borrow_mut()[0].active = true;
    pump(400);
    assert_eq!(tips(&bar, "zohara-task-active"), ["one"]);

    // a program without a `.desktop` file cannot be pinned
    assert!(!pick(&button(&bar, "two"), "Pin to taskbar"));

    // a running program is pinned by its file's name and moves among the pins; its button stays when its window goes
    assert_eq!(tips(&bar, "zohara-task-btn"), ["files", "one", "two"]);
    assert!(pick(&button(&bar, "one"), "Pin to taskbar"));
    assert_eq!(*changes.borrow(), [("org.example.term".to_owned(), true)]);
    windows.borrow_mut().remove(0);
    pump(400);
    assert_eq!(tips(&bar, "zohara-pin-btn"), ["files", "org.example.term"]);

    // both the pin just made and the one of the preset can be taken away
    assert!(pick(&button(&bar, "org.example.term"), "Unpin from taskbar"));
    assert!(pick(&button(&bar, "files"), "Unpin from taskbar"));
    assert!(tips(&bar, "zohara-pin-btn").is_empty());
}
