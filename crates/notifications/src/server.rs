//! The service on the session bus. It runs on the thread's GLib main loop, like the windows that show it.
//!
//! Where another program already answers `org.freedesktop.Notifications` (Plasma does), it is left to that one.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant, SystemTime};

use gio::prelude::*;

use crate::settings::{self, Program, Settings};
use crate::sound;
use crate::store::{Notification, Request, Store};
use crate::clean;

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
 <signal name="NotificationReplied"><arg type="u"/><arg type="s"/></signal>
</interface></node>"#;

type Hook = Rc<dyn Fn()>;
/// What the shell does when an action of one of its own notifications is used: it is told the action's key.
pub type OwnAction = Rc<dyn Fn(u32, &str)>;
/// Called with the sound of each notification that has one.
type SoundHook = Rc<dyn Fn(&sound::Cue)>;
/// Called with the program's name for each new notification (not an update of one).
type ArrivedHook = Rc<dyn Fn(&str)>;

/// The notifications and the service that takes them in.
#[derive(Default)]
pub struct Center {
    store: RefCell<Store>,
    bus: RefCell<Option<gio::DBusConnection>>,
    /// The name is ours: notifications come here.
    owned: Cell<bool>,
    changed: RefCell<Option<Hook>>,
    sound: RefCell<Option<SoundHook>>,
    arrived: RefCell<Option<ArrivedHook>>,
    /// Told when a program leaves the bus.
    leavers: RefCell<Option<gio::SignalSubscription>>,
    /// The notifications the shell made itself and what their actions do. No other program hears of them.
    own: RefCell<HashMap<u32, OwnAction>>,
    /// What the person set for each program, from its state file.
    settings: RefCell<Settings>,
    /// Whether do not disturb is on; the shell knows. Without a source it is off.
    quiet: RefCell<Option<Rc<dyn Fn() -> bool>>>,
    presenting: RefCell<Option<Rc<dyn Fn() -> bool>>>,
}

impl Center {
    pub fn new() -> Rc<Self> {
        let center = Self::default();
        if let Some(path) = settings::default_path() {
            *center.settings.borrow_mut() = Settings::load(&path);
        }
        // a test cannot wait an hour
        if let Some(seconds) = std::env::var("ZOHARA_SNOOZE_SECONDS").ok().and_then(|s| s.parse().ok()) {
            center.store.borrow_mut().set_snooze(Duration::from_secs(seconds));
        }
        Rc::new(center)
    }

    /// How long a popup stays when its program does not say.
    pub fn set_usual(&self, stays: Duration) {
        self.store.borrow_mut().set_usual(stays);
    }

    /// What is set for a program.
    pub fn program(&self, app: &str) -> Program {
        self.settings.borrow().get(app)
    }

    /// Sets what is kept for a program and writes the state file.
    pub fn set_program(&self, app: &str, program: Program) -> std::io::Result<()> {
        let mut settings = self.settings.borrow().clone();
        if !settings.set(app, program) {
            return Err(std::io::Error::other("no name, or too many programs have settings"));
        }
        *self.settings.borrow_mut() = settings.clone();
        self.changed();
        match settings::default_path() {
            Some(path) => settings.save(&path),
            None => Ok(()),
        }
    }

    pub fn set_quiet_source(&self, source: Rc<dyn Fn() -> bool>) {
        *self.quiet.borrow_mut() = Some(source);
    }

    pub fn quiet_on(&self) -> bool {
        let source = self.quiet.borrow().clone();
        source.is_some_and(|on| on())
    }

    /// Says whether others are watching the screen (it is shared): then only what is critical pops up.
    pub fn set_presenting_source(&self, source: Rc<dyn Fn() -> bool>) {
        *self.presenting.borrow_mut() = Some(source);
    }

    pub fn presenting(&self) -> bool {
        let source = self.presenting.borrow().clone();
        source.is_some_and(|on| on())
    }

    /// The person answered in the box. Only one that asked for an answer is told it, and only its own program: `sender`
    /// is who asked when the box was drawn, and an id that is now another program's gets nothing.
    pub fn reply(&self, id: u32, sender: &str, text: &str) {
        let text = clean::line(text, clean::REPLY);
        let found = self
            .store
            .borrow()
            .get(id)
            .filter(|n| n.reply.is_some() && !n.sender.is_empty() && n.sender == sender)
            .map(|n| (n.sender.clone(), n.resident));
        let Some((sender, resident)) = found.filter(|_| !text.is_empty()) else {
            return;
        };
        self.emit(&sender, "NotificationReplied", &(id, text.as_str()).to_variant());
        if !resident {
            self.dismiss(id);
        }
    }

    /// Takes out all of one program's notifications, as the person asked for the whole group.
    pub fn clear_app(&self, app: &str) {
        let gone = self.store.borrow_mut().clear_app(app);
        for n in &gone {
            self.tell_closed(n, DISMISSED);
        }
        self.changed();
    }

    /// The person put it away for an hour.
    pub fn snooze(&self, id: u32) {
        let done = self.store.borrow_mut().snooze(id, SystemTime::now());
        if done {
            self.changed();
        }
    }

    /// The person opened a long one: it stays while they read. Nothing to draw again.
    pub fn hold(&self, id: u32) {
        self.store.borrow_mut().hold(id);
    }

    pub fn release(&self, id: u32) {
        self.store.borrow_mut().release(id, Instant::now());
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

    /// Called with the name of the program each new notification comes from (the lock screen's count).
    pub fn set_arrived(&self, hook: ArrivedHook) {
        *self.arrived.borrow_mut() = Some(hook);
    }

    /// Called with the sound each new notification asks for; whether it plays is for the hook to decide.
    pub fn set_sound(&self, hook: SoundHook) {
        *self.sound.borrow_mut() = Some(hook);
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

    /// The most pop-ups at once.
    pub fn set_most(&self, most: usize) {
        self.store.borrow_mut().set_most(most);
        self.changed();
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

    /// A notification of the shell's own, silent: in the list, and a popup only when `popup`. `action` is called for
    /// its buttons.
    pub fn post_own(&self, request: &Request<'_>, popup: bool, action: OwnAction) -> u32 {
        let (id, evicted) = self.store.borrow_mut().add(request, "", Instant::now());
        if !popup {
            self.store.borrow_mut().without_popup(id);
        }
        self.own.borrow_mut().insert(id, action);
        if let Some(old) = evicted {
            self.tell_closed(&old, UNDEFINED);
        }
        self.changed();
        id
    }

    fn notify(&self, request: &Request<'_>, sender: &str) -> u32 {
        // a program cannot take over one of the shell's own: its labels would stand on the shell's buttons
        let mut request = request.clone();
        // nor one of another program; a `value` for an id that is not there is not an update, and may sound
        if self.own.borrow().contains_key(&request.replaces)
            || !self.store.borrow().replaceable(request.replaces, sender, request.app)
        {
            request.replaces = 0;
        }
        let request = &request;
        let (id, evicted) = self.store.borrow_mut().add(request, sender, Instant::now());
        if let Some(old) = evicted {
            self.tell_closed(&old, UNDEFINED);
        }
        // the program's settings, and do not disturb, decide whether it pops up and whether it sounds
        let program = self.settings.borrow().get(request.app);
        let through = program.comes_through(self.quiet_on(), self.presenting(), request.urgency >= 2);
        if !program.popups || !through {
            self.store.borrow_mut().without_popup(id);
            // one that is not to be kept and is not shown has nowhere to be
            if request.transient && !self.store.borrow().is_snoozed(id) {
                let gone = self.store.borrow_mut().close(id);
                if let Some(gone) = gone {
                    self.tell_closed(&gone, EXPIRED);
                }
            }
        }
        if request.replaces == 0
            && let Some(hook) = self.arrived.borrow().clone()
        {
            hook(request.app);
        }
        self.changed();
        // what was put away makes no sound either
        let away = self.store.borrow().is_snoozed(id);
        let sounds = program.sound && through;
        if let Some(cue) = sound::cue_for(request).filter(|_| !away && sounds) {
            let hook = self.sound.borrow().clone();
            if let Some(hook) = hook {
                hook(&cue);
            }
        }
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
        let own = self.own.borrow().get(&id).cloned();
        if let Some(own) = own {
            own(id, key);
            return;
        }
        self.emit(&sender, "ActionInvoked", &(id, key).to_variant());
        if !resident {
            self.dismiss(id);
        }
    }

    pub fn expire(&self, now: Instant) {
        let woken = self.store.borrow_mut().wake(now, SystemTime::now());
        let (changed, gone) = self.store.borrow_mut().expire(now);
        for n in &gone {
            self.tell_closed(n, EXPIRED);
        }
        if changed || woken {
            self.changed();
        }
    }

    fn tell_closed(&self, n: &Notification, reason: u32) {
        // the shell's own has no program to tell, and an empty name would tell everyone
        if self.own.borrow_mut().remove(&n.id).is_some() {
            return;
        }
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
            // of the markup only bold, italic and web links are read (`markup`)
            "GetCapabilities" => {
                let can = vec![
                    "action-icons", "actions", "body", "body-hyperlinks", "body-markup", "inline-reply", "persistence",
                ];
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
        request.action_icons = flag("action-icons");
        if let Ok(Some(urgency)) = hints.lookup::<u8>("urgency") {
            request.urgency = urgency;
        }
        let entry = hints.lookup::<String>("desktop-entry").ok().flatten();
        request.desktop_entry = entry.as_deref().unwrap_or_default();
        request.suppress_sound = flag("suppress-sound");
        request.value = hints.lookup::<i32>("value").ok().flatten();
        let name = hints.lookup::<String>("sound-name").ok().flatten();
        request.sound_name = name.as_deref().unwrap_or_default();
        let file = hints.lookup::<String>("sound-file").ok().flatten();
        request.sound_file = file.as_deref().unwrap_or_default();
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
    let (weak, left) = (center.clone(), center.clone());
    let registered = bus
        .register_object(PATH, &info)
        .method_call(move |_, sender, _, _, method, args, reply| {
            if let Some(center) = weak.upgrade() {
                center.call(sender.unwrap_or_default(), method, &args, reply);
            }
        })
        .build();
    let bus_name = "org.freedesktop.DBus";
    let leavers = bus.subscribe_to_signal(
        Some(bus_name),
        Some(bus_name),
        Some("NameOwnerChanged"),
        Some("/org/freedesktop/DBus"),
        None,
        gio::DBusSignalFlags::NONE,
        move |signal| {
            let names = signal.parameters.get::<(String, String, String)>();
            if let (Some(center), Some((name, _, now))) = (left.upgrade(), names)
                && now.is_empty()
            {
                let asked = center.store.borrow_mut().sender_left(&name);
                if asked {
                    center.changed();
                }
            }
        },
    );
    *strong.leavers.borrow_mut() = Some(leavers);
    match registered {
        Ok(_) => *strong.bus.borrow_mut() = Some(bus.clone()),
        Err(e) => eprintln!("zohara-shell: no notifications: {e}"),
    }
}
