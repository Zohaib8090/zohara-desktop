//! USB drives and memory cards on the system bus: UDisks2 says which are plugged in and what is on them, opens a volume
//! (mounts it) and ejects a drive. Which of them are shown and what an ejection takes is `shell_model::drives`. All of it
//! runs on the main loop. Nothing is opened by itself: only on the person's press.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk4::gio;
use gtk4::glib::{self, Variant, VariantDict, VariantTy};
use shell_model::drives::{Drive, RawBlock, RawDrive, Step, error_sentence, list};

const SERVICE: &str = "org.freedesktop.UDisks2";
const ROOT: &str = "/org/freedesktop/UDisks2";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";
const ENCRYPTED: &str = "org.freedesktop.UDisks2.Encrypted";
const OBJECTS: &str = "org.freedesktop.DBus.ObjectManager";
const PROPS: &str = "org.freedesktop.DBus.Properties";
/// Changes within this are read together: a drive comes with a burst of them.
const SETTLE: Duration = Duration::from_millis(300);
const READ_MS: i32 = 10_000;
/// Opening may check the disk first.
const OPEN_MS: i32 = 2 * 60 * 1000;
/// Closing writes what is still in memory, which takes minutes on a slow stick.
const CLOSE_MS: i32 = 30 * 60 * 1000;

type Listener = Rc<dyn Fn()>;

#[derive(Default)]
struct Inner {
    connection: RefCell<Option<gio::DBusConnection>>,
    subscriptions: RefCell<Vec<gio::SignalSubscription>>,
    drives: RefCell<Vec<Drive>>,
    /// Read at least once: the drives that were there at the start are known then.
    ready: Cell<bool>,
    /// UDisks2 did not answer.
    missing: Cell<bool>,
    refresh_due: Cell<bool>,
    /// The drives being ejected, by path.
    ejecting: RefCell<Vec<String>>,
    listeners: RefCell<Vec<Listener>>,
}

/// The drives of the computer, one for the program.
#[derive(Clone)]
pub struct Udisks(Rc<Inner>);

impl Udisks {
    /// Starts reading at once, and again whenever something changes.
    pub fn start() -> Self {
        let this = Self(Rc::default());
        let later = this.clone();
        gio::bus_get(gio::BusType::System, gio::Cancellable::NONE, move |got| match got {
            Ok(connection) => {
                later.subscribe(&connection);
                *later.0.connection.borrow_mut() = Some(connection);
                later.read();
            }
            Err(err) => {
                eprintln!("zohara-shell: drives: {err}");
                later.0.missing.set(true);
            }
        });
        this
    }

    pub fn drives(&self) -> Vec<Drive> {
        self.0.drives.borrow().clone()
    }

    /// Whether the drives were read at least once.
    pub fn ready(&self) -> bool {
        self.0.ready.get()
    }

    /// Whether UDisks2 is not there to ask.
    pub fn missing(&self) -> bool {
        self.0.missing.get()
    }

    pub fn is_ejecting(&self, drive: &str) -> bool {
        self.0.ejecting.borrow().iter().any(|d| d == drive)
    }

    /// Calls `listener` after each change.
    pub fn on_change(&self, listener: impl Fn() + 'static) {
        self.0.listeners.borrow_mut().push(Rc::new(listener));
    }

    /// Where a volume is open, opening it first when it is not. `done` gets a sentence for the person when it fails.
    pub fn open(&self, volume: &str, done: impl FnOnce(Result<PathBuf, String>) + 'static) {
        let there = self.0.drives.borrow().iter().flat_map(|d| &d.volumes).find(|v| v.path == volume).map(|v| v.mounts.first().cloned());
        match there {
            None => return done(Err("It is not plugged in any more.".to_owned())),
            Some(Some(mount)) => return done(Ok(PathBuf::from(mount))),
            Some(None) => {}
        }
        let this = self.clone();
        self.call(volume, FILESYSTEM, "Mount", OPEN_MS, move |reply| {
            this.refresh_soon();
            done(match reply {
                Ok(answer) => answer
                    .try_child_value(0)
                    .and_then(|p| p.str().map(PathBuf::from))
                    .filter(|p| p.is_absolute())
                    .ok_or_else(|| error_sentence("", false).to_owned()),
                Err(name) => Err(error_sentence(&name, false).to_owned()),
            });
        });
    }

    /// Closes everything on a drive and lets it go. `done` is told when it may be pulled out, or why not.
    pub fn eject(&self, drive: &str, done: impl FnOnce(Result<(), String>) + 'static) {
        if self.is_ejecting(drive) {
            return done(Err("It is being ejected already.".to_owned()));
        }
        let Some(steps) = self.0.drives.borrow().iter().find(|d| d.path == drive).map(Drive::eject_steps) else {
            return done(Err("It is not plugged in any more.".to_owned()));
        };
        self.0.ejecting.borrow_mut().push(drive.to_owned());
        self.changed();
        let (this, path) = (self.clone(), drive.to_owned());
        self.step(steps.into(), Box::new(move |result| {
            this.0.ejecting.borrow_mut().retain(|d| *d != path);
            this.refresh_soon();
            this.changed();
            done(result);
        }));
    }

    /// Does the first of the steps, then the rest.
    fn step(&self, mut steps: VecDeque<Step>, done: Box<dyn FnOnce(Result<(), String>)>) {
        let Some(step) = steps.pop_front() else { return done(Ok(())) };
        let (path, interface, method, last) = match step {
            Step::Unmount(path) => (path, FILESYSTEM, "Unmount", false),
            Step::Lock(path) => (path, ENCRYPTED, "Lock", false),
            Step::PowerOff(path) => (path, DRIVE, "PowerOff", true),
            Step::Eject(path) => (path, DRIVE, "Eject", true),
        };
        let this = self.clone();
        self.call(&path, interface, method, CLOSE_MS, move |reply| match reply {
            Ok(_) => this.step(steps, done),
            // everything is written and closed by then: it can be pulled out, though it was not switched off
            Err(name) if last => {
                eprintln!("zohara-shell: drives: {method}: {name}");
                done(Ok(()));
            }
            // closed by another program in the meantime
            Err(name) if name.ends_with(".NotMounted") => this.step(steps, done),
            Err(name) => {
                eprintln!("zohara-shell: drives: {method}: {name}");
                done(Err(error_sentence(&name, true).to_owned()));
            }
        });
    }

    /// A call that takes only options, and gets none. A failure comes as the error's name.
    fn call(&self, path: &str, interface: &str, method: &str, ms: i32, done: impl FnOnce(Result<Variant, String>) + 'static) {
        let Some(connection) = self.0.connection.borrow().clone() else {
            return done(Err("ServiceUnknown".to_owned()));
        };
        let Ok(options) = Variant::parse(VariantTy::new("(a{sv})").ok(), "({},)") else {
            return done(Err(String::new()));
        };
        connection.call(Some(SERVICE), path, interface, method, Some(&options), None, gio::DBusCallFlags::NONE, ms, gio::Cancellable::NONE, move |reply| {
            done(reply.map_err(|err| error_name(&err)));
        });
    }

    fn subscribe(&self, connection: &gio::DBusConnection) {
        let mut kept = self.0.subscriptions.borrow_mut();
        for (interface, signal) in [(OBJECTS, None), (PROPS, Some("PropertiesChanged"))] {
            let this = self.clone();
            kept.push(connection.subscribe_to_signal(Some(SERVICE), Some(interface), signal, None, None, gio::DBusSignalFlags::NONE, move |_| this.refresh_soon()));
        }
    }

    fn refresh_soon(&self) {
        if self.0.refresh_due.replace(true) {
            return;
        }
        let this = self.clone();
        glib::timeout_add_local_once(SETTLE, move || {
            this.0.refresh_due.set(false);
            this.read();
        });
    }

    fn read(&self) {
        let Some(connection) = self.0.connection.borrow().clone() else { return };
        let this = self.clone();
        let answer = VariantTy::new("(a{oa{sa{sv}}})").ok();
        connection.call(Some(SERVICE), ROOT, OBJECTS, "GetManagedObjects", None, answer, gio::DBusCallFlags::NONE, READ_MS, gio::Cancellable::NONE, move |reply| {
            let now = match reply {
                Ok(objects) => {
                    this.0.missing.set(false);
                    let (drives, blocks) = read_objects(&objects.child_value(0));
                    list(&drives, &blocks)
                }
                Err(err) => {
                    eprintln!("zohara-shell: drives: {}", err.message());
                    this.0.missing.set(true);
                    Vec::new()
                }
            };
            let first = !this.0.ready.replace(true);
            let different = this.0.drives.replace(now.clone()) != now;
            if first || different {
                this.changed();
            }
        });
    }

    fn changed(&self) {
        let listeners: Vec<Listener> = self.0.listeners.borrow().clone();
        for listener in listeners {
            listener();
        }
    }
}

/// The name of a failed call's error; one that came from here and not from UDisks2 is a name of the same kind.
fn error_name(err: &glib::Error) -> String {
    if let Some(name) = gio::DBusError::remote_error(err) {
        return name.to_string();
    }
    if err.matches(gio::IOErrorEnum::TimedOut) { "TimedOut".to_owned() } else { String::new() }
}

/// The drives and the block devices from UDisks2's `a{oa{sa{sv}}}`. A property of a wrong type is as if it were not
/// there.
fn read_objects(objects: &Variant) -> (Vec<RawDrive>, Vec<RawBlock>) {
    let (mut drives, mut blocks) = (Vec::new(), Vec::new());
    for i in 0..objects.n_children() {
        let entry = objects.child_value(i);
        let path = entry.child_value(0).str().unwrap_or_default().to_owned();
        let interfaces = entry.child_value(1);
        let mut block: Option<RawBlock> = None;
        let mut mounts = Vec::new();
        for j in 0..interfaces.n_children() {
            let pair = interfaces.child_value(j);
            let name = pair.child_value(0);
            let props = VariantDict::new(Some(&pair.child_value(1)));
            let text = |key: &str| props.lookup_value(key, None).and_then(|v| v.str().map(str::to_owned)).unwrap_or_default();
            let yes = |key: &str| props.lookup_value(key, None).and_then(|v| v.get::<bool>()).unwrap_or(false);
            let number = |key: &str| props.lookup_value(key, None).and_then(|v| v.get::<u64>()).unwrap_or(0);
            match name.str() {
                Some(DRIVE) => drives.push(RawDrive {
                    path: path.clone(),
                    vendor: text("Vendor"),
                    model: text("Model"),
                    bus: text("ConnectionBus"),
                    media: text("Media"),
                    media_removable: yes("MediaRemovable"),
                    media_available: yes("MediaAvailable"),
                    ejectable: yes("Ejectable"),
                    can_power_off: yes("CanPowerOff"),
                    optical: yes("Optical"),
                    size: number("Size"),
                }),
                Some(BLOCK) => {
                    let backing = text("CryptoBackingDevice");
                    block = Some(RawBlock {
                        path: path.clone(),
                        drive: text("Drive"),
                        label: Some(text("HintName")).filter(|t| !t.is_empty()).unwrap_or_else(|| text("IdLabel")),
                        usage: text("IdUsage"),
                        size: number("Size"),
                        ignore: yes("HintIgnore"),
                        mounts: Vec::new(),
                        // "/" is UDisks2's word for none
                        backing: if backing == "/" { String::new() } else { backing },
                    });
                }
                Some(FILESYSTEM) => mounts = props.lookup_value("MountPoints", None).map(|v| folders(&v)).unwrap_or_default(),
                _ => {}
            }
        }
        if let Some(mut block) = block {
            block.mounts = mounts;
            blocks.push(block);
        }
    }
    (drives, blocks)
}

/// Folders from an `aay`: bytes that end with a nought. One that is not text is left out.
fn folders(value: &Variant) -> Vec<String> {
    if value.type_().as_str() != "aay" {
        return Vec::new();
    }
    (0..value.n_children())
        .filter_map(|i| value.child_value(i).get::<Vec<u8>>())
        .filter_map(|bytes| String::from_utf8(bytes.into_iter().take_while(|b| *b != 0).collect()).ok())
        .filter(|p| p.starts_with('/'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const STICK: &str = r#"@a{oa{sa{sv}}} {
        '/org/freedesktop/UDisks2/drives/Stick': {
            'org.freedesktop.UDisks2.Drive': {
                'Vendor': <'Acme'>, 'Model': <'Stick'>, 'ConnectionBus': <'usb'>, 'Media': <'thumb'>, 'Size': <uint64 8000000000>,
                'MediaRemovable': <true>, 'MediaAvailable': <true>, 'Ejectable': <true>, 'CanPowerOff': <true>, 'Optical': <false>
            }
        },
        '/org/freedesktop/UDisks2/block_devices/sdb1': {
            'org.freedesktop.UDisks2.Block': {
                'Drive': <objectpath '/org/freedesktop/UDisks2/drives/Stick'>, 'IdLabel': <'PHOTOS'>, 'IdUsage': <'filesystem'>,
                'Size': <uint64 7999000000>, 'HintIgnore': <false>, 'CryptoBackingDevice': <objectpath '/'>
            },
            'org.freedesktop.UDisks2.Filesystem': { 'MountPoints': <[b'/run/media/a/PHOTOS']> }
        },
        '/org/freedesktop/UDisks2/block_devices/sdz': {
            'org.freedesktop.UDisks2.Block': { 'Drive': <uint32 7>, 'Size': <'big'> }
        }
    }"#;

    #[test]
    fn what_udisks_says_is_read() {
        let objects = Variant::parse(None, STICK).unwrap();
        let (drives, blocks) = read_objects(&objects);
        assert_eq!((drives.len(), blocks.len()), (1, 2));
        let shown = list(&drives, &blocks);
        assert_eq!(shown.len(), 1);
        assert_eq!((shown[0].name.as_str(), shown[0].volumes.len()), ("Acme Stick", 1));
        let volume = &shown[0].volumes[0];
        assert_eq!((volume.name.as_str(), volume.mounts.as_slice(), volume.locked), ("PHOTOS", &["/run/media/a/PHOTOS".to_owned()][..], false));
    }

    #[test]
    fn odd_folders_are_left_out() {
        assert!(folders(&Variant::parse(None, "'text'").unwrap()).is_empty());
        assert_eq!(folders(&Variant::parse(None, "[b'/a', b'rel', b'']").unwrap()), ["/a"]);
    }
}
