//! The tray in real GTK against a real bus: the pretend tray program of the VM tests registers icons with our watcher.
//! Checked: which icons are on the bar and behind the arrow, attention and passive, activate, the menu of a program
//! without `Activate` and a click in it, a frozen program, and icons that go with their program. Needs a display, a
//! private session bus and python3 with gi, so it is ignored in a normal run:
//! `GDK_BACKEND=x11 GSK_RENDERER=cairo dbus-run-session xvfb-run -a cargo test -p shell-parts --test tray_gtk -- --ignored`

use std::cell::RefCell;
use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use shell_model::preset::PartSpec;
use shell_parts::{PartContext, build_part_with_context};

const PRETEND: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../compositor/vm/guest/tray-pretend.py");

/// Runs the main loop until `done`, at most 8 s.
fn wait(done: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(8);
    while Instant::now() < end {
        gtk4::glib::MainContext::default().iteration(false);
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

struct Program(Child);

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(commands: &std::path::Path, out: &std::path::Path, count: usize, hung: bool) -> Program {
    let mut cmd = Command::new("python3");
    cmd.arg(PRETEND).arg(commands).arg(count.to_string());
    if hung {
        cmd.arg("hung");
    }
    let out = std::fs::File::create(out).unwrap();
    Program(cmd.stdout(out).stderr(Stdio::inherit()).spawn().unwrap())
}

fn all(root: &gtk4::Widget, class: &str, found: &mut Vec<gtk4::Widget>) {
    if root.has_css_class(class) {
        found.push(root.clone());
    }
    let mut child = root.first_child();
    while let Some(c) = child {
        all(&c, class, found);
        child = c.next_sibling();
    }
}

/// The tray button whose tip is the item's title.
fn item(root: &gtk4::Widget, title: &str) -> gtk4::Button {
    let mut found = Vec::new();
    all(root, "zohara-tray-item", &mut found);
    found
        .into_iter()
        .find(|w| w.tooltip_text().as_deref() == Some(title))
        .and_then(|w| w.downcast().ok())
        .unwrap_or_else(|| panic!("no tray button {title}"))
}

#[test]
#[ignore = "needs a display, a private session bus and python3-gi"]
fn the_tray_shows_splits_and_drives_a_programs_icons() {
    gtk4::init().expect("a display");
    let dir = std::env::temp_dir().join(format!("zohara-tray-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (commands, out, hung_out) = (dir.join("commands"), dir.join("out"), dir.join("hung"));
    std::fs::write(&commands, "").unwrap();

    let told: Rc<RefCell<Vec<String>>> = Rc::default();
    let keep = Rc::clone(&told);
    let ctx = PartContext {
        on_event: Some(Rc::new(move |e: &str| keep.borrow_mut().push(e.to_owned()))),
        ..Default::default()
    };
    let part = build_part_with_context(&PartSpec::Tray { max_visible: None, hidden: Vec::new(), spacing: None, hover: false }, &ctx);
    let window = gtk4::Window::new();
    window.set_child(Some(&part));
    window.present();

    // a second tray, with one icon hidden by the person
    let hides = PartSpec::Tray { max_visible: Some(8), hidden: vec!["pretend 0".into()], spacing: Some(10), hover: true };
    let other = build_part_with_context(&hides, &PartContext::default());
    let beside = gtk4::Window::new();
    beside.set_child(Some(&other));
    beside.present();

    let last = |prefix: &str| told.borrow().iter().rev().find(|e| e.starts_with(prefix)).cloned().unwrap_or_default();
    let said = || std::fs::read_to_string(&out).unwrap_or_default();
    let send = |line: &str| {
        let mut f = std::fs::OpenOptions::new().append(true).open(&commands).unwrap();
        writeln!(f, "{line}").unwrap();
    };

    let _program = start(&commands, &out, 6, false);
    assert!(
        wait(|| last("tray:bar:") == "tray:bar:z0,z1,z2,z3" && last("tray:behind:") == "tray:behind:z4,z5")
            || wait(|| last("tray:bar:").matches('z').count() == 4 && last("tray:behind:").matches('z').count() == 2),
        "four on the bar and two behind: {:?} {}",
        told.borrow(),
        said()
    );
    let tips = |root: &gtk4::Widget| {
        let mut found = Vec::new();
        all(root, "zohara-tray-item", &mut found);
        found.iter().filter_map(|w| w.tooltip_text()).map(|t| t.to_string()).collect::<Vec<_>>()
    };
    assert!(wait(|| tips(&other).len() == 5), "all but the hidden one: {:?}", tips(&other));
    assert!(!tips(&other).iter().any(|t| t == "Pretend 0"), "the hidden one is nowhere");

    // the order is the order they registered in, which is not promised: take the titles as they fell
    let behind = last("tray:behind:")["tray:behind:".len()..].to_owned();
    let hidden: usize = behind.split(',').next().unwrap()[1..].parse().unwrap();

    send(&format!("status {hidden} NeedsAttention"));
    assert!(
        wait(|| last("tray:bar:").contains(&format!("z{hidden}"))),
        "attention comes to the bar: {:?}",
        told.borrow()
    );
    assert_eq!(last("tray:bar:").matches('z').count(), 4, "one active gave it room");
    assert!(item(&part, &format!("Pretend {hidden}")).has_css_class("zohara-tray-attention"));
    send(&format!("status {hidden} Passive"));
    assert!(wait(|| last("tray:behind:").contains(&format!("z{hidden}"))), "passive goes behind");

    item(&part, "Pretend 0").emit_clicked();
    assert!(wait(|| said().contains("z0 activate")), "a click activates: {}", said());

    // z1 has no Activate: the click opens its menu instead
    item(&part, "Pretend 1").emit_clicked();
    assert!(wait(|| last("tray:menu:") == "tray:menu:3:z1"), "the menu opens: {:?}", told.borrow());
    let mut popovers = Vec::new();
    all(&part, "zohara-task-list", &mut popovers);
    let mut row = popovers[0].first_child();
    while let Some(c) = &row {
        if let Some(button) = c.downcast_ref::<gtk4::Button>()
            && button.child().and_downcast::<gtk4::Label>().is_some_and(|l| l.text() == "Quit")
        {
            button.emit_clicked();
        }
        row = c.next_sibling();
    }
    assert!(wait(|| said().contains("z1 event 3 clicked")), "a menu click reaches it: {}", said());

    // a changed title keeps the same button
    let before = item(&part, "Pretend 0");
    send("title 0 Renamed");
    assert!(wait(|| before.tooltip_text().as_deref() == Some("Renamed")), "the button is changed, not made again");

    // a frozen program registers and never answers: it is not shown, and the others still work
    let _frozen = start(&commands, &hung_out, 1, true);
    assert!(wait(|| std::fs::read_to_string(&hung_out).is_ok_and(|s| s.contains("hung"))));
    let started = Instant::now();
    item(&part, "Pretend 2").emit_clicked();
    assert!(wait(|| said().contains("z2 activate")));
    assert!(started.elapsed() < Duration::from_secs(2), "the frozen one holds nothing up");

    // pixels are drawn from what was sent; pixels of the wrong length are refused and a plain icon stands in
    let image = |title: &str| item(&part, title).child().and_downcast::<gtk4::Image>().unwrap();
    assert!(image("Renamed").paintable().is_some_and(|p| p.is::<gtk4::gdk::MemoryTexture>()));
    assert_eq!(image("Pretend 1").icon_name().as_deref(), Some("application-x-executable-symbolic"));

    // an open menu goes with its program
    item(&part, "Pretend 1").emit_clicked();
    let menu_open = || {
        let mut lists = Vec::new();
        all(&part, "zohara-task-list", &mut lists);
        lists.first().is_some_and(|list| list.is_mapped())
    };
    assert!(wait(menu_open), "the menu opens again");
    send("leave 1");
    assert!(wait(|| !menu_open()), "the menu goes with its program");

    for n in [0, 2, 3, 4, 5] {
        send(&format!("leave {n}"));
    }
    assert!(wait(|| !part.is_visible()), "the icons go with their program: {:?}", told.borrow());

    // the bar goes: the part's widgets must go with it
    let weak = part.downgrade();
    window.destroy();
    drop((part, window, before, popovers, row));
    assert!(wait(|| weak.upgrade().is_none()), "the tray part is not kept alive");
    let _ = std::fs::remove_dir_all(&dir);
}
