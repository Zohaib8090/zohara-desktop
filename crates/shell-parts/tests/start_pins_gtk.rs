//! The start menu's pins and "Recommended" in real GTK: a menu made anew shows the pins of the one before, in the order
//! they were pinned, and "Recommended" is what the service suggests, without the pins. Needs a display, so it is ignored
//! in a normal run: `GDK_BACKEND=x11 GSK_RENDERER=cairo xvfb-run cargo test -p shell-parts --test start_pins_gtk -- --ignored`

use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use shell_adapter::{AdapterResult, AppEntry, AppsService};
use shell_model::AppId;
use shell_model::preset::LauncherConfig;
use shell_parts::{StartMenuHandle, build_start_menu};
use shell_services::start_pins::StartPins;

struct Five;

impl AppsService for Five {
    fn list_apps(&self) -> Vec<AppEntry> {
        ["a", "b", "c", "d", "e"]
            .map(|id| AppEntry {
                id: AppId::from(id),
                name: id.to_owned(),
                icon: None,
                categories: vec!["Kind".to_owned()],
                wm_class: None,
            })
            .to_vec()
    }

    fn launch(&self, _id: &AppId) -> AdapterResult<()> {
        Ok(())
    }

    fn suggested(&self) -> Vec<AppId> {
        ["e", "gone", "d", "c", "b", "a"].map(AppId::from).to_vec()
    }
}

fn pump(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        gtk4::glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The names of the program buttons under each heading of the menu, as `heading: names`.
fn sections(menu: &StartMenuHandle) -> Vec<String> {
    fn walk(w: &gtk4::Widget, out: &mut Vec<String>) {
        if let Some(label) = w.downcast_ref::<gtk4::Label>().filter(|l| l.has_css_class("zohara-menu-section")) {
            out.push(format!("{}:", label.text()));
        }
        if w.has_css_class("zohara-app-btn")
            && let Some(last) = out.last_mut()
        {
            last.push_str(&format!(" {}", w.tooltip_text().unwrap_or_default()));
        }
        let mut child = w.first_child();
        while let Some(c) = child {
            walk(&c, out);
            child = c.next_sibling();
        }
    }
    let mut out = Vec::new();
    walk(menu.widget().upcast_ref(), &mut out);
    out
}

#[test]
#[ignore = "needs a display; run under xvfb-run"]
fn a_new_menu_has_the_pins_of_the_last_one_and_recommends_without_them() {
    gtk4::init().unwrap();
    let dir = std::env::temp_dir().join(format!("zohara-start-pins-gtk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = dir.join("start-pins.txt");
    let apps: Rc<dyn AppsService> = Rc::new(Five);
    let build = |recommended: bool| {
        build_start_menu(
            &LauncherConfig {
                style: "grid".to_owned(),
                width: 520,
                recommended,
                // the record of use is the person's own file: not read or written here
                rank_by_use: false,
                emoji: true,
                web_search: "duckduckgo".into(),
                end_programs: true,
                links: Vec::new(),
            },
            &Default::default(),
            Rc::clone(&apps),
            Rc::new(StartPins::at(file.clone())),
            None,
            None,
        )
    };
    let first = build(true);
    assert_eq!(sections(&first)[..2], ["Pinned:", "Recommended: e d c b"]);
    first.pin_app("d");
    first.pin_app("a");
    drop(first);

    let menu = build(true);
    let win = gtk4::Window::new();
    win.set_child(Some(menu.widget()));
    win.present();
    pump(300);
    assert_eq!(sections(&menu)[..2], ["Pinned: d a", "Recommended: e c b"]);
    assert_eq!(sections(&build(false))[..2], ["Pinned: d a".to_owned(), "All Apps: a b c".to_owned()]);
    let _ = std::fs::remove_dir_all(&dir);
}
