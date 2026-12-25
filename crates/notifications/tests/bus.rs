//! The service on a private bus of its own (`dbus-daemon`), never the session's.

use std::cell::RefCell;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gio::prelude::*;
use notifications::Center;
use notifications::server::{NAME, PATH};

struct Bus(Child, String);

impl Bus {
    fn start() -> Self {
        let mut child = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon");
        let mut address = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        Self(child, address.trim().to_owned())
    }

    fn connect(&self) -> gio::DBusConnection {
        gio::DBusConnection::for_address_sync(
            &self.1,
            gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
            None,
            gio::Cancellable::NONE,
        )
        .expect("connect")
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait(context: &glib::MainContext, until: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !until() {
        assert!(Instant::now() < end, "timed out");
        context.iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn call(
    context: &glib::MainContext,
    client: &gio::DBusConnection,
    method: &str,
    args: Option<glib::Variant>,
) -> glib::Variant {
    let reply = Rc::new(RefCell::new(None));
    let slot = Rc::clone(&reply);
    client.call(
        Some(NAME),
        PATH,
        NAME,
        method,
        args.as_ref(),
        None,
        gio::DBusCallFlags::NONE,
        5000,
        gio::Cancellable::NONE,
        move |r| *slot.borrow_mut() = Some(r),
    );
    wait(context, || reply.borrow().is_some());
    reply.take().unwrap().expect(method)
}

fn notify(summary: &str, replaces: u32, actions: &[&str]) -> glib::Variant {
    let hints = glib::VariantDict::new(None);
    hints.insert("urgency", 1u8);
    glib::Variant::tuple_from_iter([
        "test".to_variant(),
        replaces.to_variant(),
        "/etc/passwd".to_variant(),
        summary.to_variant(),
        "<b>body</b>".to_variant(),
        actions.to_variant(),
        hints.end(),
        0i32.to_variant(),
    ])
}

#[test]
fn programs_are_answered_and_told_what_happened() {
    let context = glib::MainContext::new();
    context
        .with_thread_default(|| {
            let bus = Bus::start();
            let center = Center::new();
            center.serve_on(&bus.connect());
            wait(&context, || center.owns_name());

            let client = bus.connect();
            let heard: Rc<RefCell<Vec<(String, String)>>> = Rc::default();
            let into = Rc::clone(&heard);
            #[allow(deprecated)]
            client.signal_subscribe(
                None,
                Some(NAME),
                None,
                Some(PATH),
                None,
                gio::DBusSignalFlags::NONE,
                move |_, _, _, _, signal, args| {
                    into.borrow_mut()
                        .push((signal.to_owned(), args.print(false).to_string()));
                },
            );

            let can = call(&context, &client, "GetCapabilities", None);
            let can: Vec<String> = can.child_value(0).get().unwrap();
            assert!(can.contains(&"body".to_owned()) && can.contains(&"body-markup".to_owned()));
            let info = call(&context, &client, "GetServerInformation", None);
            assert_eq!(info.child_value(3).str(), Some("1.2"));

            let long = "s".repeat(100_000);
            let args = notify(&long, 0, &["default", "Open", "reply", "Reply"]);
            let id: u32 = call(&context, &client, "Notify", Some(args))
                .child_value(0)
                .get()
                .unwrap();
            assert_eq!(id, 1);
            center.with_store(|s| {
                let n = s.get(id).unwrap();
                assert_eq!(n.summary.chars().count(), 200);
                assert_eq!(n.body, "body");
                assert!(n.runs.iter().all(|r| r.bold && r.link.is_none()));
                assert_eq!(n.icon, None);
            });

            // an action nobody offered says nothing
            center.invoke(id, "delete-everything");
            center.invoke(id, "reply");
            wait(&context, || heard.borrow().len() == 2);
            assert_eq!(heard.borrow()[0].0, "ActionInvoked");
            assert_eq!(heard.borrow()[0].1, "(1, 'reply')");
            assert_eq!(heard.borrow()[1].0, "NotificationClosed");
            assert_eq!(heard.borrow()[1].1, "(1, 2)");

            let id: u32 = call(&context, &client, "Notify", Some(notify("two", 0, &[])))
                .child_value(0)
                .get()
                .unwrap();
            call(
                &context,
                &client,
                "CloseNotification",
                Some((id,).to_variant()),
            );
            // closing what is not there is not an error
            call(
                &context,
                &client,
                "CloseNotification",
                Some((77u32,).to_variant()),
            );
            wait(&context, || heard.borrow().len() == 3);
            assert_eq!(heard.borrow()[2].1, "(2, 3)");
            assert_eq!(center.with_store(|s| s.len()), 0);
        })
        .unwrap();
}

#[test]
fn a_taken_name_is_left_to_its_owner() {
    let context = glib::MainContext::new();
    context
        .with_thread_default(|| {
            let bus = Bus::start();
            let first = Center::new();
            first.serve_on(&bus.connect());
            wait(&context, || first.owns_name());

            let second = Center::new();
            let told = Rc::new(std::cell::Cell::new(false));
            let flag = Rc::clone(&told);
            second.set_changed(Rc::new(move || flag.set(true)));
            second.serve_on(&bus.connect());
            wait(&context, || told.get());
            assert!(!second.owns_name());

            call(
                &context,
                &bus.connect(),
                "Notify",
                Some(notify("x", 0, &[])),
            );
            assert_eq!(first.with_store(|s| s.len()), 1);
            assert_eq!(second.with_store(|s| s.len()), 0);
        })
        .unwrap();
}
