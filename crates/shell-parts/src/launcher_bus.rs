//! The launcher badges' side of the session bus: `LauncherEntry` updates and `NameOwnerChanged`, subscribed with gio, so
//! the sender and the values are the bus's own and nothing a program writes can pass for another message. Every message
//! is a program's own text: names are capped, values of the wrong type are left out and the programs kept are limited
//! (`shell_services::launcher`). Everything runs on the main loop.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gtk4::gio::{self, prelude::*};
use gtk4::glib::{self, Variant};
use shell_model::marks::{Badge, MOST_NAME, bounded};
use shell_services::launcher::{Event, Props, Store};

const LAUNCHER: &str = "com.canonical.Unity.LauncherEntry";
const BUS: &str = "org.freedesktop.DBus";
/// Most values read of one update: the launcher has five.
const MOST_VALUES: usize = 16;
/// Changes within this are told together, so that a program that floods the bus redraws the bar slowly.
const SETTLE: Duration = Duration::from_millis(100);

type Tell = dyn Fn(Vec<(String, Badge)>);

struct Watch {
    store: RefCell<Store>,
    /// the badges are about to be told
    telling: Cell<bool>,
    tell: Box<Tell>,
    subscriptions: RefCell<Vec<gio::SignalSubscription>>,
}

/// Watches for launcher signals for as long as the program runs, and calls `tell` with the badges after they changed.
pub fn watch(tell: impl Fn(Vec<(String, Badge)>) + 'static) {
    let watch = Rc::new(Watch {
        store: RefCell::default(),
        telling: Cell::new(false),
        tell: Box::new(tell),
        subscriptions: RefCell::default(),
    });
    gio::bus_get(gio::BusType::Session, gio::Cancellable::NONE, move |got| match got {
        Ok(connection) => subscribe(&watch, &connection),
        Err(e) => eprintln!("zohara-shell: launcher badges: {e}"),
    });
}

fn subscribe(watch: &Rc<Watch>, connection: &gio::DBusConnection) {
    let updates = Rc::clone(watch);
    let update = connection.subscribe_to_signal(
        None,
        Some(LAUNCHER),
        Some("Update"),
        None,
        None,
        gio::DBusSignalFlags::NONE,
        move |signal| {
            if let Some(event) = update_of(signal.sender_name, signal.parameters) {
                apply(&updates, event);
            }
        },
    );
    let names = Rc::clone(watch);
    let gone = connection.subscribe_to_signal(
        Some(BUS),
        Some(BUS),
        Some("NameOwnerChanged"),
        None,
        None,
        gio::DBusSignalFlags::NONE,
        move |signal| {
            if let Some(event) = gone_of(signal.parameters) {
                apply(&names, event);
            }
        },
    );
    watch.subscriptions.borrow_mut().extend([update, gone]);
}

fn apply(watch: &Rc<Watch>, event: Event) {
    watch.store.borrow_mut().apply(event);
    if watch.telling.replace(true) {
        return;
    }
    let watch = Rc::clone(watch);
    glib::timeout_add_local_once(SETTLE, move || {
        watch.telling.set(false);
        let badges = watch.store.borrow().badges();
        (watch.tell)(badges);
    });
}

/// Calls `changed` when the file is written, put in place or removed. It is watched for as long as the answer is held.
pub fn watch_file(path: &Path, changed: impl Fn() + 'static) -> Option<gio::FileMonitor> {
    let monitor = gio::File::for_path(path)
        .monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
        .inspect_err(|e| eprintln!("zohara-shell: {} is not watched: {e}", path.display()))
        .ok()?;
    monitor.set_rate_limit(100);
    monitor.connect_changed(move |_, _, _, _| changed());
    Some(monitor)
}

/// An update, `(sa{sv})`: the launcher name and its values.
fn update_of(sender: &str, parameters: &Variant) -> Option<Event> {
    if parameters.type_().as_str() != "(sa{sv})" {
        return None;
    }
    let name = parameters.child_value(0);
    let name = name.str()?;
    let app = bounded(name.strip_prefix("application://").unwrap_or(name), MOST_NAME);
    let values = parameters.child_value(1);
    let mut change = Props::default();
    for i in 0..values.n_children().min(MOST_VALUES) {
        let entry = values.child_value(i);
        if let (Some(key), Some(value)) = (entry.child_value(0).str(), entry.child_value(1).as_variant()) {
            set(&mut change, key, &value);
        }
    }
    (!app.is_empty()).then(|| Event::Update {
        sender: bounded(sender, MOST_NAME),
        app,
        change,
    })
}

/// Sets one value. One of another type, or too large for a count, is left out.
fn set(props: &mut Props, key: &str, value: &Variant) {
    let count = || {
        value
            .get::<i64>()
            .or_else(|| value.get::<i32>().map(i64::from))
            .or_else(|| value.get::<u32>().map(i64::from))
            .or_else(|| value.get::<u64>().and_then(|n| i64::try_from(n).ok()))
    };
    match key {
        "count" => props.count = count().or(props.count),
        "count-visible" => props.count_visible = value.get().or(props.count_visible),
        "progress" => props.progress = value.get().or(props.progress),
        "progress-visible" => props.progress_visible = value.get().or(props.progress_visible),
        "urgent" => props.urgent = value.get().or(props.urgent),
        _ => {}
    }
}

/// `NameOwnerChanged` (name, old owner, new owner): the name is gone when it has no new owner.
fn gone_of(parameters: &Variant) -> Option<Event> {
    let (name, _, new) = parameters.get::<(String, String, String)>()?;
    (new.is_empty() && !name.is_empty()).then(|| Event::Gone {
        name: bounded(&name, MOST_NAME),
    })
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use gtk4::glib::{VariantDict, variant::ToVariant};

    use super::*;

    fn message(name: &str, values: &[(&str, Variant)]) -> Variant {
        let dict = VariantDict::new(None);
        for (key, value) in values {
            dict.insert_value(key, value);
        }
        Variant::tuple_from_iter([name.to_variant(), dict.end()])
    }

    #[test]
    fn an_update_is_read_with_its_program_and_its_values() {
        let values = [
            ("count", 150i64.to_variant()),
            ("count-visible", true.to_variant()),
            ("progress", 0.25.to_variant()),
            ("urgent", false.to_variant()),
        ];
        let found = update_of(":1.1", &message("application://firefox.desktop", &values));
        let change = Props {
            count: Some(150),
            count_visible: Some(true),
            progress: Some(0.25),
            progress_visible: None,
            urgent: Some(false),
        };
        assert_eq!(
            found,
            Some(Event::Update {
                sender: ":1.1".into(),
                app: "firefox.desktop".into(),
                change
            })
        );
    }

    #[test]
    fn a_wrong_type_a_huge_count_or_a_line_break_forges_nothing() {
        let values = [("count", "150".to_variant()), ("progress", 0.5.to_variant())];
        let name = "a\nsignal sender=org.freedesktop.DBus";
        let Some(Event::Update { sender, app, change }) = update_of(":1.7", &message(name, &values)) else {
            panic!("no update")
        };
        assert_eq!(sender, ":1.7");
        assert!(!app.contains('\n'), "{app}");
        assert_eq!((change.count, change.progress), (None, Some(0.5)));
        let huge = [("count", u64::MAX.to_variant())];
        let Some(Event::Update { change, .. }) = update_of(":1.7", &message("a", &huge)) else {
            panic!("no update")
        };
        assert_eq!(change.count, None);
        assert_eq!(update_of(":1.7", &message("", &[])), None);
        assert_eq!(update_of(":1.7", &"text".to_variant()), None);
    }

    #[test]
    fn a_name_is_gone_only_without_a_new_owner() {
        let gone = |name: &str, new: &str| gone_of(&(name, ":1.1", new).to_variant());
        assert_eq!(gone(":1.1", ""), Some(Event::Gone { name: ":1.1".into() }));
        assert_eq!(gone("org.example.a", ":1.2"), None);
    }

    /// Runs `context` until `done`, at most 5 s.
    fn wait(context: &glib::MainContext, done: impl Fn() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            context.iteration(false);
            if done() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    #[test]
    fn a_file_put_in_place_by_a_rename_is_seen() {
        let context = glib::MainContext::new();
        context
            .with_thread_default(|| {
                let dir = std::env::temp_dir().join(format!("zohara-watch-{}", std::process::id()));
                std::fs::create_dir_all(&dir).unwrap();
                let file = dir.join("attention");
                let seen: Rc<RefCell<String>> = Rc::default();
                let (keep, from) = (Rc::clone(&seen), file.clone());
                let _monitor = watch_file(&file, move || {
                    *keep.borrow_mut() = std::fs::read_to_string(&from).unwrap_or_default();
                })
                .unwrap();
                for text in ["one", "two"] {
                    std::fs::write(dir.join("new"), text).unwrap();
                    std::fs::rename(dir.join("new"), &file).unwrap();
                    assert!(wait(&context, || *seen.borrow() == text), "{text} was not seen");
                }
                std::fs::remove_dir_all(&dir).unwrap();
            })
            .unwrap();
    }

    /// A real bus, private: the sender stays until its badge was told, then leaves. Run it alone:
    /// `dbus-run-session cargo test -p shell-parts launcher_bus -- --ignored`
    #[test]
    #[ignore = "needs a session bus; run under dbus-run-session in the build container"]
    fn a_signal_on_the_bus_reaches_the_badges_and_leaves_with_its_name() {
        // the default context: the delay before telling is a timer of that one
        let context = glib::MainContext::default();
        let told: Rc<RefCell<Vec<Vec<(String, Badge)>>>> = Rc::default();
        let keep = Rc::clone(&told);
        watch(move |badges| keep.borrow_mut().push(badges));
        let start = Instant::now();
        wait(&context, || start.elapsed() > Duration::from_secs(1));
        let address = gio::dbus_address_get_for_bus_sync(gio::BusType::Session, gio::Cancellable::NONE).unwrap();
        let flags = gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
            | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION;
        let sender =
            gio::DBusConnection::for_address_sync(&address, flags, None, gio::Cancellable::NONE).unwrap();
        let update = message("application://zohara-test.desktop", &[("count", 42i64.to_variant())]);
        sender
            .emit_signal(None, "/com/canonical/unity/launcherentry/7", LAUNCHER, "Update", Some(&update))
            .unwrap();
        sender.flush_sync(gio::Cancellable::NONE).unwrap();
        let shown = || {
            let told = told.borrow();
            told.iter().any(|b| b.iter().any(|(app, badge)| app == "zohara-test.desktop" && badge.count == Some(42)))
        };
        assert!(wait(&context, shown), "the badge did not appear");
        sender.close_sync(gio::Cancellable::NONE).unwrap();
        let gone = || told.borrow().last().is_some_and(Vec::is_empty);
        assert!(wait(&context, gone), "the badge did not leave with its name");
    }
}
