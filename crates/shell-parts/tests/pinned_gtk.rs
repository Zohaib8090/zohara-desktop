//! The pinned programs of the task list in real GTK: a pinned program that is not running has a button that starts it;
//! once it runs, its window's button is the only one; a click on the button starts the program. Needs a display, so it
//! is ignored in a normal run: `GDK_BACKEND=x11 GSK_RENDERER=cairo xvfb-run cargo test -p shell-parts --test pinned_gtk -- --ignored`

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

fn window(app: &str) -> WindowInfo {
    WindowInfo {
        id: WindowId(format!("w-{app}")),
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

fn pins(bar: &gtk4::Box) -> Vec<gtk4::Widget> {
    let mut out = Vec::new();
    with_class(bar.upcast_ref(), "zohara-pin-btn", &mut out);
    out
}

fn entry(id: &str) -> AppEntry {
    AppEntry {
        id: AppId::from(id),
        name: id.to_owned(),
        icon: None,
        categories: Vec::new(),
        wm_class: None,
    }
}

// one test function: GTK is used from one thread only
#[test]
#[ignore = "needs a display; run under xvfb-run"]
fn a_pinned_program_has_a_button_until_it_runs_and_the_button_starts_it() {
    gtk4::init().unwrap();
    // what GTK complains of, such as a button finalized with its menu still on it
    let complaints: std::sync::Arc<std::sync::Mutex<Vec<String>>> = std::sync::Arc::default();
    let heard = std::sync::Arc::clone(&complaints);
    gtk4::glib::log_set_handler(Some("Gtk"), gtk4::glib::LogLevels::all(), false, false, move |_, _, message| {
        heard.lock().unwrap().push(message.to_owned());
    });
    let windows: Rc<RefCell<Vec<WindowInfo>>> = Rc::default();
    // the pin "browser" and the window "browser" are the program "org.example.browser"
    let fake = Rc::new(FakeAppsService::new(vec![entry("files"), entry("org.example.browser")]));
    let ctx = PartContext {
        windows: Some(Rc::clone(&windows)),
        apps: Some(Rc::clone(&fake) as Rc<dyn AppsService>),
        ..Default::default()
    };
    let tasks = build_part_with_context(
        &PartSpec::Tasks {
            pinned: vec!["files".to_owned(), "browser".to_owned(), "files".to_owned()],
            group: true,
            thumbnails: true,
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

    assert_eq!(pins(&bar).len(), 2, "one button for each pinned program, a repeated pin once");

    // a window of a program that is not pinned, then one of the second pin
    windows.borrow_mut().push(window("term"));
    windows.borrow_mut().push(window("org.example.browser"));
    pump(700);
    assert_eq!(pins(&bar).len(), 1, "a pinned program that runs has its window's button, not a second one");

    // the bar's order is the order Super+Alt+N counts in: the pins' places first, then the others
    let mut buttons = Vec::new();
    with_class(bar.upcast_ref(), "zohara-task-btn", &mut buttons);
    let names: Vec<String> = buttons
        .iter()
        .map(|b| b.tooltip_text().map(String::from).unwrap_or_default())
        .collect();
    assert_eq!(names, ["files", "org.example.browser", "term"]);

    let button = pins(&bar).remove(0).downcast::<gtk4::Button>().unwrap();
    button.emit_clicked();
    pump(100);
    assert_eq!(fake.launched(), vec![AppId::from("files")]);

    // the bar goes, as it does when the preset changes, with a pinned button still on it
    drop((button, tasks, bar));
    win.destroy();
    drop(win);
    pump(700);
    let complaints = complaints.lock().unwrap();
    assert!(complaints.is_empty(), "{complaints:?}");
}
