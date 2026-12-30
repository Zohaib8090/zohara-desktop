//! Tab stops on the cells of the Start menu's grids, around their buttons: Enter on a folder's or a letter's cell must do
//! what the button does. Needs a display, so it is ignored in a normal run (see `task_groups_gtk.rs`).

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

/// Every cell of the menu's grids, in the order they stand.
fn cells(root: &gtk4::Widget, out: &mut Vec<gtk4::FlowBoxChild>) {
    if let Some(cell) = root.downcast_ref::<gtk4::FlowBoxChild>() {
        out.push(cell.clone());
    }
    let mut child = root.first_child();
    while let Some(c) = child {
        cells(&c, out);
        child = c.next_sibling();
    }
}

#[test]
#[ignore = "needs a display; run under xvfb-run"]
fn enter_on_a_cell_of_a_folder_or_a_letter_presses_its_button() {
    gtk4::init().unwrap();
    let apps = vec![AppEntry {
        id: AppId::from("program"),
        name: "Program".to_owned(),
        icon: None,
        categories: vec!["Kind".to_owned()],
        wm_class: None,
    }];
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

    // the folder's cell is the last on the first page, after the pinned and recommended tiles
    let mut found = Vec::new();
    cells(&root, &mut found);
    found.last().expect("no folder").activate();
    pump(300);
    assert!(
        events.borrow().iter().any(|e| e == "folder:Kind"),
        "{:?}",
        events.borrow()
    );

    let az = find::<gtk4::Button>(&root, &|b| b.label().as_deref() == Some("A to Z"));
    if az.is_none() {
        find::<gtk4::Button>(&root, &|b| b.label().is_some_and(|l| l.contains("Back")))
            .unwrap()
            .emit_clicked();
        pump(300);
    }
    find::<gtk4::Button>(&root, &|b| b.label().as_deref() == Some("A to Z"))
        .unwrap()
        .emit_clicked();
    pump(500);
    // in the list of every program, the letter's cell jumps as its button does: the button is told
    let letter = find::<gtk4::Button>(&root, &|b| b.label().as_deref() == Some("P")).unwrap();
    let pressed = Rc::new(std::cell::Cell::new(false));
    let told = Rc::clone(&pressed);
    letter.connect_clicked(move |_| told.set(true));
    let mut found = Vec::new();
    cells(&root, &mut found);
    found.first().expect("no letter").activate();
    pump(100);
    assert!(pressed.get(), "Enter on a letter's cell did nothing");
}
