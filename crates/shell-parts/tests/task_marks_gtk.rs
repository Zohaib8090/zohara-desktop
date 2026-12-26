//! The task marks in real GTK: a count (99+ above 99), the progress line, the attention mark, and the log words each change
//! makes. Needs a display, so it is ignored in a normal run:
//! `GDK_BACKEND=x11 GSK_RENDERER=cairo xvfb-run cargo test -p shell-parts --test task_marks_gtk -- --ignored`

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use shell_model::marks::{Badge, TaskMarks};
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

fn window(i: usize, app: &str, title: &str) -> WindowInfo {
    WindowInfo {
        id: WindowId(format!("w{i}")),
        title: title.to_owned(),
        app_id: Some(AppId::from(app)),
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

fn with_class(root: &gtk4::Widget, class: &str) -> Vec<gtk4::Widget> {
    let mut out = Vec::new();
    find_all(root, &|w| w.has_css_class(class), &mut out);
    out
}

/// The log words about the marks only (the task list also logs its own).
fn marks_said(told: &RefCell<Vec<String>>) -> Vec<String> {
    told.borrow()
        .iter()
        .filter(|s| {
            ["badge:", "progress:", "attention:"]
                .iter()
                .any(|p| s.starts_with(p))
        })
        .cloned()
        .collect()
}

/// The visible count badges as (text, the title of the button they sit on).
fn visible_badges(root: &gtk4::Widget) -> Vec<(String, Option<String>)> {
    with_class(root, "zohara-task-badge")
        .into_iter()
        .filter(|w| w.is_visible())
        .map(|w| {
            let text = w
                .downcast_ref::<gtk4::Label>()
                .map(|l| l.text().to_string())
                .unwrap_or_default();
            let button = w.ancestor(gtk4::Button::static_type());
            (
                text,
                button.and_then(|b| b.tooltip_text()).map(|t| t.to_string()),
            )
        })
        .collect()
}

// one test function: GTK is used from one thread only
#[test]
#[ignore = "needs a display; run under xvfb-run"]
fn the_marks_show_on_the_right_button_and_say_what_changed() {
    gtk4::init().unwrap();
    let windows: Rc<RefCell<Vec<WindowInfo>>> = Rc::default();
    let marks: Rc<RefCell<TaskMarks>> = Rc::default();
    let told: Rc<RefCell<Vec<String>>> = Rc::default();
    let log = Rc::clone(&told);
    let ctx = PartContext {
        windows: Some(Rc::clone(&windows)),
        marks: Some(Rc::clone(&marks)),
        on_event: Some(Rc::new(move |e: &str| log.borrow_mut().push(e.to_owned()))),
        ..Default::default()
    };
    let bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    let tasks = build_part_with_context(
        &PartSpec::Tasks {
            pinned: Vec::new(),
            group: false,
            thumbnails: true,
        },
        &ctx,
    );
    bar.append(&tasks);
    let win = gtk4::Window::new();
    win.set_default_size(900, 48);
    win.set_child(Some(&bar));
    win.present();

    windows.borrow_mut().push(window(0, "firefox", "Mail"));
    windows.borrow_mut().push(window(1, "other", "Doc"));
    pump(500);
    let root: gtk4::Widget = bar.clone().upcast();
    assert!(visible_badges(&root).is_empty(), "no badge without marks");
    assert!(
        marks_said(&told).is_empty(),
        "nothing said without marks: {:?}",
        told.borrow()
    );

    *marks.borrow_mut() = TaskMarks {
        badges: vec![(
            "firefox.desktop".into(),
            Badge {
                count: Some(150),
                progress: Some(0.4),
                urgent: false,
            },
        )],
        attention: vec![("other".into(), "Doc".into())],
        ..Default::default()
    };
    pump(600);
    assert_eq!(
        visible_badges(&root),
        vec![("99+".to_owned(), Some("Mail".to_owned()))],
        "150 shows as 99+ on the firefox window's button"
    );
    let attention: Vec<String> = with_class(&root, "zohara-task-attention")
        .iter()
        .filter_map(|w| {
            w.downcast_ref::<gtk4::Button>()
                .and_then(|b| b.tooltip_text())
                .map(|t| t.to_string())
        })
        .collect();
    assert_eq!(
        attention,
        vec!["Doc".to_owned()],
        "only the window that asked for attention is marked"
    );
    let progress: Vec<f64> = with_class(&root, "zohara-task-progress")
        .iter()
        .filter(|w| w.is_visible())
        .filter_map(|w| w.downcast_ref::<gtk4::ProgressBar>().map(|p| p.fraction()))
        .collect();
    assert_eq!(
        progress.len(),
        1,
        "one progress line, on the program that gave it"
    );
    assert!(
        (progress[0] - 0.4).abs() < 0.01,
        "progress is 0.4, got {}",
        progress[0]
    );
    let said = marks_said(&told);
    for word in ["badge:99+", "progress:40", "attention:on"] {
        assert!(said.iter().any(|s| s == word), "{word} not said: {said:?}");
    }

    // nothing changes, nothing is said again
    let before = marks_said(&told).len();
    pump(600);
    assert_eq!(
        marks_said(&told).len(),
        before,
        "a steady state says nothing"
    );

    // the long pill follows the window in use, with nothing else changing
    let in_use = |root: &gtk4::Widget| -> Vec<String> {
        with_class(root, "zohara-task-active")
            .iter()
            .filter_map(|w| {
                w.downcast_ref::<gtk4::Button>()
                    .and_then(|b| b.tooltip_text())
                    .map(|t| t.to_string())
            })
            .collect()
    };
    assert_eq!(with_class(&root, "zohara-task-running").len(), 2, "both buttons have a pill");
    assert!(in_use(&root).is_empty(), "no window is in use yet");
    windows.borrow_mut()[0].active = true;
    pump(400);
    assert_eq!(in_use(&root), vec!["Mail".to_owned()], "the window in use");
    windows.borrow_mut()[0].active = false;
    windows.borrow_mut()[1].active = true;
    pump(400);
    assert_eq!(in_use(&root), vec!["Doc".to_owned()], "the pill moves with the focus");
    let pills: Vec<(i32, i32)> = with_class(&root, "zohara-task-run")
        .iter()
        .map(|w| (w.width(), w.height()))
        .collect();
    assert_eq!(pills, vec![(6, 3), (16, 3)], "short behind, long in use, as drawn");

    *marks.borrow_mut() = TaskMarks::default();
    pump(600);
    assert!(
        visible_badges(&root).is_empty(),
        "the badge goes with its program"
    );
    assert!(
        with_class(&root, "zohara-task-attention").is_empty(),
        "the attention mark goes too"
    );
    let said = marks_said(&told);
    for word in ["badge:none", "progress:none", "attention:off"] {
        assert!(
            said.iter().any(|s| s == word),
            "{word} not said after the marks went: {said:?}"
        );
    }

    // a window listed as on another desktop has no button; with the list empty again it is back where it was
    let buttons = |root: &gtk4::Widget| -> Vec<String> {
        with_class(root, "zohara-task-btn")
            .iter()
            .filter_map(|w| w.downcast_ref::<gtk4::Button>().and_then(|b| b.tooltip_text()).map(|t| t.to_string()))
            .collect()
    };
    marks.borrow_mut().elsewhere = vec![("firefox".into(), "Mail".into())];
    pump(600);
    assert_eq!(buttons(&root), vec!["Doc".to_owned()]);
    marks.borrow_mut().elsewhere = Vec::new();
    pump(600);
    assert_eq!(buttons(&root), vec!["Mail".to_owned(), "Doc".to_owned()], "in the windows' order");
    win.destroy();
}
