//! The service on the session bus. It runs on the thread's GLib main loop, like the windows that show it.
//!
//! Where another program already answers `org.freedesktop.Notifications` (Plasma does), it is left to that one.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use gio::prelude::*;

use crate::store::{Notification, Request, Store};

pub const NAME: &str = "org.freedesktop.Notifications";
pub const PATH: &str = "/org/freedesktop/Notifications";

/// Why a notification was closed, as the specification numbers it.
const EXPIRED: u32 = 1;
const DISMISSED: u32 = 2;
const CLOSED: u32 = 3;
const UNDEFINED: u32 = 4;

const INTERFACE: &str = r#"<node><interface name="org.freedesktop.Notifications">
 <method name="Notify">
  <arg type="s" direction="in"/><arg type="u" direction="in"/><arg type="s" direction="in"/>
  <arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="as" direction="in"/>
  <arg type="a{sv}" direction="in"/><arg type="i" direction="in"/><arg type="u" direction="out"/>
 </method>
 <method name="CloseNotification"><arg type="u" direction="in"/></method>
 <method name="GetCapabilities"><arg type="as" direction="out"/></method>
 <method name="GetServerInformation">
  <arg type="s" direction="out"/><arg type="s" direction="out"/>
  <arg type="s" direction="out"/><arg type="s" direction="out"/>
 </method>
 <signal name="NotificationClosed"><arg type="u"/><arg type="u"/></signal>
 <signal name="ActionInvoked"><arg type="u"/><arg type="s"/></signal>
</interface></node>"#;

type Hook = Rc<dyn Fn()>;

/// The notifications and the service that takes them in.
#[derive(Default)]
pub struct Center {
    store: RefCell<Store>,
    bus: RefCell<Option<gio::DBusConnection>>,
    /// The name is ours: notifications come here.
    owned: Cell<bool>,
    changed: RefCell<Option<Hook>>,
}

impl Center {
    pub fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// Takes popups down when their time is up, from the program's main loop.
    fn watch_the_time(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(250), move || {
            let Some(center) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            center.expire(Instant::now());
            glib::ControlFlow::Continue
        });
    }

    /// Called after every change to the list or to who owns the name.
    pub fn set_changed(&self, hook: Rc<dyn Fn()>) {
        *self.changed.borrow_mut() = Some(hook);
    }

    fn changed(&self) {
        let hook = self.changed.borrow().clone();
        if let Some(hook) = hook {
            hook();
        }
    }

    pub fn owns_name(&self) -> bool {
        self.owned.get()
    }

    /// Looks at what is kept.
    pub fn with_store<T>(&self, look: impl FnOnce(&Store) -> T) -> T {
        look(&self.store.borrow())
    }

    /// Asks for the name on the session bus. Without a bus, or with the name taken, nothing else happens.
    pub fn serve_session(self: &Rc<Self>) {
        self.watch_the_time();
        let (acquired, got, lost) = (
            Rc::downgrade(self),
            Rc::downgrade(self),
            Rc::downgrade(self),
        );
        gio::bus_own_name(
            gio::BusType::Session,
            NAME,
            gio::BusNameOwnerFlags::DO_NOT_QUEUE,
            move |bus, _| register(&acquired, &bus),
            move |_, _| own(&got, true),
            move |_, _| own(&lost, false),
        );
    }

    /// The same on a connection of the caller's, who also calls `expire` when time passes.
    pub fn serve_on(self: &Rc<Self>, bus: &gio::DBusConnection) {
        register(&Rc::downgrade(self), bus);
        let (got, lost) = (Rc::downgrade(self), Rc::downgrade(self));
        gio::bus_own_name_on_connection(
            bus,
            NAME,
            gio::BusNameOwnerFlags::DO_NOT_QUEUE,
            move |_, _| own(&got, true),
            move |_, _| own(&lost, false),
        );
    }

    fn notify(&self, request: &Request<'_>, sender: &str) -> u32 {
        let (id, evicted) = self.store.borrow_mut().add(request, sender, Instant::now());
        if let Some(old) = evicted {
            self.tell_closed(&old, UNDEFINED);
        }
        self.changed();
        id
    }

    fn remove(&self, id: u32, reason: u32) {
        let gone = self.store.borrow_mut().close(id);
        if let Some(gone) = gone {
            self.tell_closed(&gone, reason);
            self.changed();
        }
    }

    /// The person put it away.
    pub fn dismiss(&self, id: u32) {
        self.remove(id, DISMISSED);
    }

    /// The person put all of them away.
    pub fn clear(&self) {
        let gone = self.store.borrow_mut().clear();
        for n in &gone {
            self.tell_closed(n, DISMISSED);
        }
        self.changed();
    }

    /// The person used an action. Only one the program offered is told back to it.
    pub fn invoke(&self, id: u32, key: &str) {
        let found = self
            .store
            .borrow()
            .get(id)
            .filter(|n| n.has_action(key))
            .map(|n| (n.sender.clone(), n.resident));
        let Some((sender, resident)) = found else {
            return;
        };
        self.emit(&sender, "ActionInvoked", &(id, key).to_variant());
        if !resident {
            self.dismiss(id);
        }
    }

    pub fn expire(&self, now: Instant) {
        let (changed, gone) = self.store.borrow_mut().expire(now);
        for n in &gone {
            self.tell_closed(n, EXPIRED);
        }
        if changed {
            self.changed();
        }
    }

    fn tell_closed(&self, n: &Notification, reason: u32) {
        self.emit(
            &n.sender,
            "NotificationClosed",
            &(n.id, reason).to_variant(),
        );
    }

    fn emit(&self, to: &str, signal: &str, args: &glib::Variant) {
        if let Some(bus) = self.bus.borrow().as_ref() {
            let to = (!to.is_empty()).then_some(to);
            // a program that has left the bus hears nothing, which is fine
            let _ = bus.emit_signal(to, PATH, NAME, signal, Some(args));
        }
    }

    fn call(
        &self,
        sender: &str,
        method: &str,
        args: &glib::Variant,
        reply: gio::DBusMethodInvocation,
    ) {
        match method {
            "Notify" => {
                let id = self.notify_from(args, sender);
                reply.return_value(Some(&(id,).to_variant()));
            }
            "CloseNotification" => {
                if let Some(id) = args.child_value(0).get::<u32>() {
                    self.remove(id, CLOSED);
                }
                reply.return_value(None);
            }
            // no "body-markup": text is shown as it is written
            "GetCapabilities" => {
                let can = vec!["actions", "body", "persistence"];
                reply.return_value(Some(&(can,).to_variant()));
            }
            "GetServerInformation" => {
                let info = ("zohara-shell", "Zohara", env!("CARGO_PKG_VERSION"), "1.2");
                reply.return_value(Some(&info.to_variant()));
            }
            _ => reply
                .return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", "no such method"),
        }
    }

    /// `args` has the signature of `Notify`; the bus library has checked it.
    fn notify_from(&self, args: &glib::Variant, sender: &str) -> u32 {
        let [app, icon, summary, body] = [0, 2, 3, 4].map(|i| args.child_value(i));
        let actions = args.child_value(5);
        // no more than are ever looked at
        let actions: Vec<glib::Variant> = (0..actions.n_children().min(32))
            .map(|i| actions.child_value(i))
            .collect();
        let mut request = Request {
            app: app.str().unwrap_or_default(),
            replaces: args.child_value(1).get().unwrap_or(0),
            icon: icon.str().unwrap_or_default(),
            summary: summary.str().unwrap_or_default(),
            body: body.str().unwrap_or_default(),
            actions: actions
                .iter()
                .map(|a| a.str().unwrap_or_default())
                .collect(),
            urgency: 1,
            timeout: args.child_value(7).get().unwrap_or(-1),
            ..Default::default()
        };
        let hints = glib::VariantDict::new(Some(&args.child_value(6)));
        let flag = |name| hints.lookup::<bool>(name).ok().flatten().unwrap_or(false);
        request.transient = flag("transient");
        request.resident = flag("resident");
        if let Ok(Some(urgency)) = hints.lookup::<u8>("urgency") {
            request.urgency = urgency;
        }
        let entry = hints.lookup::<String>("desktop-entry").ok().flatten();
        request.desktop_entry = entry.as_deref().unwrap_or_default();
        self.notify(&request, sender)
    }
}

fn own(center: &Weak<Center>, owned: bool) {
    let Some(center) = center.upgrade() else {
        return;
    };
    center.owned.set(owned);
    if !owned {
        eprintln!(
            "zohara-shell: not showing notifications: another program does, or there is no session bus"
        );
    }
    center.changed();
}

fn register(center: &Weak<Center>, bus: &gio::DBusConnection) {
    let info = gio::DBusNodeInfo::for_xml(INTERFACE)
        .ok()
        .and_then(|node| node.lookup_interface(NAME));
    let (Some(info), Some(strong)) = (info, center.upgrade()) else {
        return;
    };
    let weak = center.clone();
    let registered = bus
        .register_object(PATH, &info)
        .method_call(move |_, sender, _, _, method, args, reply| {
            if let Some(center) = weak.upgrade() {
                center.call(sender.unwrap_or_default(), method, &args, reply);
            }
        })
        .build();
    match registered {
        Ok(_) => *strong.bus.borrow_mut() = Some(bus.clone()),
        Err(e) => eprintln!("zohara-shell: no notifications: {e}"),
    }
}
