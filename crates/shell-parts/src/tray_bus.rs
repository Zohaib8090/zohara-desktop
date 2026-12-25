//! The tray's side of the session bus: the StatusNotifierWatcher (ours, or another's when one is there), the items
//! programs register with it, their properties, and their `com.canonical.dbusmenu` menus. Everything runs on the main
//! loop and every call is asynchronous with a time limit, so a program that hangs never holds the bar. What an item says
//! is checked here against `shell_model::tray`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk4::gio;
use gtk4::glib::{self, Variant, VariantDict, VariantTy, variant::ToVariant};
use shell_model::tray::{
    Admit, MOST_ITEMS, MOST_MENU_DEPTH, MOST_MENU_ITEMS, Status, admit, menu_label, plain, registration, valid_pixmap,
};

const ITEM: &str = "org.kde.StatusNotifierItem";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const MENU: &str = "com.canonical.dbusmenu";
const BUS: &str = "org.freedesktop.DBus";
/// The longest a program is waited for.
const TIMEOUT: i32 = 3000;
/// Changes within this are read together, so that a program that changes its icon all the time redraws the bar slowly.
const SETTLE: Duration = Duration::from_millis(250);
/// Most pictures kept of the sizes a program sends.
const MOST_PIXMAPS: usize = 8;
/// A program that did not answer is asked again after these many seconds (it may still be starting), then left until it
/// says something.
const AGAIN_AFTER: [u64; 4] = [2, 5, 15, 60];

const WATCHER_XML: &str = r#"<node><interface name="org.kde.StatusNotifierWatcher">
<method name="RegisterStatusNotifierItem"><arg name="service" type="s" direction="in"/></method>
<method name="RegisterStatusNotifierHost"><arg name="service" type="s" direction="in"/></method>
<property name="RegisteredStatusNotifierItems" type="as" access="read"/>
<property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
<property name="ProtocolVersion" type="i" access="read"/>
<signal name="StatusNotifierItemRegistered"><arg type="s"/></signal>
<signal name="StatusNotifierItemUnregistered"><arg type="s"/></signal>
<signal name="StatusNotifierHostRegistered"/>
</interface></node>"#;

/// An icon sent as pixels, already checked: width, height and the protocol's ARGB bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct Pixmap {
    pub width: i32,
    pub height: i32,
    pub argb: glib::Bytes,
}

/// What an item says about itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Props {
    pub id: String,
    pub title: String,
    pub tooltip: String,
    pub status: Status,
    pub icon_name: String,
    pub icon_pixmaps: Vec<Pixmap>,
    pub attention_name: String,
    pub attention_pixmaps: Vec<Pixmap>,
    pub theme_path: String,
    pub menu: Option<String>,
    pub item_is_menu: bool,
}

/// One item of a menu.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuItem {
    pub id: i32,
    pub label: String,
    pub enabled: bool,
    pub separator: bool,
    /// a check or radio item, and whether it is on
    pub toggle: Option<bool>,
    pub children: Vec<MenuItem>,
}

struct Item {
    /// the bus name and path calls go to
    name: String,
    path: String,
    /// the connection behind the name, which signals speak of
    owner: String,
    /// the connection that registered it, which its limit is charged to
    caller: String,
    /// None until the program has answered
    props: Option<Props>,
    /// a read is waiting or under way, and whether something changed since it was asked
    reading: bool,
    again: bool,
    /// the times it was asked again after no answer
    tries: usize,
}

#[derive(Default)]
struct Inner {
    connection: RefCell<Option<gio::DBusConnection>>,
    items: RefCell<Vec<Item>>,
    /// our own watcher answers; otherwise another program's does
    watching: Cell<bool>,
    /// told when what is shown has changed; one that answers false is dropped
    listeners: RefCell<Vec<Box<dyn Fn() -> bool>>>,
    /// they are about to be told: further changes are in that
    telling: Cell<bool>,
    subscriptions: RefCell<Vec<gio::SignalSubscription>>,
}

#[derive(Clone)]
pub struct Tray(Rc<Inner>);

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

impl Tray {
    /// The one tray of this program, started the first time a bar asks for it.
    pub fn get() -> Tray {
        TRAY.with(|t| {
            t.borrow_mut()
                .get_or_insert_with(|| {
                    let tray = Tray(Rc::default());
                    tray.start();
                    tray
                })
                .clone()
        })
    }

    /// Calls `listener` after each change of what is shown, until it answers false.
    pub fn on_change(&self, listener: impl Fn() -> bool + 'static) {
        self.0.listeners.borrow_mut().push(Box::new(listener));
    }

    /// The items that have answered, in the order they came: each with its key (bus name and path).
    pub fn items(&self) -> Vec<(String, Props)> {
        self.0.items.borrow().iter().filter_map(|i| Some((key(&i.name, &i.path), i.props.clone()?))).collect()
    }

    /// Tells the listeners once the main loop is free, once for any number of changes.
    fn changed(&self) {
        if self.0.telling.replace(true) {
            return;
        }
        let tray = self.clone();
        glib::idle_add_local_once(move || {
            tray.0.telling.set(false);
            let mut kept = tray.0.listeners.take();
            kept.retain(|listener| listener());
            kept.append(&mut tray.0.listeners.borrow_mut());
            *tray.0.listeners.borrow_mut() = kept;
        });
    }

    fn start(&self) {
        let tray = self.clone();
        gio::bus_get(gio::BusType::Session, gio::Cancellable::NONE, move |got| match got {
            Ok(connection) => tray.connected(connection),
            Err(err) => eprintln!("zohara-shell: tray: {err}"),
        });
    }

    fn connected(&self, connection: gio::DBusConnection) {
        *self.0.connection.borrow_mut() = Some(connection.clone());
        self.subscribe(&connection);
        if let Err(err) = self.export_watcher(&connection) {
            eprintln!("zohara-shell: tray: {err}");
            return;
        }
        let (tray, other) = (self.clone(), self.clone());
        // queued when another has the name: that one is followed until it goes, then ours takes over
        gio::bus_own_name_on_connection(
            &connection,
            WATCHER,
            gio::BusNameOwnerFlags::NONE,
            move |connection, _| {
                tray.0.watching.set(true);
                emit(&connection, "StatusNotifierHostRegistered", None);
            },
            move |connection, _| {
                other.0.watching.set(false);
                other.follow_other(&connection);
            },
        );
    }

    fn export_watcher(&self, connection: &gio::DBusConnection) -> Result<(), glib::Error> {
        let info = gio::DBusNodeInfo::for_xml(WATCHER_XML)?;
        let Some(interface) = info.lookup_interface(WATCHER) else {
            return Ok(());
        };
        let (on_call, on_get) = (self.clone(), self.clone());
        connection
            .register_object(WATCHER_PATH, &interface)
            .method_call(move |connection, sender, _, _, method, args, invocation| {
                let sender = sender.unwrap_or_default();
                if method == "RegisterStatusNotifierItem"
                    && let Some(argument) = args.child_value(0).str()
                    && let Some((name, path)) = registration(argument, sender)
                    && !on_call.add(name, path, Some(sender.to_owned()), Some(&connection))
                {
                    let why = "there is no room for this tray item";
                    invocation.return_dbus_error("org.freedesktop.DBus.Error.LimitsExceeded", why);
                    return;
                }
                invocation.return_value(None);
            })
            .property(move |_, _, _, _, property| match property {
                "RegisteredStatusNotifierItems" => on_get
                    .0
                    .items
                    .borrow()
                    .iter()
                    .map(|i| key(&i.name, &i.path))
                    .collect::<Vec<_>>()
                    .to_variant(),
                "IsStatusNotifierHostRegistered" => true.to_variant(),
                _ => 0i32.to_variant(),
            })
            .build()?;
        Ok(())
    }

    /// Another program is the watcher (a desktop's own): its items are ours to show.
    fn follow_other(&self, connection: &gio::DBusConnection) {
        let tray = self.clone();
        connection.call(
            Some(WATCHER),
            WATCHER_PATH,
            "org.freedesktop.DBus.Properties",
            "Get",
            Some(&(WATCHER, "RegisteredStatusNotifierItems").to_variant()),
            VariantTy::new("(v)").ok(),
            gio::DBusCallFlags::NONE,
            TIMEOUT,
            gio::Cancellable::NONE,
            move |reply| {
                let Some(list) = reply.ok().and_then(|r| r.child_value(0).as_variant()) else {
                    return;
                };
                for entry in list.get::<Vec<String>>().unwrap_or_default().iter().take(MOST_ITEMS) {
                    tray.add_listed(entry);
                }
            },
        );
    }

    /// An item as another watcher lists it: the bus name, with the path after it.
    fn add_listed(&self, entry: &str) {
        let (name, path) = entry.split_at(entry.find('/').unwrap_or(entry.len()));
        let path = if path.is_empty() { "/StatusNotifierItem" } else { path };
        if let Some((name, _)) = registration(name, name)
            && let Some((_, path)) = registration(path, &name)
        {
            let connection = self.0.connection.borrow().clone();
            self.add(name, path, None, connection.as_ref());
        }
    }

    fn subscribe(&self, connection: &gio::DBusConnection) {
        let changes = self.clone();
        let item_signals = connection.subscribe_to_signal(
            None,
            Some(ITEM),
            None,
            None,
            None,
            gio::DBusSignalFlags::NONE,
            move |signal| changes.item_changed(signal.sender_name, signal.object_path),
        );
        let gone = self.clone();
        let names = connection.subscribe_to_signal(
            Some(BUS),
            Some(BUS),
            Some("NameOwnerChanged"),
            None,
            None,
            gio::DBusSignalFlags::NONE,
            move |signal| {
                if let Some((name, _, new)) = signal.parameters.get::<(String, String, String)>() {
                    gone.name_moved(&name, &new);
                }
            },
        );
        let other = self.clone();
        let theirs = connection.subscribe_to_signal(
            Some(WATCHER),
            Some(WATCHER),
            None,
            Some(WATCHER_PATH),
            None,
            gio::DBusSignalFlags::NONE,
            move |signal| {
                if other.0.watching.get() {
                    return;
                }
                let Some((entry,)) = signal.parameters.get::<(String,)>() else {
                    return;
                };
                match signal.signal_name {
                    "StatusNotifierItemRegistered" => other.add_listed(&entry),
                    "StatusNotifierItemUnregistered" => {
                        other.drop_where(|i| key(&i.name, &i.path) == entry || i.name == entry)
                    }
                    _ => {}
                }
            },
        );
        self.0.subscriptions.borrow_mut().extend([item_signals, names, theirs]);
    }

    /// A bus name got another owner or lost its last: its items follow it, or go.
    fn name_moved(&self, name: &str, new: &str) {
        if new.is_empty() {
            self.drop_where(|i| i.name == name);
            return;
        }
        let moved = moved(&mut self.0.items.borrow_mut(), name, new);
        for path in moved {
            self.read(name, &path);
        }
    }

    fn drop_where(&self, gone: impl Fn(&Item) -> bool) {
        let mut left = Vec::new();
        self.0.items.borrow_mut().retain(|i| {
            let goes = gone(i);
            if goes {
                left.push(key(&i.name, &i.path));
            }
            !goes
        });
        if left.is_empty() {
            return;
        }
        if self.0.watching.get()
            && let Some(connection) = self.0.connection.borrow().as_ref()
        {
            for entry in left {
                emit(connection, "StatusNotifierItemUnregistered", Some(&(entry,).to_variant()));
            }
        }
        self.changed();
    }

    /// Takes a new item: the connection behind its name is asked first, then what it shows. `caller` registered it; one
    /// another watcher lists is its owner's own. False when there is no room for it.
    fn add(&self, name: String, path: String, caller: Option<String>, connection: Option<&gio::DBusConnection>) -> bool {
        let Some(connection) = connection else { return true };
        // gio's own rule: a name it would refuse is never answered
        if !gio::dbus_is_name(&name) {
            return true;
        }
        if let Some(caller) = &caller {
            let items = self.0.items.borrow();
            let known = items.iter().any(|i| i.name == name && i.path == path);
            if !known && admit(&held(&items), caller) == Admit::No {
                return false;
            }
        }
        if name.starts_with(':') {
            self.insert(name.clone(), path, name, caller, connection);
            return true;
        }
        let (tray, bus) = (self.clone(), connection.clone());
        connection.call(
            Some(BUS),
            "/org/freedesktop/DBus",
            BUS,
            "GetNameOwner",
            Some(&(name.as_str(),).to_variant()),
            VariantTy::new("(s)").ok(),
            gio::DBusCallFlags::NONE,
            TIMEOUT,
            gio::Cancellable::NONE,
            move |reply| {
                // a name without an owner is nobody's item
                if let Some((owner,)) = reply.ok().and_then(|r| r.get::<(String,)>()) {
                    tray.insert(name, path, owner, caller, &bus);
                }
            },
        );
        true
    }

    fn insert(&self, name: String, path: String, owner: String, caller: Option<String>, connection: &gio::DBusConnection) {
        let caller = caller.unwrap_or_else(|| owner.clone());
        let (mut new, mut out) = (false, None);
        {
            let mut items = self.0.items.borrow_mut();
            if let Some(item) = items.iter_mut().find(|i| i.name == name && i.path == path) {
                // registered again: it is asked afresh
                (item.owner, item.tries) = (owner, 0);
            } else {
                match admit(&held(&items), &caller) {
                    Admit::No => return,
                    Admit::Yes => {}
                    Admit::Instead(at) => out = Some(items.remove(at)),
                }
                items.push(Item::new(name.clone(), path.clone(), owner, caller));
                new = true;
            }
        }
        if self.0.watching.get() {
            if let Some(out) = out {
                let entry = key(&out.name, &out.path);
                emit(connection, "StatusNotifierItemUnregistered", Some(&(entry,).to_variant()));
            }
            if new {
                emit(connection, "StatusNotifierItemRegistered", Some(&(key(&name, &path),).to_variant()));
            }
        }
        self.read(&name, &path);
    }

    fn item_changed(&self, sender: &str, path: &str) {
        let found: Vec<String> = self
            .0
            .items
            .borrow()
            .iter()
            .filter(|i| i.owner == sender && i.path == path)
            .map(|i| i.name.clone())
            .collect();
        for name in found {
            self.read(&name, path);
        }
    }

    /// Asks for the item's properties, after a moment. While one read is under way a further change only marks it.
    fn read(&self, name: &str, path: &str) {
        {
            let mut items = self.0.items.borrow_mut();
            let Some(item) = items.iter_mut().find(|i| i.name == name && i.path == path) else {
                return;
            };
            if item.reading {
                item.again = true;
                return;
            }
            item.reading = true;
        }
        let (tray, name, path) = (self.clone(), name.to_owned(), path.to_owned());
        glib::timeout_add_local_once(SETTLE, move || tray.ask(name, path));
    }

    fn ask(&self, name: String, path: String) {
        let Some(connection) = self.0.connection.borrow().clone() else { return };
        // what changed up to here is in this answer
        if let Some(item) = self.0.items.borrow_mut().iter_mut().find(|i| i.name == name && i.path == path) {
            item.again = false;
        }
        let tray = self.clone();
        connection.call(
            Some(&name.clone()),
            &path.clone(),
            "org.freedesktop.DBus.Properties",
            "GetAll",
            Some(&(ITEM,).to_variant()),
            VariantTy::new("(a{sv})").ok(),
            gio::DBusCallFlags::NONE,
            TIMEOUT,
            gio::Cancellable::NONE,
            move |reply| tray.answered(&name, &path, reply.ok().map(|r| props_of(&r.child_value(0)))),
        );
    }

    fn answered(&self, name: &str, path: &str, props: Option<Props>) {
        let (differs, again, wait, full) = {
            let mut items = self.0.items.borrow_mut();
            let shown = items.iter().filter(|i| i.props.is_some()).count();
            let Some(item) = items.iter_mut().find(|i| i.name == name && i.path == path) else {
                return;
            };
            item.reading = false;
            // no answer keeps what was there; a program that never answered is not shown
            let full = item.props.is_none() && props.is_some() && shown >= MOST_ITEMS;
            let differs = !full && props.is_some() && item.props != props;
            let wait = AGAIN_AFTER.get(item.tries).copied().filter(|_| item.props.is_none() && props.is_none());
            item.tries += usize::from(wait.is_some());
            if differs {
                item.props = props;
            }
            (differs, std::mem::take(&mut item.again), wait, full)
        };
        if full {
            self.drop_where(|i| i.name == name && i.path == path);
            return;
        }
        if differs {
            self.changed();
        }
        if again {
            self.read(name, path);
        } else if let Some(wait) = wait {
            let (tray, name, path) = (self.clone(), name.to_owned(), path.to_owned());
            glib::timeout_add_local_once(Duration::from_secs(wait), move || tray.read(&name, &path));
        }
    }

    fn call_item(&self, key_of: &str, method: &str, done: impl FnOnce(bool) + 'static) {
        let Some((name, path, connection)) = self.find(key_of) else { return };
        connection.call(
            Some(&name),
            &path,
            ITEM,
            method,
            Some(&(0i32, 0i32).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT,
            gio::Cancellable::NONE,
            // a program without the method is told apart from one that is only slow
            move |reply| done(!reply.is_err_and(|e| e.matches(gio::DBusError::UnknownMethod))),
        );
    }

    fn find(&self, key_of: &str) -> Option<(String, String, gio::DBusConnection)> {
        let connection = self.0.connection.borrow().clone()?;
        let items = self.0.items.borrow();
        let item = items.iter().find(|i| key(&i.name, &i.path) == key_of)?;
        Some((item.name.clone(), item.path.clone(), connection))
    }

    /// The left click. `refused` runs when the program has no `Activate` (libappindicator), to open its menu instead.
    pub fn activate(&self, key: &str, refused: impl FnOnce() + 'static) {
        self.call_item(key, "Activate", move |known| {
            if !known {
                refused();
            }
        });
    }

    pub fn secondary_activate(&self, key: &str) {
        self.call_item(key, "SecondaryActivate", |_| {});
    }

    /// Asks a program without a menu on the bus to show one of its own.
    pub fn context_menu(&self, key: &str) {
        self.call_item(key, "ContextMenu", |_| {});
    }

    /// The item's menu, read from its `dbusmenu` object. None when it cannot be had in time.
    pub fn menu(&self, key: &str, menu: &str, done: impl FnOnce(Option<Vec<MenuItem>>) + 'static) {
        let Some((name, _, connection)) = self.find(key) else { return };
        // programs that fill their menu only when asked are told it is about to open; the answer is not waited for
        connection.call(
            Some(&name),
            menu,
            MENU,
            "AboutToShow",
            Some(&(0i32,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT,
            gio::Cancellable::NONE,
            |_| {},
        );
        let depth = MOST_MENU_DEPTH as i32;
        connection.call(
            Some(&name),
            menu,
            MENU,
            "GetLayout",
            Some(&(0i32, depth, Vec::<String>::new()).to_variant()),
            VariantTy::new("(u(ia{sv}av))").ok(),
            gio::DBusCallFlags::NONE,
            TIMEOUT,
            gio::Cancellable::NONE,
            move |reply| done(reply.ok().map(|r| menu_of(&r.child_value(1)))),
        );
    }

    /// Tells the program that an item of its menu was clicked.
    pub fn menu_clicked(&self, key: &str, menu: &str, id: i32) {
        let Some((name, _, connection)) = self.find(key) else { return };
        let time = (glib::monotonic_time() / 1000) as u32;
        connection.call(
            Some(&name),
            menu,
            MENU,
            "Event",
            Some(&(id, "clicked", 0i32.to_variant(), time).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT,
            gio::Cancellable::NONE,
            |_| {},
        );
    }
}

impl Item {
    fn new(name: String, path: String, owner: String, caller: String) -> Item {
        Item { name, path, owner, caller, props: None, reading: false, again: false, tries: 0 }
    }
}

/// The items as `admit` looks at them.
fn held(items: &[Item]) -> Vec<(&str, bool)> {
    items.iter().map(|i| (i.caller.as_str(), i.props.is_some())).collect()
}

/// Gives the items of `name` its new owner: the paths of those that had another.
fn moved(items: &mut [Item], name: &str, new: &str) -> Vec<String> {
    let changed = items.iter_mut().filter(|i| i.name == name && i.owner != new);
    changed
        .map(|item| {
            (item.owner, item.tries) = (new.to_owned(), 0);
            item.path.clone()
        })
        .collect()
}

fn key(name: &str, path: &str) -> String {
    format!("{name}{path}")
}

fn emit(connection: &gio::DBusConnection, signal: &str, args: Option<&Variant>) {
    if let Err(err) = connection.emit_signal(None, WATCHER_PATH, WATCHER, signal, args) {
        eprintln!("zohara-shell: tray: {err}");
    }
}

/// The text of a string or object path value, bounded; "" for anything else.
fn text(value: Option<Variant>) -> String {
    value.as_ref().and_then(Variant::str).map(plain).unwrap_or_default()
}

/// The pictures of an `a(iiay)` value that are what they say.
fn pixmaps(value: Option<Variant>) -> Vec<Pixmap> {
    let Some(list) = value.filter(|v| v.type_().as_str() == "a(iiay)") else {
        return Vec::new();
    };
    (0..list.n_children().min(MOST_PIXMAPS))
        .filter_map(|i| {
            let entry = list.child_value(i);
            let (width, height) = (entry.child_value(0).get::<i32>()?, entry.child_value(1).get::<i32>()?);
            let data = entry.child_value(2);
            let bytes = data.fixed_array::<u8>().ok()?;
            valid_pixmap(width, height, bytes.len())
                .then(|| Pixmap { width, height, argb: glib::Bytes::from(bytes) })
        })
        .collect()
}

/// The properties from an `a{sv}`. A property of a wrong type is as if it were not there.
pub fn props_of(dict: &Variant) -> Props {
    let dict = VariantDict::new(Some(dict));
    let get = |name: &str| dict.lookup_value(name, None);
    let tooltip = get("ToolTip")
        .filter(|v| v.type_().as_str() == "(sa(iiay)ss)")
        .map(|v| text(Some(v.child_value(2))))
        .unwrap_or_default();
    // not shortened: a cut path would be another path
    let whole = |name: &str| get(name).as_ref().and_then(Variant::str).filter(|s| s.len() <= 512).map(str::to_owned);
    Props {
        id: text(get("Id")),
        title: text(get("Title")),
        tooltip,
        status: Status::from_word(&text(get("Status"))),
        icon_name: text(get("IconName")),
        icon_pixmaps: pixmaps(get("IconPixmap")),
        attention_name: text(get("AttentionIconName")),
        attention_pixmaps: pixmaps(get("AttentionIconPixmap")),
        theme_path: whole("IconThemePath").unwrap_or_default(),
        menu: whole("Menu").filter(|p| p != "/NO_DBUSMENU" && glib::Variant::is_object_path(p)),
        item_is_menu: get("ItemIsMenu").and_then(|v| v.get::<bool>()).unwrap_or(false),
    }
}

/// The entries under the root of a `GetLayout` answer, `(ia{sv}av)`.
pub fn menu_of(root: &Variant) -> Vec<MenuItem> {
    let mut left = MOST_MENU_ITEMS;
    children(root, 1, &mut left)
}

fn children(node: &Variant, depth: usize, left: &mut usize) -> Vec<MenuItem> {
    let mut found = Vec::new();
    if depth > MOST_MENU_DEPTH || node.type_().as_str() != "(ia{sv}av)" {
        return found;
    }
    let list = node.child_value(2);
    for i in 0..list.n_children() {
        if *left == 0 {
            break;
        }
        let Some(child) = list.child_value(i).as_variant() else { continue };
        if child.type_().as_str() != "(ia{sv}av)" {
            continue;
        }
        *left -= 1;
        let props = VariantDict::new(Some(&child.child_value(1)));
        let get = |name: &str| props.lookup_value(name, None);
        if get("visible").and_then(|v| v.get::<bool>()) == Some(false) {
            continue;
        }
        let toggles = !text(get("toggle-type")).is_empty();
        found.push(MenuItem {
            id: child.child_value(0).get::<i32>().unwrap_or_default(),
            label: menu_label(get("label").as_ref().and_then(Variant::str).unwrap_or_default()),
            enabled: get("enabled").and_then(|v| v.get::<bool>()).unwrap_or(true),
            separator: text(get("type")) == "separator",
            toggle: toggles.then(|| get("toggle-state").and_then(|v| v.get::<i32>()) == Some(1)),
            children: children(&child, depth + 1, left),
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: i32, props: &[(&str, Variant)], below: Vec<Variant>) -> Variant {
        let dict = VariantDict::new(None);
        for (name, value) in props {
            dict.insert_value(name, value);
        }
        let below: Vec<Variant> = below.iter().map(|b| Variant::from_variant(b)).collect();
        Variant::tuple_from_iter([id.to_variant(), dict.end(), Variant::array_from_iter_with_type(VariantTy::VARIANT, below)])
    }

    #[test]
    fn a_menu_is_read_without_its_hidden_items() {
        let root = node(
            0,
            &[],
            vec![
                node(1, &[("label", "_Open".to_variant())], vec![]),
                node(2, &[("type", "separator".to_variant())], vec![]),
                node(3, &[("label", "no".to_variant()), ("visible", false.to_variant())], vec![]),
                node(
                    4,
                    &[("label", "Sub".to_variant()), ("enabled", false.to_variant())],
                    vec![node(5, &[("toggle-type", "checkmark".to_variant()), ("toggle-state", 1i32.to_variant())], vec![])],
                ),
            ],
        );
        let menu = menu_of(&root);
        assert_eq!(menu.iter().map(|m| m.id).collect::<Vec<_>>(), [1, 2, 4]);
        assert_eq!(menu[0].label, "Open");
        assert!(menu[0].enabled && !menu[0].separator && menu[1].separator);
        assert!(!menu[2].enabled);
        assert_eq!(menu[2].children[0].toggle, Some(true));
    }

    #[test]
    fn an_item_follows_its_name_to_a_new_owner() {
        let item = |name: &str, owner: &str| Item::new(name.into(), "/StatusNotifierItem".into(), owner.into(), owner.into());
        let mut items = [item("org.example.Tray", ":1.1"), item(":1.1", ":1.1")];
        assert_eq!(moved(&mut items, "org.example.Tray", ":1.2"), ["/StatusNotifierItem"]);
        assert_eq!((items[0].owner.as_str(), items[1].owner.as_str()), (":1.2", ":1.1"));
        assert!(moved(&mut items, "org.example.Tray", ":1.2").is_empty());
    }

    #[test]
    fn a_huge_or_deep_menu_is_cut() {
        let many = (0..MOST_MENU_ITEMS as i32 * 3).map(|i| node(i, &[], vec![])).collect();
        assert_eq!(menu_of(&node(0, &[], many)).len(), MOST_MENU_ITEMS);
        let mut deep = node(9, &[], vec![]);
        for _ in 0..MOST_MENU_DEPTH + 5 {
            deep = node(9, &[], vec![deep]);
        }
        let mut levels = 0;
        let mut at = menu_of(&deep);
        while let Some(first) = at.first() {
            levels += 1;
            at = first.children.clone();
        }
        assert_eq!(levels, MOST_MENU_DEPTH);
        assert!(menu_of(&"not a menu".to_variant()).is_empty());
    }

    #[test]
    fn properties_of_a_wrong_type_or_size_are_left_out() {
        let dict = VariantDict::new(None);
        dict.insert_value("Id", &"a\nb".to_variant());
        dict.insert_value("Status", &"NeedsAttention".to_variant());
        dict.insert_value("Title", &7i32.to_variant());
        let good = (2i32, 2i32, vec![0u8; 16]);
        let short = (2i32, 2i32, vec![0u8; 15]);
        let huge = (1000i32, 1i32, vec![0u8; 4000]);
        dict.insert_value("IconPixmap", &vec![short, huge, good].to_variant());
        dict.insert_value("Menu", &"not a path".to_variant());
        let props = props_of(&dict.end());
        assert_eq!(props.id, "a b");
        assert_eq!(props.status, Status::Attention);
        assert_eq!(props.title, "");
        assert_eq!(props.icon_pixmaps.len(), 1);
        assert_eq!(props.menu, None);
    }
}
