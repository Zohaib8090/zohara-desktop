//! The task list in real GTK: it groups when the bar is too full, not before. Needs a display, so it is ignored in a
//! normal run: `GDK_BACKEND=x11 GSK_RENDERER=cairo xvfb-run cargo test -p shell-parts --test task_groups_gtk -- --ignored`

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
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

fn window(i: usize, title: &str) -> WindowInfo {
    WindowInfo {
        id: WindowId(format!("w{i}")),
        title: title.to_owned(),
        app_id: Some(AppId::from("one-program")),
        workspace_id: None,
        output_id: None,
        active: false,
        minimized: false,
        maximized: false,
        fullscreen: false,
    }
}

fn find_all(
    root: &gtk4::Widget,
    wanted: &dyn Fn(&gtk4::Widget) -> bool,
    out: &mut Vec<gtk4::Widget>,
) {
    if wanted(root) {
        out.push(root.clone());
    }
    let mut child = root.first_child();
    while let Some(c) = child {
        find_all(&c, wanted, out);
        child = c.next_sibling();
    }
}

fn with_class(root: &impl IsA<gtk4::Widget>, class: &str) -> Vec<gtk4::Widget> {
    let mut out = Vec::new();
    find_all(root.upcast_ref(), &|w| w.has_css_class(class), &mut out);
    out
}

// one test function: GTK is used from one thread only
#[test]
#[ignore = "needs a display; run under xvfb-run"]
fn windows_group_only_when_the_bar_is_too_full() {
    gtk4::init().unwrap();
    let windows: Rc<RefCell<Vec<WindowInfo>>> = Rc::default();
    let groups = Rc::new(Cell::new(0usize));
    let seen = Rc::clone(&groups);
    let closed: Rc<RefCell<Vec<String>>> = Rc::default();
    let shut = Rc::clone(&closed);
    let ctx = PartContext {
        on_window_close: Some(Rc::new(move |id: WindowId| shut.borrow_mut().push(id.0))),
        windows: Some(Rc::clone(&windows)),
        on_event: Some(Rc::new(move |e: &str| {
            if let Some(n) = e.strip_prefix("tasks:groups:") {
                seen.set(n.parse().unwrap());
            }
        })),
        ..Default::default()
    };
    let bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    let tasks = build_part_with_context(
        &PartSpec::Tasks {
            pinned: Vec::new(),
            group: true,
            thumbnails: true,
        },
        &ctx,
    );
    bar.append(&tasks);
    let clock = gtk4::Label::new(Some("12:00"));
    bar.append(&clock);
    let win = gtk4::Window::new();
    win.set_default_size(900, 48);
    win.set_child(Some(&bar));
    win.present();
    pump(500);

    // one window after another, with room for all of them
    for i in 0..3 {
        windows.borrow_mut().push(window(i, "term"));
        pump(500);
        assert_eq!(groups.get(), 0, "grouped with room for all, at window {i}");
    }
    // far too many
    for i in 3..30 {
        windows.borrow_mut().push(window(i, "term"));
    }
    pump(700);
    assert_eq!(groups.get(), 1, "not grouped when too full");
    assert!(
        clock
            .compute_bounds(&bar)
            .is_some_and(|b| b.x() + b.width() <= 900.0)
    );

    // the group's list: a row for each window, the close button closes that window, a new title keeps the rows
    let button = with_class(&bar, "zohara-task-group")[0]
        .clone()
        .downcast::<gtk4::Button>()
        .unwrap();
    button.emit_clicked();
    pump(300);
    let shut_buttons = with_class(&bar, "zohara-task-close");
    assert_eq!(shut_buttons.len(), 30);
    shut_buttons[2]
        .clone()
        .downcast::<gtk4::Button>()
        .unwrap()
        .emit_clicked();
    assert_eq!(*closed.borrow(), ["w2"]);
    windows.borrow_mut()[2].title = "another title".to_owned();
    pump(500);
    assert!(
        with_class(&bar, "zohara-task-close") == shut_buttons,
        "rows were remade for a new title"
    );
    // room again
    windows.borrow_mut().truncate(3);
    pump(700);
    assert_eq!(groups.get(), 0, "still grouped with room again");

    // the bar gets shorter with the same windows, then longer
    for i in 3..6 {
        windows.borrow_mut().push(window(i, "term"));
    }
    pump(700);
    assert_eq!(groups.get(), 0);
    clock.set_width_request(700);
    pump(700);
    assert_eq!(
        groups.get(),
        1,
        "not grouped when another part took the room"
    );
    clock.set_width_request(-1);
    pump(700);
    assert_eq!(
        groups.get(),
        0,
        "still grouped after the other part gave the room back"
    );

    // `group = false` in the preset: never grouped, however full
    let never = build_part_with_context(
        &PartSpec::Tasks {
            pinned: Vec::new(),
            group: false,
            thumbnails: true,
        },
        &ctx,
    );
    for i in 6..30 {
        windows.borrow_mut().push(window(i, "term"));
    }
    bar.remove(&tasks);
    bar.prepend(&never);
    pump(700);
    assert!(
        with_class(&bar, "zohara-task-group").is_empty(),
        "grouped with group = false"
    );
}
