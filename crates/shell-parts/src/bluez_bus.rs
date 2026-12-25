//! Bluetooth pairing on the system bus: the devices BlueZ can see while the "Add a device" page is open, the agent that
//! answers BlueZ's questions, and the pairing, forgetting and cancelling of a device. Everything runs on the main loop
//! and every call has a time limit (see `shell_model::bluez`). Discovery and the agent are on only while that page is
//! open. BlueZ is asked about, and answered for, only the device the person started from the page; any other request is
//! refused. A PIN or a passkey typed here is handed to BlueZ and never written to a log.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk4::gio;
use gtk4::glib::{self, Variant, VariantDict, VariantTy, variant::ToVariant};
pub use shell_model::bluez::{Ask, Found, Search};
use shell_model::bluez::{
    ASK_SECS, CALL_MS, CONNECT_MS, Kind, PAIR_MS, STOPPED, clean_name, error_sentence, is_device_path, kind_of, listed,
    passkey_text, passkey_typed, pin_ok, request_for,
};

const SERVICE: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const MANAGER: &str = "org.bluez.AgentManager1";
const OBJECTS: &str = "org.freedesktop.DBus.ObjectManager";
const PROPS: &str = "org.freedesktop.DBus.Properties";
const AGENT: &str = "org.bluez.Agent1";
const AGENT_PATH: &str = "/org/zohara/shell/bluez/agent";
const CAPABILITY: &str = "KeyboardDisplay";
/// Changes within this are read together, so that a burst of BlueZ's signals reads the objects once.
const SETTLE: Duration = Duration::from_millis(300);

const AGENT_XML: &str = r#"<node><interface name="org.bluez.Agent1">
<method name="Release"/>
<method name="RequestPinCode"><arg name="device" type="o" direction="in"/><arg name="pincode" type="s" direction="out"/></method>
<method name="DisplayPinCode"><arg name="device" type="o" direction="in"/><arg name="pincode" type="s" direction="in"/></method>
<method name="RequestPasskey"><arg name="device" type="o" direction="in"/><arg name="passkey" type="u" direction="out"/></method>
<method name="DisplayPasskey"><arg name="device" type="o" direction="in"/><arg name="passkey" type="u" direction="in"/><arg name="entered" type="q" direction="in"/></method>
<method name="RequestConfirmation"><arg name="device" type="o" direction="in"/><arg name="passkey" type="u" direction="in"/></method>
<method name="RequestAuthorization"><arg name="device" type="o" direction="in"/></method>
<method name="AuthorizeService"><arg name="device" type="o" direction="in"/><arg name="uuid" type="s" direction="in"/></method>
<method name="Cancel"/>
</interface></node>"#;

/// A question BlueZ waits on (or a code only shown), as the page needs it.
pub struct Question {
    pub ask: Ask,
    /// the device's object path
    pub device: String,
    /// its name as shown
    pub name: String,
    /// whether the person can answer (a code only shown cannot be)
    pub answerable: bool,
}

struct Pending {
    serial: u64,
    device: String,
    name: String,
    ask: Ask,
    /// the call BlueZ waits on; None for a code that is only shown
    reply: Option<gio::DBusMethodInvocation>,
}

/// What one reading of BlueZ's objects found.
#[derive(Default)]
struct Read {
    /// the adapter's path and whether it is on
    adapter: Option<(String, bool)>,
    /// devices not paired yet, with names
    found: Vec<Found>,
    /// every device with a name, paired or not
    names: Vec<(String, String)>,
}

#[derive(Default)]
struct Inner {
    connection: RefCell<Option<gio::DBusConnection>>,
    subscriptions: RefCell<Vec<gio::SignalSubscription>>,
    /// watches who owns BlueZ's name, while the page is open
    watch: RefCell<Option<gio::WatcherId>>,
    /// the unique name BlueZ has on the bus: only its calls reach the agent
    owner: RefCell<Option<String>>,
    adapter: RefCell<Option<String>>,
    search: Cell<Option<Search>>,
    found: RefCell<Vec<Found>>,
    names: RefCell<Vec<(String, String)>>,
    scanning: Cell<bool>,
    /// the agent is registered with BlueZ
    registered: Cell<bool>,
    /// the device the person started from the page: pairing, then connecting
    started: RefCell<Option<String>>,
    pending: RefCell<Option<Pending>>,
    /// the device took back its question: the pairing is over on its side
    stopped: Cell<bool>,
    serial: Cell<u64>,
    refresh_due: Cell<bool>,
    listeners: RefCell<Vec<Box<dyn Fn() -> bool>>>,
    telling: Cell<bool>,
}

/// The pairing side of Bluetooth, one for the program.
#[derive(Clone)]
pub struct Bluez(Rc<Inner>);

thread_local! {
    static BLUEZ: RefCell<Option<Bluez>> = const { RefCell::new(None) };
}

impl Bluez {
    /// The one pairing side of this program, started the first time the page is opened.
    pub fn get() -> Bluez {
        BLUEZ.with(|b| {
            b.borrow_mut()
                .get_or_insert_with(|| {
                    let bluez = Bluez(Rc::default());
                    bluez.start();
                    bluez
                })
                .clone()
        })
    }

    /// Stops discovery and the agent when the shell ends. Does nothing when no page was ever opened.
    pub fn shut_down() {
        let bluez = BLUEZ.with(|b| b.borrow().clone());
        if let Some(bluez) = bluez {
            bluez.scan_stop();
        }
    }

    /// Calls `listener` after each change of what the page shows, until it answers false.
    pub fn on_change(&self, listener: impl Fn() -> bool + 'static) {
        self.0.listeners.borrow_mut().push(Box::new(listener));
    }

    /// Where the search stands; None while it has not been looked at.
    pub fn search(&self) -> Option<Search> {
        self.0.search.get()
    }

    pub fn scanning(&self) -> bool {
        self.0.scanning.get()
    }

    /// The devices that can be paired, by name.
    pub fn found(&self) -> Vec<Found> {
        self.0.found.borrow().clone()
    }

    /// The device being paired or connected from the page, by its path.
    pub fn started(&self) -> Option<String> {
        self.0.started.borrow().clone()
    }

    /// Whether the device stopped the pairing while a question of it was on the page.
    pub fn stopped(&self) -> bool {
        self.0.stopped.get()
    }

    /// The question on the page, if BlueZ is asking or showing a code.
    pub fn question(&self) -> Option<Question> {
        self.0.pending.borrow().as_ref().map(|p| Question {
            ask: p.ask.clone(),
            device: p.device.clone(),
            name: p.name.clone(),
            answerable: p.reply.is_some(),
        })
    }

    /// Starts looking for devices and answering BlueZ for the page. Stays on until `scan_stop`.
    pub fn scan_start(&self) {
        if self.0.scanning.replace(true) {
            return;
        }
        self.changed();
        if self.0.connection.borrow().is_some() {
            self.start_scan();
        }
    }

    /// Stops looking, takes the agent away and refuses what is held. A pairing under way is cancelled.
    pub fn scan_stop(&self) {
        if !self.0.scanning.replace(false) {
            return;
        }
        if let Some(watch) = self.0.watch.borrow_mut().take() {
            gio::bus_unwatch_name(watch);
        }
        self.drop_pending();
        let started = self.0.started.borrow().clone();
        if let Some(device) = started {
            self.cancel_pairing(&device);
        }
        let Some(connection) = self.0.connection.borrow().clone() else {
            self.changed();
            return;
        };
        if let Some(adapter) = self.0.adapter.borrow().clone() {
            plain_call(&connection, SERVICE, &adapter, ADAPTER, "StopDiscovery", None);
        }
        // the agent goes also when the adapter went first
        if self.0.registered.replace(false) {
            let arg = parse("(o)", &format!("('{AGENT_PATH}',)"));
            plain_call(&connection, SERVICE, "/org/bluez", MANAGER, "UnregisterAgent", arg);
        }
        self.0.owner.borrow_mut().take();
        self.changed();
    }

    /// Pairs the device, trusts it and connects it. `done` gets the sentence for the page when it fails.
    pub fn pair(&self, path: &str, done: impl FnOnce(Result<(), String>) + 'static) {
        let Some(connection) = self.0.connection.borrow().clone() else {
            return done(Err(Search::Unavailable.sentence().to_owned()));
        };
        if !is_device_path(path) {
            return done(Err("Could not pair.".to_owned()));
        }
        if self.0.started.borrow().is_some() {
            return done(Err("Another pairing is under way.".to_owned()));
        }
        *self.0.started.borrow_mut() = Some(path.to_owned());
        self.0.stopped.set(false);
        self.changed();
        let this = self.clone();
        let (device, later) = (path.to_owned(), connection.clone());
        call(&connection, SERVICE, path, DEVICE, "Pair", None, None, PAIR_MS, move |reply| match reply {
            Err(err) => {
                // no answer in time: BlueZ may still be at it, and would go on with nobody to ask
                if remote_name(&err).is_empty() {
                    this.cancel_pairing(&device);
                }
                this.finish();
                let why = if this.0.stopped.get() { STOPPED } else { error_sentence(&remote_name(&err)) };
                done(Err(why.to_owned()));
            }
            Ok(_) => this.trust_and_connect(&later, &device, done),
        });
    }

    fn trust_and_connect(&self, connection: &gio::DBusConnection, device: &str, done: impl FnOnce(Result<(), String>) + 'static) {
        let this = self.clone();
        let (connect_on, path) = (connection.clone(), device.to_owned());
        let trusted = (DEVICE, "Trusted", true.to_variant()).to_variant();
        call(connection, SERVICE, device, PROPS, "Set", Some(&trusted), None, CALL_MS, move |reply| {
            // a device that is paired but not trusted still connects; trust is asked again next time
            if let Err(err) = reply {
                eprintln!("zohara-shell: bluetooth: trust: {}", err.message());
            }
            call(&connect_on, SERVICE, &path, DEVICE, "Connect", None, None, CONNECT_MS, move |reply| {
                this.finish();
                done(reply.map(|_| ()).map_err(|_| "Paired, but it did not connect.".to_owned()));
            });
        });
    }

    /// Removes a paired device from this computer. `done` says whether BlueZ took it.
    pub fn forget(&self, path: &str, done: impl FnOnce(bool) + 'static) {
        let Some(connection) = self.0.connection.borrow().clone() else {
            return done(false);
        };
        let Some((adapter, _)) = path.rsplit_once('/').filter(|_| is_device_path(path)) else {
            return done(false);
        };
        let arg = parse("(o)", &format!("('{path}',)"));
        call(&connection, SERVICE, adapter, ADAPTER, "RemoveDevice", arg.as_ref(), None, CALL_MS, move |reply| {
            done(reply.is_ok());
        });
        self.changed();
    }

    /// Cancels the pairing the person started, and refuses what is held.
    pub fn cancel(&self) {
        let started = self.0.started.borrow().clone();
        self.drop_pending();
        if let Some(device) = started {
            self.cancel_pairing(&device);
        }
    }

    fn cancel_pairing(&self, device: &str) {
        if let Some(connection) = self.0.connection.borrow().clone() {
            plain_call(&connection, SERVICE, device, DEVICE, "CancelPairing", None);
        }
    }

    /// Yes or No to the question that has buttons. False when nothing of the kind is waiting.
    pub fn answer(&self, yes: bool) -> bool {
        let Some(pending) = self.take_answerable(|ask| matches!(ask, Ask::Compare(_) | Ask::Allow)) else {
            return false;
        };
        match pending.reply {
            Some(reply) if yes => reply.return_value(None),
            Some(reply) => reply.return_dbus_error(REJECTED, "refused on the page"),
            None => {}
        }
        self.changed();
        true
    }

    /// A PIN or a passkey typed on the page. False (and the question stays) when it is not one BlueZ takes.
    pub fn answer_text(&self, text: &str) -> bool {
        let wanted = |ask: &Ask| match ask {
            Ask::Pin => pin_ok(text),
            Ask::Passkey => passkey_typed(text).is_some(),
            _ => false,
        };
        let Some(pending) = self.take_answerable(wanted) else {
            return false;
        };
        if let Some(reply) = pending.reply {
            match pending.ask {
                Ask::Pin => reply.return_value(Some(&(text.trim().to_owned(),).to_variant())),
                _ => reply.return_value(Some(&(passkey_typed(text).unwrap_or_default(),).to_variant())),
            }
        }
        self.changed();
        true
    }

    /// Takes the question when it is one the person can answer and `wanted` takes it.
    fn take_answerable(&self, wanted: impl Fn(&Ask) -> bool) -> Option<Pending> {
        let mut slot = self.0.pending.borrow_mut();
        let ok = slot.as_ref().is_some_and(|p| p.reply.is_some() && wanted(&p.ask));
        if ok { slot.take() } else { None }
    }

    fn start(&self) {
        let this = self.clone();
        gio::bus_get(gio::BusType::System, gio::Cancellable::NONE, move |got| match got {
            Ok(connection) => this.connected(connection),
            Err(err) => {
                eprintln!("zohara-shell: bluetooth: {err}");
                this.0.search.set(Some(Search::Unavailable));
                this.changed();
            }
        });
    }

    fn connected(&self, connection: gio::DBusConnection) {
        *self.0.connection.borrow_mut() = Some(connection.clone());
        self.subscribe(&connection);
        if let Err(err) = self.export_agent(&connection) {
            eprintln!("zohara-shell: bluetooth: {err}");
        }
        if self.0.scanning.get() {
            self.start_scan();
        }
    }

    /// The agent object is there from the start; BlueZ is told about it only while the page is open.
    fn export_agent(&self, connection: &gio::DBusConnection) -> Result<(), glib::Error> {
        let info = gio::DBusNodeInfo::for_xml(AGENT_XML)?;
        let Some(interface) = info.lookup_interface(AGENT) else {
            return Ok(());
        };
        let this = self.clone();
        connection
            .register_object(AGENT_PATH, &interface)
            .method_call(move |_, sender, _, _, method, args, invocation| {
                this.agent_call(sender.unwrap_or_default(), method, &args, invocation);
            })
            .build()?;
        Ok(())
    }

    fn subscribe(&self, connection: &gio::DBusConnection) {
        let (added, changed) = (self.clone(), self.clone());
        let objects = connection.subscribe_to_signal(
            Some(SERVICE),
            Some(OBJECTS),
            None,
            None,
            None,
            gio::DBusSignalFlags::NONE,
            move |_| added.refresh_soon(),
        );
        let props = connection.subscribe_to_signal(
            Some(SERVICE),
            Some(PROPS),
            Some("PropertiesChanged"),
            None,
            None,
            gio::DBusSignalFlags::NONE,
            move |_| changed.refresh_soon(),
        );
        self.0.subscriptions.borrow_mut().extend([objects, props]);
    }

    /// Follows who BlueZ is on the bus, also over a restart of it, until the page is left.
    fn start_scan(&self) {
        let Some(connection) = self.0.connection.borrow().clone() else {
            return;
        };
        let (came, went) = (self.clone(), self.clone());
        let watch = gio::bus_watch_name_on_connection(
            &connection,
            SERVICE,
            gio::BusNameWatcherFlags::AUTO_START,
            move |_, _, owner| came.owner_came(owner),
            move |_, _| went.owner_went(),
        );
        if let Some(old) = self.0.watch.borrow_mut().replace(watch) {
            gio::bus_unwatch_name(old);
        }
    }

    /// BlueZ is there: its devices are read, then it is looked and the agent registered.
    fn owner_came(&self, owner: &str) {
        *self.0.owner.borrow_mut() = Some(owner.to_owned());
        self.read_then(Bluez::begin_looking);
    }

    /// BlueZ is gone, and with it its question, the agent's registration, the discovery and the devices.
    fn owner_went(&self) {
        self.0.owner.borrow_mut().take();
        self.0.adapter.borrow_mut().take();
        self.0.found.borrow_mut().clear();
        self.0.names.borrow_mut().clear();
        self.0.registered.set(false);
        self.drop_pending();
        self.0.search.set(Some(Search::NoService));
        self.changed();
    }

    fn begin_looking(&self) {
        // once: it is also asked after every change, for an adapter switched on while the page is open
        if !self.0.scanning.get() || self.0.registered.get() {
            return;
        }
        let Some(connection) = self.0.connection.borrow().clone() else {
            return;
        };
        let Some(adapter) = self.0.adapter.borrow().clone() else {
            return;
        };
        plain_call_with(&connection, SERVICE, &adapter, ADAPTER, "StartDiscovery", None, |reply| {
            // another program searching at the same time is fine: the devices come anyway
            if let Err(err) = reply
                && remote_name(&err) != "org.bluez.Error.InProgress"
            {
                eprintln!("zohara-shell: bluetooth: discovery: {}", err.message());
            }
        });
        let arg = parse("(o)", &format!("('{AGENT_PATH}',)"));
        plain_call(&connection, SERVICE, "/org/bluez", MANAGER, "RegisterAgent", parse("(os)", &format!("('{AGENT_PATH}', '{CAPABILITY}')")));
        plain_call(&connection, SERVICE, "/org/bluez", MANAGER, "RequestDefaultAgent", arg);
        self.0.registered.set(true);
    }

    /// Reads BlueZ's objects (a few seconds at most), then does `then` when the adapter is there.
    fn read_then(&self, then: impl FnOnce(&Bluez) + 'static) {
        let Some(connection) = self.0.connection.borrow().clone() else {
            return;
        };
        let this = self.clone();
        call(&connection, SERVICE, "/", OBJECTS, "GetManagedObjects", None, VariantTy::new("(a{oa{sa{sv}}})").ok(), CALL_MS, move |reply| {
            match reply {
                Err(err) => {
                    let name = remote_name(&err);
                    let missing = name == "org.freedesktop.DBus.Error.ServiceUnknown"
                        || name == "org.freedesktop.DBus.Error.NameHasNoOwner";
                    this.0.search.set(Some(if missing { Search::NoService } else { Search::Unavailable }));
                    this.changed();
                }
                Ok(objects) => {
                    let read = read_objects(&objects.child_value(0));
                    let (adapter, on) = match &read.adapter {
                        Some((path, on)) => (Some(path.clone()), *on),
                        None => (None, false),
                    };
                    *this.0.adapter.borrow_mut() = adapter;
                    *this.0.found.borrow_mut() = listed(read.found);
                    *this.0.names.borrow_mut() = read.names;
                    let search = match (this.0.adapter.borrow().is_some(), on) {
                        (false, _) => Search::NoAdapter,
                        (true, false) => Search::Off,
                        (true, true) => Search::Looking,
                    };
                    this.0.search.set(Some(search));
                    // switched off or pulled out, BlueZ has stopped looking: it is asked again when it is back
                    if search != Search::Looking && this.0.registered.replace(false) {
                        if let Some(connection) = this.0.connection.borrow().as_ref() {
                            let arg = parse("(o)", &format!("('{AGENT_PATH}',)"));
                            plain_call(connection, SERVICE, "/org/bluez", MANAGER, "UnregisterAgent", arg);
                        }
                    }
                    this.changed();
                    if search == Search::Looking {
                        then(&this);
                    }
                }
            }
        });
    }

    /// Reads the objects again, a little later, when BlueZ says something changed while the page is open.
    fn refresh_soon(&self) {
        // with no owner there is nothing to read, and a call would start the service again
        if !self.0.scanning.get() || self.0.owner.borrow().is_none() || self.0.refresh_due.replace(true) {
            return;
        }
        let this = self.clone();
        glib::timeout_add_local_once(SETTLE, move || {
            this.0.refresh_due.set(false);
            if this.0.scanning.get() {
                this.read_then(Bluez::begin_looking);
            }
        });
    }

    /// BlueZ calls the agent. Only BlueZ itself, and only about the device the person started, is answered.
    fn agent_call(&self, sender: &str, method: &str, args: &Variant, invocation: gio::DBusMethodInvocation) {
        let from_bluez = !sender.is_empty() && self.0.owner.borrow().as_deref() == Some(sender);
        if !from_bluez {
            return invocation.return_dbus_error(REJECTED, "not from BlueZ");
        }
        let Some(call) = agent_request(method, args) else {
            return invocation.return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", "no such method");
        };
        let (device, wanted) = match call {
            AgentCall::Release => {
                self.0.registered.set(false);
                self.drop_pending();
                return invocation.return_value(None);
            }
            AgentCall::Cancel => {
                if self.0.pending.borrow().is_some() {
                    self.0.stopped.set(true);
                }
                self.drop_pending();
                return invocation.return_value(None);
            }
            AgentCall::About(device, wanted) => (device, wanted),
        };
        if !request_for(self.0.started.borrow().as_deref(), &device) {
            return invocation.return_dbus_error(REJECTED, "not asked for here");
        }
        let ask = match wanted {
            Wanted::Pin => Ask::Pin,
            Wanted::Passkey => Ask::Passkey,
            Wanted::Allow => Ask::Allow,
            Wanted::Compare(number) => match passkey_text(number) {
                Some(code) => Ask::Compare(code),
                None => return invocation.return_dbus_error(REJECTED, "no such code"),
            },
            Wanted::Show(code) => {
                invocation.return_value(None);
                if !code.is_empty() {
                    self.hold(&device, Ask::Type(code), None);
                }
                return;
            }
            Wanted::Service => return invocation.return_value(None),
        };
        self.hold(&device, ask, Some(invocation));
    }

    /// Holds a question for the page. A newer one takes the place of an older one, which is refused. A question with a
    /// reply is refused by itself after `ASK_SECS`.
    fn hold(&self, device: &str, ask: Ask, reply: Option<gio::DBusMethodInvocation>) {
        self.drop_pending();
        let serial = self.0.serial.get() + 1;
        self.0.serial.set(serial);
        let waits = reply.is_some();
        let name = self.name_of(device);
        *self.0.pending.borrow_mut() = Some(Pending { serial, device: device.to_owned(), name, ask, reply });
        if waits {
            let this = self.clone();
            glib::timeout_add_local_once(Duration::from_secs(ASK_SECS), move || {
                let stale = this.0.pending.borrow().as_ref().is_some_and(|p| p.serial == serial);
                if stale {
                    this.drop_pending();
                }
            });
        }
        self.changed();
    }

    /// Refuses the question on the page, if one waits. The code only shown is dropped.
    fn drop_pending(&self) {
        let pending = self.0.pending.borrow_mut().take();
        let had = pending.is_some();
        if let Some(Pending { reply: Some(reply), .. }) = pending {
            reply.return_dbus_error(REJECTED, "cancelled on the page");
        }
        if had {
            self.changed();
        }
    }

    fn finish(&self) {
        *self.0.started.borrow_mut() = None;
        self.drop_pending();
        self.changed();
    }

    fn name_of(&self, device: &str) -> String {
        self.0
            .names
            .borrow()
            .iter()
            .find(|(path, _)| path == device)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| "the device".to_owned())
    }

    /// Tells the listeners once the main loop is free, once for any number of changes.
    fn changed(&self) {
        if self.0.telling.replace(true) {
            return;
        }
        let bluez = self.clone();
        glib::idle_add_local_once(move || {
            bluez.0.telling.set(false);
            let mut kept = bluez.0.listeners.take();
            kept.retain(|listener| listener());
            kept.append(&mut bluez.0.listeners.borrow_mut());
            *bluez.0.listeners.borrow_mut() = kept;
        });
    }
}

const REJECTED: &str = "org.bluez.Error.Rejected";

/// One call of the agent, read from the bus.
#[derive(Debug, PartialEq)]
enum AgentCall {
    Release,
    Cancel,
    /// about a device, by its path
    About(String, Wanted),
}

/// What a call about a device wants.
#[derive(Debug, PartialEq)]
enum Wanted {
    Pin,
    Passkey,
    Allow,
    Compare(u32),
    /// a code only shown, "" when it cannot be
    Show(String),
    Service,
}

/// A call of the agent with its arguments. None for another method, or for arguments of another number or type: a value
/// is taken only after that, since glib panics on one that is not there.
fn agent_request(method: &str, args: &Variant) -> Option<AgentCall> {
    let signature = match method {
        "Release" | "Cancel" => "()",
        "RequestPinCode" | "RequestPasskey" | "RequestAuthorization" => "(o)",
        "DisplayPinCode" | "AuthorizeService" => "(os)",
        "RequestConfirmation" => "(ou)",
        "DisplayPasskey" => "(ouq)",
        _ => return None,
    };
    if args.type_().as_str() != signature {
        return None;
    }
    let wanted = match method {
        "Release" => return Some(AgentCall::Release),
        "Cancel" => return Some(AgentCall::Cancel),
        "RequestPinCode" => Wanted::Pin,
        "RequestPasskey" => Wanted::Passkey,
        "RequestAuthorization" => Wanted::Allow,
        "RequestConfirmation" => Wanted::Compare(args.child_value(1).get()?),
        "DisplayPinCode" => Wanted::Show(args.child_value(1).str().and_then(clean_name).unwrap_or_default()),
        "DisplayPasskey" => Wanted::Show(args.child_value(1).get::<u32>().and_then(passkey_text).unwrap_or_default()),
        _ => Wanted::Service,
    };
    let device = args.child_value(0).str()?.to_owned();
    Some(AgentCall::About(device, wanted))
}

/// The name BlueZ or the bus gave for a failed call (`org.bluez.Error.X`), or "" when it gave none.
fn remote_name(err: &glib::Error) -> String {
    gio::DBusError::remote_error(err).map(|name| name.to_string()).unwrap_or_default()
}

/// A call with a time limit whose answer goes to `done`.
#[allow(clippy::too_many_arguments)]
fn call(
    connection: &gio::DBusConnection,
    dest: &str,
    path: &str,
    interface: &str,
    method: &str,
    args: Option<&Variant>,
    reply: Option<&VariantTy>,
    ms: u32,
    done: impl FnOnce(Result<Variant, glib::Error>) + 'static,
) {
    connection.call(
        Some(dest),
        path,
        interface,
        method,
        args,
        reply,
        gio::DBusCallFlags::NONE,
        ms as i32,
        gio::Cancellable::NONE,
        done,
    );
}

/// A call whose answer is not needed. Failures are logged without the arguments.
fn plain_call(connection: &gio::DBusConnection, dest: &str, path: &str, interface: &str, method: &str, args: Option<Variant>) {
    let name = method.to_owned();
    plain_call_with(connection, dest, path, interface, method, args, move |reply| {
        if let Err(err) = reply {
            eprintln!("zohara-shell: bluetooth: {name}: {}", remote_name(&err));
        }
    });
}

fn plain_call_with(
    connection: &gio::DBusConnection,
    dest: &str,
    path: &str,
    interface: &str,
    method: &str,
    args: Option<Variant>,
    done: impl FnOnce(Result<Variant, glib::Error>) + 'static,
) {
    call(connection, dest, path, interface, method, args.as_ref(), None, CALL_MS, done);
}

/// A variant of the given type from text the code wrote itself (object paths and fixed names only).
fn parse(ty: &str, text: &str) -> Option<Variant> {
    Variant::parse(VariantTy::new(ty).ok(), text).ok()
}

/// Whether a path is an adapter's: `/org/bluez/hciN`.
fn is_adapter_path(path: &str) -> bool {
    path.strip_prefix("/org/bluez/hci")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The devices and the adapter from BlueZ's `a{oa{sa{sv}}}`. A property of a wrong type is as if it were not there.
fn read_objects(objects: &Variant) -> Read {
    let mut read = Read::default();
    for i in 0..objects.n_children() {
        let entry = objects.child_value(i);
        let path = entry.child_value(0).str().unwrap_or_default().to_owned();
        let interfaces = entry.child_value(1);
        for j in 0..interfaces.n_children() {
            let pair = interfaces.child_value(j);
            let name = pair.child_value(0);
            let props = pair.child_value(1);
            let dict = VariantDict::new(Some(&props));
            let text = |key: &str| dict.lookup_value(key, None).and_then(|v| v.str().map(str::to_owned)).unwrap_or_default();
            match name.str() {
                Some(ADAPTER) if is_adapter_path(&path) => {
                    let on = dict.lookup_value("Powered", None).and_then(|v| v.get::<bool>()).unwrap_or(false);
                    read.adapter = Some((path.clone(), on));
                }
                Some(DEVICE) if is_device_path(&path) => {
                    let label = Some(text("Alias")).filter(|t| !t.is_empty()).unwrap_or_else(|| text("Name"));
                    let Some(label) = clean_name(&label) else {
                        continue;
                    };
                    read.names.push((path.clone(), label.clone()));
                    let paired = dict.lookup_value("Paired", None).and_then(|v| v.get::<bool>()).unwrap_or(false);
                    if !paired {
                        let class = dict.lookup_value("Class", None).and_then(|v| v.get::<u32>()).unwrap_or(0);
                        let kind: Kind = kind_of(&text("Icon"), class);
                        read.found.push(Found { path: path.clone(), name: label, kind });
                    }
                }
                _ => {}
            }
        }
    }
    read
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    const DEV: &str = "/org/bluez/hci0/dev_AA_BB";
    const BUS: &str = "org.freedesktop.DBus";

    fn args(text: &str) -> Variant {
        Variant::parse(None, text).unwrap()
    }

    #[test]
    fn a_call_is_read_only_with_its_own_arguments() {
        assert_eq!(agent_request("Cancel", &args("()")), Some(AgentCall::Cancel));
        assert_eq!(agent_request("Release", &args("()")), Some(AgentCall::Release));
        let about = |wanted| Some(AgentCall::About(DEV.to_owned(), wanted));
        let with = |rest: &str| args(&format!("(objectpath '{DEV}', {rest})"));
        assert_eq!(agent_request("RequestPinCode", &args(&format!("(objectpath '{DEV}',)"))), about(Wanted::Pin));
        assert_eq!(agent_request("RequestConfirmation", &with("uint32 7")), about(Wanted::Compare(7)));
        assert_eq!(agent_request("DisplayPasskey", &with("uint32 42, uint16 0")), about(Wanted::Show("000042".into())));
        assert_eq!(agent_request("DisplayPinCode", &with("'12\\n34'")), about(Wanted::Show("12 34".into())));
        let methods = [
            "RequestPinCode", "RequestPasskey", "RequestConfirmation", "RequestAuthorization", "DisplayPinCode",
            "DisplayPasskey", "AuthorizeService", "Else",
        ];
        for method in methods {
            for wrong in ["()", "('text',)", "(uint32 1, uint32 2)"] {
                assert_eq!(agent_request(method, &args(wrong)), None, "{method} {wrong}");
            }
            assert_eq!(agent_request(method, &"not a tuple".to_variant()), None, "{method}");
        }
        assert_eq!(agent_request("Cancel", &args("('text',)")), None);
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

    fn own_connection() -> gio::DBusConnection {
        let address = gio::dbus_address_get_for_bus_sync(gio::BusType::Session, gio::Cancellable::NONE).unwrap();
        let flags = gio::DBusConnectionFlags::AUTHENTICATION_CLIENT | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION;
        gio::DBusConnection::for_address_sync(&address, flags, None, gio::Cancellable::NONE).unwrap()
    }

    /// Takes (or gives up) BlueZ's name for a connection.
    fn name_call(connection: &gio::DBusConnection, method: &str, args: Variant) {
        let path = "/org/freedesktop/DBus";
        connection
            .call_sync(Some(BUS), path, BUS, method, Some(&args), None, gio::DBusCallFlags::NONE, 5000, gio::Cancellable::NONE)
            .unwrap();
    }

    /// A real bus, private, with a pretend BlueZ that only holds the name. Run it alone:
    /// `dbus-run-session cargo test -p shell-parts bluez_bus -- --ignored`
    #[test]
    #[ignore = "needs a session bus; run under dbus-run-session in the build container"]
    fn the_agent_takes_cancel_and_release_and_follows_a_restarted_bluez() {
        // the default context: telling the listeners is an idle of that one
        let context = glib::MainContext::default();
        let (shell, daemon) = (own_connection(), own_connection());
        let bluez = Bluez(Rc::default());
        *bluez.0.connection.borrow_mut() = Some(shell.clone());
        bluez.export_agent(&shell).unwrap();
        name_call(&daemon, "RequestName", (SERVICE, 4u32).to_variant());
        bluez.0.scanning.set(true);
        bluez.start_scan();
        let owned_by = |c: &gio::DBusConnection| bluez.0.owner.borrow().as_deref() == c.unique_name().as_deref();
        assert!(wait(&context, || owned_by(&daemon)), "the owner was not read");

        let agent = |from: &gio::DBusConnection, method: &str, args: Variant| {
            let got: Rc<RefCell<Option<Result<(), String>>>> = Rc::default();
            let keep = got.clone();
            let to = shell.unique_name().unwrap();
            call(from, &to, AGENT_PATH, AGENT, method, Some(&args), None, 5000, move |reply| {
                *keep.borrow_mut() = Some(reply.map(|_| ()).map_err(|e| remote_name(&e)));
            });
            assert!(wait(&context, || got.borrow().is_some()), "{method}: no answer");
            got.take().unwrap()
        };
        bluez.0.registered.set(true);
        bluez.hold(DEV, Ask::Type("000042".into()), None);
        assert_eq!(agent(&daemon, "Cancel", args("()")), Ok(()));
        assert!(bluez.question().is_none() && bluez.stopped() && bluez.0.registered.get());
        assert_eq!(agent(&daemon, "Release", args("()")), Ok(()));
        assert!(!bluez.0.registered.get());
        let wrong = agent(&daemon, "RequestPinCode", args("()"));
        assert_eq!(wrong, Err("org.freedesktop.DBus.Error.InvalidArgs".to_owned()), "gio checks the arguments first");

        bluez.0.registered.set(true);
        bluez.hold(DEV, Ask::Type("000042".into()), None);
        name_call(&daemon, "ReleaseName", (SERVICE,).to_variant());
        assert!(wait(&context, || bluez.0.owner.borrow().is_none()), "the old owner stayed");
        assert!(bluez.question().is_none() && !bluez.0.registered.get());
        assert_eq!(bluez.search(), Some(Search::NoService));
        let second = own_connection();
        name_call(&second, "RequestName", (SERVICE, 4u32).to_variant());
        assert!(wait(&context, || owned_by(&second)), "the new owner was not read");
        assert_eq!(agent(&second, "Cancel", args("()")), Ok(()));
        assert_eq!(agent(&daemon, "Cancel", args("()")), Err(REJECTED.to_owned()));
        bluez.scan_stop();
        assert!(bluez.0.watch.borrow().is_none() && bluez.0.owner.borrow().is_none());
    }
}
