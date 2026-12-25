//! The bar's menu in real GTK: attaching it must not keep a bar that was torn down alive (its parts' timers would go on),
//! and tearing it down must warn of nothing. Needs a display, so it is ignored in a normal run:
//! `GDK_BACKEND=x11 GSK_RENDERER=cairo xvfb-run cargo test -p shell-surface --test bar_menu_gtk -- --ignored`

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use gtk4::{glib, Box as GtkBox, Orientation};

fn pump(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

// one test function: GTK is used from one thread only
#[test]
#[ignore = "needs a display; run under xvfb-run"]
fn a_torn_down_bar_is_let_go_of() {
    gtk4::init().unwrap();
    let said: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
    let log = std::sync::Arc::clone(&said);
    glib::log_set_handler(Some("Gtk"), glib::LogLevels::LEVEL_WARNING | glib::LogLevels::LEVEL_CRITICAL, false, false, move |_, _, text| {
        log.lock().unwrap().push(text.to_owned());
    });
    let content = GtkBox::new(Orientation::Horizontal, 8);
    let events: Rc<RefCell<Vec<String>>> = Rc::default();
    let sink = Rc::clone(&events);
    let win = gtk4::Window::new();
    // as an auto-hiding bar's: what hides the bar holds its window, and the bar's list of hooks owns it
    let held_window = win.clone();
    let hide: Rc<dyn Fn()> = Rc::new(move || held_window.set_visible(false));
    shell_surface::bar_menu::attach(
        &content,
        Some(Rc::new(move |e: &str| sink.borrow_mut().push(e.to_owned()))),
        Rc::new(Cell::new(false)),
        Some(Rc::downgrade(&hide)),
    );
    win.set_default_size(600, 48);
    win.set_child(Some(&content));
    win.present();
    pump(200);
    let weak = content.downgrade();
    drop(content);
    win.destroy();
    drop(win);
    // the next build of the bars clears the hooks
    drop(hide);
    pump(200);
    assert!(weak.upgrade().is_none(), "the bar's content is still alive after its window is gone");
    let said = said.lock().unwrap();
    assert!(said.is_empty(), "GTK warned: {said:?}");
}
