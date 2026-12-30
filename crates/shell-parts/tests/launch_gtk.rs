//! Launch feedback on the task list in real GTK: a pinned program that is not running spins on its pin; a program that
//! already has a window (or no pin) gets a button at the end of the list until its new window shows. Needs a display, so
//! it is ignored in a normal run:
//! `GDK_BACKEND=x11 GSK_RENDERER=cairo xvfb-run cargo test -p shell-parts --test launch_gtk -- --ignored`

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use shell_adapter::fakes::FakeAppsService;
use shell_adapter::{AppEntry, AppsService};
use shell_model::preset::PartSpec;
use shell_model::{AppId, WindowId, WindowInfo};
use shell_parts::{PartContext, build_part_with_context, launch};

fn pump(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        gtk4::glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn window(id: &str, app: &str) -> WindowInfo {
    WindowInfo {
        id: WindowId(id.to_owned()),
        title: app.to_owned(),
        app_id: Some(AppId::from(app)),
        workspace_id: None,
        output_id: None,
        active: false,
        minimized: false,
        maximized: false,
        fullscreen: false,
    }
}

fn entry(id: &str, name: &str) -> AppEntry {
    AppEntry {
        id: AppId::from(id),
        name: name.to_owned(),
        icon: None,
        categories: Vec::new(),
        wm_class: None,
    }
}

fn with_class(root: &gtk4::Widget, class: &str, out: &mut Vec<gtk4::Widget>) {
    if root.has_css_class(class) {
        out.push(root.clone());
    }
    let mut child = root.first_child();
    while let Some(c) = child {
        with_class(&c, class, out);
        child = c.next_sibling();
    }
}

fn found(bar: &gtk4::Box, class: &str) -> Vec<gtk4::Widget> {
    let mut out = Vec::new();
    with_class(bar.upcast_ref(), class, &mut out);
    out
}

fn spinning(root: &gtk4::Widget) -> bool {
    if let Some(spinner) = root.downcast_ref::<gtk4::Spinner>() {
        return spinner.is_visible() && spinner.is_spinning();
    }
    let mut child = root.first_child();
    while let Some(c) = child {
        if spinning(&c) {
            return true;
        }
        child = c.next_sibling();
    }
    false
}

// one test function: GTK is used from one thread only
#[test]
#[ignore = "needs a display; run under xvfb-run"]
fn a_started_program_is_shown_waiting_until_its_new_window() {
    gtk4::init().unwrap();
    let apps: Rc<dyn AppsService> = Rc::new(FakeAppsService::new(vec![
        entry("foot", "Foot"),
        entry("gedit", "Text Editor"),
    ]));
    let windows: Rc<RefCell<Vec<WindowInfo>>> = Rc::new(RefCell::new(vec![window("1", "foot")]));
    let list = Rc::clone(&windows);
    launch::install(Rc::new(move || list.borrow().clone()), Rc::new(|_| {}));
    let ctx = PartContext {
        windows: Some(Rc::clone(&windows)),
        apps: Some(Rc::clone(&apps)),
        ..Default::default()
    };
    let bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    bar.append(&build_part_with_context(
        &PartSpec::Tasks {
            pinned: vec!["gedit".to_owned()],
            group: false,
            thumbnails: false,
        },
        &ctx,
    ));
    let win = gtk4::Window::new();
    win.set_default_size(900, 48);
    win.set_child(Some(&bar));
    win.present();
    pump(400);
    assert!(!spinning(bar.upcast_ref()), "nothing waits yet");

    // a pinned program: the spinner is on its pin, and no button is added
    launch::start(&*apps, &AppId::from("gedit"), false).unwrap();
    pump(400);
    let pins = found(&bar, "zohara-pin-btn");
    assert_eq!(pins.len(), 1);
    assert!(spinning(&pins[0]), "the pin spins");
    assert!(found(&bar, "zohara-starting-btn").is_empty());

    // a second window of a running program, which has no pin: a button of its own
    launch::start(&*apps, &AppId::from("foot"), false).unwrap();
    pump(400);
    let starting = found(&bar, "zohara-starting-btn");
    assert_eq!(starting.len(), 1, "a running program's new start is shown too");
    assert!(spinning(&starting[0]));
    assert_eq!(starting[0].tooltip_text().as_deref(), Some("Starting Foot"));

    windows.borrow_mut().push(window("2", "foot"));
    windows.borrow_mut().push(window("3", "gedit"));
    pump(400);
    assert!(found(&bar, "zohara-starting-btn").is_empty(), "its window ends the wait");
    assert!(!spinning(bar.upcast_ref()), "nothing spins once the windows are there");
    win.destroy();
}
