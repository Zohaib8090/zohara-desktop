//! Removable drives over UDisks2 on the system D-Bus, as `nm_bus` and `bluez_bus` talk to their services. Nothing is
//! mounted until a person presses Open: the mount takes UDisks2's own default options (nosuid and nodev are among
//! them), with no options of our own. Every call takes a while, so these run off the thread that draws.
//!
//! A passphrase for a locked (LUKS) drive is handed to UDisks2 as a D-Bus argument and never written to a log, a file or
//! a command line. The string here is overwritten with zeros once the argument is made; the copy GLib holds for the bus
//! message cannot be wiped without unsafe code and is only freed.

use std::collections::HashMap;

use gtk4::{
    gio,
    glib::{self, Variant, VariantTy, VariantDict, variant::ToVariant},
    prelude::FileExt,
};
use shell_model::removable::{self, Block, Entry};

const SERVICE: &str = "org.freedesktop.UDisks2";
const ROOT: &str = "/org/freedesktop/UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";
const ENCRYPTED: &str = "org.freedesktop.UDisks2.Encrypted";
const SWAP: &str = "org.freedesktop.UDisks2.Swapspace";
const CALL_MS: i32 = 30_000;

/// A drive as the card shows it: its entry and the room left on it (None until it is mounted).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub entry: Entry,
    pub free: Option<u64>,
}

/// The removable drives now; None when UDisks2 cannot be asked (then nothing is new and nothing is gone). Blocking:
/// call it off the drawing thread.
pub fn read() -> Option<Vec<Row>> {
    let objects = call(ROOT, "org.freedesktop.DBus.ObjectManager", "GetManagedObjects", None, None).ok()?;
    let blocks = parse(&objects.child_value(0));
    Some(
        removable::entries(&blocks)
            .into_iter()
            .map(|entry| {
                let free = entry.mounted.as_deref().and_then(room_left);
                Row { entry, free }
            })
            .collect(),
    )
}

/// The blocks as UDisks2 has them now.
fn blocks() -> Option<Vec<Block>> {
    let objects = call(ROOT, "org.freedesktop.DBus.ObjectManager", "GetManagedObjects", None, None).ok()?;
    Some(parse(&objects.child_value(0)))
}

/// Overwrites the passphrase before its memory is given back.
fn wipe(secret: String) {
    let mut bytes = secret.into_bytes();
    bytes.fill(0);
    std::hint::black_box(&bytes);
}

/// Mounts a block (after unlocking it, for a locked one) and returns its mount point. The text of a failure says why.
/// Only a volume of a drive on the card is taken: anything may call the notice's action.
pub fn open(block: &str, passphrase: Option<String>) -> Result<String, &'static str> {
    let listed = blocks().is_some_and(|b| removable::may_open(&b, block));
    if !listed {
        if let Some(secret) = passphrase {
            wipe(secret);
        }
        return Err("The drive is not there any more.");
    }
    let mut target = block.to_owned();
    if let Some(secret) = passphrase {
        let args = (secret.as_str(), HashMap::<&str, Variant>::new()).to_variant();
        wipe(secret);
        let unlocked = call(block, ENCRYPTED, "Unlock", Some(args), None);
        match unlocked {
            Ok(reply) => target = reply.child_value(0).str().unwrap_or_default().to_owned(),
            Err(name) if name.contains("NotAuthorized") => return Err(removable::open_failure(&name)),
            Err(_) => return Err("The passphrase was not accepted."),
        }
    }
    let mounted = call(&target, FILESYSTEM, "Mount", Some((HashMap::<&str, Variant>::new(),).to_variant()), None);
    match mounted {
        Ok(reply) => Ok(reply.child_value(0).str().unwrap_or_default().to_owned()),
        Err(name) => Err(removable::open_failure(&name)),
    }
}

/// Unmounts a drive's file systems, locks its unlocked volumes and powers it off (or ejects the card). A failure gives
/// the words to say.
pub fn eject(drive: &str) -> Result<(), &'static str> {
    let Some(all) = blocks() else {
        return Err(removable::eject_failure("unknown"));
    };
    // a drive that is not on the card (a system disk among them) is never touched
    if !removable::entries(&all).iter().any(|e| e.drive == drive) {
        return Err("The drive is not there any more.");
    }
    let of_drive: Vec<Block> = all.into_iter().filter(|b| b.drive == drive).collect();
    let none = || Some((HashMap::<&str, Variant>::new(),).to_variant());
    for block in of_drive.iter().filter(|b| !b.mounts.is_empty()) {
        call(&block.path, FILESYSTEM, "Unmount", none(), None).map_err(|name| removable::eject_failure(&name))?;
    }
    for block in of_drive.iter().filter(|b| !b.crypt_backing.is_empty()) {
        call(&block.crypt_backing, ENCRYPTED, "Lock", none(), None).map_err(|name| removable::eject_failure(&name))?;
    }
    let method = match of_drive.first().map(removable::release) {
        Some(removable::Release::PowerOff) => "PowerOff",
        Some(removable::Release::Eject) => "Eject",
        _ => return Ok(()),
    };
    call(drive, DRIVE, method, none(), None).map(|_| ()).map_err(|name| removable::eject_failure(&name))
}

/// The room left on a mounted file system, from GIO's query of the mount point.
fn room_left(mount: &str) -> Option<u64> {
    let info = gio::File::for_path(mount).query_filesystem_info("filesystem::free", gio::Cancellable::NONE).ok()?;
    info.has_attribute("filesystem::free").then(|| info.attribute_uint64("filesystem::free"))
}

/// One synchronous call on the system bus. An error is the D-Bus error name (never the text of the message).
fn call(path: &str, interface: &str, method: &str, args: Option<Variant>, reply: Option<&VariantTy>) -> Result<Variant, String> {
    let bus = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).map_err(|e| e.to_string())?;
    bus.call_sync(Some(SERVICE), path, interface, method, args.as_ref(), reply, gio::DBusCallFlags::NONE, CALL_MS, gio::Cancellable::NONE)
        .map_err(|e| gio::DBusError::remote_error(&e).map(|s| s.to_string()).unwrap_or_else(|| "unknown".to_owned()))
}

/// The blocks and the drives from UDisks2's `a{oa{sa{sv}}}`. A property of a wrong type is as if it were not there.
fn parse(objects: &Variant) -> Vec<Block> {
    // removable, optical, model, can power off, ejectable
    let mut drives: HashMap<String, (bool, bool, String, bool, bool)> = HashMap::new();
    let mut blocks = Vec::new();
    for i in 0..objects.n_children() {
        let entry = objects.child_value(i);
        let path = entry.child_value(0).str().unwrap_or_default().to_owned();
        let interfaces = entry.child_value(1);
        let mut by_name: HashMap<String, VariantDict> = HashMap::new();
        for j in 0..interfaces.n_children() {
            let pair = interfaces.child_value(j);
            if let Some(name) = pair.child_value(0).str() {
                by_name.insert(name.to_owned(), VariantDict::new(Some(&pair.child_value(1))));
            }
        }
        if let Some(d) = by_name.get(DRIVE) {
            let flag = |key: &str| d.lookup_value(key, None).and_then(|v| v.get::<bool>()).unwrap_or(false);
            let text = d.lookup_value("Model", None).and_then(|v| v.str().map(str::to_owned)).unwrap_or_default();
            drives.insert(path.clone(), (flag("Removable") || flag("MediaRemovable"), flag("Optical"), text, flag("CanPowerOff"), flag("Ejectable")));
        }
        let Some(b) = by_name.get(BLOCK) else { continue };
        let string = |d: &VariantDict, key: &str| d.lookup_value(key, None).and_then(|v| v.str().map(str::to_owned)).unwrap_or_default();
        let flag = |key: &str| b.lookup_value(key, None).and_then(|v| v.get::<bool>()).unwrap_or(false);
        // UDisks2 writes "/" for no drive and no backing device
        let object = |key: &str| Some(string(b, key)).filter(|p| p != "/").unwrap_or_default();
        let swapping = by_name.get(SWAP).and_then(|s| s.lookup_value("Active", None)).and_then(|v| v.get::<bool>());
        let mut mounts: Vec<String> = by_name
            .get(FILESYSTEM)
            .and_then(|f| f.lookup_value("MountPoints", None))
            .map(|points| (0..points.n_children()).map(|k| mount_text(&points.child_value(k))).collect())
            .unwrap_or_default();
        if swapping == Some(true) {
            mounts.push("[SWAP]".to_owned());
        }
        blocks.push(Block {
            path: path.clone(),
            drive: object("Drive"),
            size: b.lookup_value("Size", None).and_then(|v| v.get::<u64>()).unwrap_or(0),
            label: string(b, "IdLabel"),
            usage: string(b, "IdUsage"),
            hint_system: flag("HintSystem"),
            hint_ignore: flag("HintIgnore"),
            crypt_backing: object("CryptoBackingDevice"),
            mounts,
            ..Block::default()
        });
    }
    for block in &mut blocks {
        if let Some((removable, optical, model, can_power_off, ejectable)) = drives.get(&block.drive) {
            block.removable = *removable;
            block.optical = *optical;
            block.model = model.clone();
            block.can_power_off = *can_power_off;
            block.ejectable = *ejectable;
        }
    }
    removable::fold_unlocked(&mut blocks);
    blocks
}

/// A mount point from UDisks2's byte array: the text up to its first zero byte.
fn mount_text(bytes: &Variant) -> String {
    let data = bytes.data_as_bytes();
    let text: Vec<u8> = data.iter().copied().take_while(|b| *b != 0).collect();
    String::from_utf8_lossy(&text).into_owned()
}

/// Whether a path is a block device's on UDisks2: the only kind a notice's Open button may name.
pub fn is_block_path(path: &str) -> bool {
    path.strip_prefix("/org/freedesktop/UDisks2/block_devices/")
        .is_some_and(|name| !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
}

/// The same for a drive's path: the only kind a notice's Eject button may name.
pub fn is_drive_path(path: &str) -> bool {
    path.strip_prefix("/org/freedesktop/UDisks2/drives/")
        .is_some_and(|name| !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
}

/// Where to show a mount point: as a `file` address that GIO makes from the path (no shell, no escaping needed).
pub fn folder_uri(mount: &str) -> Option<String> {
    glib::filename_to_uri(mount, None).ok().map(|uri| uri.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OBJECTS: &str = "{\
        objectpath '/org/freedesktop/UDisks2/drives/stick': {'org.freedesktop.UDisks2.Drive': {'Removable': <true>, 'MediaRemovable': <true>, 'Optical': <false>, 'Model': <'SanDisk Ultra'>}}, \
        objectpath '/org/freedesktop/UDisks2/block_devices/sdb1': {'org.freedesktop.UDisks2.Block': {'Drive': <objectpath '/org/freedesktop/UDisks2/drives/stick'>, 'Size': <uint64 16000000000>, 'IdLabel': <'PHOTOS'>, 'IdUsage': <'filesystem'>, 'HintSystem': <false>, 'HintIgnore': <false>}}, \
        objectpath '/org/freedesktop/UDisks2/drives/disk': {'org.freedesktop.UDisks2.Drive': {'Removable': <false>, 'MediaRemovable': <false>, 'Optical': <false>, 'Model': <'Fixed'>}}, \
        objectpath '/org/freedesktop/UDisks2/block_devices/sda1': {'org.freedesktop.UDisks2.Block': {'Drive': <objectpath '/org/freedesktop/UDisks2/drives/disk'>, 'Size': <uint64 500000000000>, 'IdLabel': <'Root'>, 'IdUsage': <'filesystem'>, 'HintSystem': <false>, 'HintIgnore': <false>}}}";

    #[test]
    fn the_stick_is_read_and_the_fixed_disk_is_not_listed() {
        let objects = Variant::parse(Some(VariantTy::new("a{oa{sa{sv}}}").unwrap()), OBJECTS).unwrap();
        let blocks = parse(&objects);
        assert_eq!(blocks.len(), 2);
        let stick = blocks.iter().find(|b| b.path.ends_with("sdb1")).unwrap();
        assert!(stick.removable && !stick.optical);
        assert_eq!(stick.model, "SanDisk Ultra");
        assert_eq!(stick.size, 16_000_000_000);
        let names: Vec<String> = removable::entries(&blocks).into_iter().map(|e| e.name).collect();
        assert_eq!(names, vec!["PHOTOS".to_owned()]);
    }

    #[test]
    fn an_unlocked_volume_as_udisks_gives_it_is_on_its_stick() {
        let objects = "{\
            objectpath '/d/stick': {'org.freedesktop.UDisks2.Drive': {'Removable': <true>, 'CanPowerOff': <true>}}, \
            objectpath '/b/sdb1': {'org.freedesktop.UDisks2.Block': {'Drive': <objectpath '/d/stick'>, 'Size': <uint64 9>, 'IdUsage': <'crypto'>, 'CryptoBackingDevice': <objectpath '/'>}}, \
            objectpath '/b/dm_2d0': {'org.freedesktop.UDisks2.Block': {'Drive': <objectpath '/'>, 'Size': <uint64 8>, 'IdUsage': <'filesystem'>, 'CryptoBackingDevice': <objectpath '/b/sdb1'>}}}";
        let objects = Variant::parse(Some(VariantTy::new("a{oa{sa{sv}}}").unwrap()), &objects).unwrap();
        let blocks = parse(&objects);
        assert_eq!(blocks[0].crypt_backing, "");
        assert_eq!((blocks[1].drive.as_str(), blocks[1].crypt_backing.as_str()), ("/d/stick", "/b/sdb1"));
        assert!(blocks[1].removable && blocks[1].can_power_off);
    }

    #[test]
    fn a_mount_point_stops_at_its_zero_byte() {
        let point = b"/media/zohaib/PHOTOS\0".to_variant();
        assert_eq!(mount_text(&point), "/media/zohaib/PHOTOS");
    }

    #[test]
    fn only_block_device_paths_are_taken() {
        assert!(is_block_path("/org/freedesktop/UDisks2/block_devices/sdb1"));
        assert!(!is_block_path("/org/freedesktop/UDisks2/drives/stick"));
        assert!(!is_block_path("/org/freedesktop/UDisks2/block_devices/"));
        assert!(!is_block_path("/org/freedesktop/UDisks2/block_devices/sdb1/../../x"));
        assert!(!is_block_path("/org/freedesktop/UDisks2/block_devices/a b"));
        assert!(is_drive_path("/org/freedesktop/UDisks2/drives/Generic_Flash_1"));
        assert!(!is_drive_path("/org/freedesktop/UDisks2/block_devices/sdb1"));
        assert!(!is_drive_path("/org/freedesktop/UDisks2/drives/"));
        assert!(!is_drive_path("/org/freedesktop/UDisks2/drives/a/.."));
    }

    #[test]
    fn a_folder_uri_is_made_by_gio_and_not_by_hand() {
        assert_eq!(folder_uri("/media/zohaib/PHOTOS").as_deref(), Some("file:///media/zohaib/PHOTOS"));
        assert!(folder_uri("/media/a b#c").unwrap().contains("a%20b%23c"));
    }
}
