//! The taskbar button's clicks with real pointer input (xdotool under Xvfb): a plain click shows the window; a right
//! click and a long press open the menu and do not show it; a middle click and Shift+click start a new instance and do
//! not show it. Ignored in a normal run:
//! `GDK_BACKEND=x11 GSK_RENDERER=cairo xvfb-run cargo test -p shell-parts --test task_menu_gtk -- --ignored`

use std::cell::RefCell;
use std::process::Command;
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

fn xdo(args: &[&str]) {
    assert!(Command::new("xdotool").args(args).status().expect("xdotool").success());
    pump(250);
}

fn with_class(root: &gtk4::Widget, class: &str) -> Option<gtk4::Widget> {
    if root.has_css_class(class) {
        return Some(root.clone());
    }
    let mut child = root.first_child();
    while let Some(c) = child {
        if let Some(found) = with_class(&c, class) {
            return Some(found);
        }
        child = c.next_sibling();
    }
    None
}

// one test function: GTK is used from one thread only
#[test]
#[ignore = "needs a display and xdotool; run under xvfb-run"]
fn each_kind_of_press_does_one_thing() {
    gtk4::init().unwrap();
    let windows: Rc<RefCell<Vec<WindowInfo>>> = Rc::new(RefCell::new(vec![WindowInfo {
        id: WindowId("w1".to_owned()),
        title: "A terminal".to_owned(),
        app_id: Some(AppId::from("Term")),
        workspace_id: None,
        output_id: None,
        active: false,
        minimized: false,
        maximized: false,
        fullscreen: false,
    }]));
    // the window names its program differently from the file of the program
    let fake = Rc::new(FakeAppsService::new(vec![AppEntry {
        id: AppId::from("org.zohara.term"),
        name: "Term".to_owned(),
        icon: None,
        categories: Vec::new(),
        wm_class: None,
    }]));
    let shown: Rc<RefCell<u32>> = Rc::default();
    let menus: Rc<RefCell<u32>> = Rc::default();
    let (s, m) = (Rc::clone(&shown), Rc::clone(&menus));
    let ctx = PartContext {
        windows: Some(Rc::clone(&windows)),
        apps: Some(Rc::clone(&fake) as Rc<dyn AppsService>),
        on_window_click: Some(Rc::new(move |_| *s.borrow_mut() += 1)),
        on_window_close: Some(Rc::new(|_| {})),
        on_event: Some(Rc::new(move |e: &str| {
            if e == "taskmenu:opened" {
                *m.borrow_mut() += 1;
            }
        })),
        ..Default::default()
    };
    let tasks = build_part_with_context(&PartSpec::Tasks { pinned: Vec::new(), group: false, thumbnails: true }, &ctx);
    let bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    bar.append(&tasks);
    let win = gtk4::Window::new();
    win.set_default_size(600, 300);
    win.set_child(Some(&bar));
    bar.set_valign(gtk4::Align::Start);
    bar.set_halign(gtk4::Align::Start);
    win.present();
    pump(800);

    let button = with_class(bar.upcast_ref(), "zohara-task-btn").unwrap();
    let bounds = button.compute_bounds(&win).unwrap();
    let (x, y) = (
        (bounds.x() + bounds.width() / 2.0) as i32,
        (bounds.y() + bounds.height() / 2.0) as i32,
    );
    let over = || xdo(&["mousemove", &x.to_string(), &y.to_string()]);
    let away = || {
        xdo(&["key", "Escape"]);
        xdo(&["mousemove", "500", "250"]);
    };
    let count = || (*shown.borrow(), *menus.borrow(), fake.launched().len());

    over();
    xdo(&["click", "1"]);
    assert_eq!(count(), (1, 0, 0), "a plain click shows the window");
    away();

    over();
    xdo(&["click", "3"]);
    assert_eq!(count(), (1, 1, 0), "a right click opens the menu only");
    // the menu has the keyboard's place, so the arrows, Tab and Enter work in it (and do not wander along the bar)
    let menu = with_class(button.upcast_ref(), "zohara-task-menu").unwrap();
    let focus = gtk4::prelude::GtkWindowExt::focus(&win);
    assert!(focus.as_ref().is_some_and(|f| f.is_ancestor(&menu)), "the focus is in the menu: {focus:?}");
    away();

    over();
    xdo(&["mousedown", "1"]);
    pump(1200);
    xdo(&["mouseup", "1"]);
    assert_eq!(count(), (1, 2, 0), "a long press opens the menu only");
    away();

    over();
    xdo(&["click", "2"]);
    assert_eq!(count(), (1, 2, 1), "a middle click starts the program only");
    away();

    over();
    xdo(&["keydown", "shift"]);
    xdo(&["click", "1"]);
    xdo(&["keyup", "shift"]);
    assert_eq!(count(), (1, 2, 2), "Shift+click starts the program only");
}
