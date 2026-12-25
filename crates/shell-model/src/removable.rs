//! Removable drives (USB sticks and cards) for the shell's drive card and the notice on insert. Plain data and rules only:
//! the bus reads UDisks2 and fills a `Block` for each block device. Every label and model name is hostile text, so it is
//! cleaned here before anything shows it, and a drive that is not removable, is a system disk or holds a system
//! partition is never listed.

use crate::polkit::clean_text;

/// The most characters of a drive's name that are shown.
pub const NAME_LENGTH: usize = 40;

/// Mount points that belong to the system: a drive holding one is never listed (nor offered for Eject).
/// `/run/archiso` is the stick a live system runs from.
const SYSTEM_MOUNTS: [&str; 11] =
    ["/boot", "/efi", "/etc", "/home", "/opt", "/root", "/srv", "/usr", "/var", "/nix", "/run/archiso"];

/// One block device as UDisks2 describes it, with its drive's facts folded in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Block {
    /// The block's object path on the bus.
    pub path: String,
    /// The drive's object path, empty when the block has none.
    pub drive: String,
    pub size: u64,
    /// The file system label (hostile text).
    pub label: String,
    /// The drive's model name (hostile text).
    pub model: String,
    /// The drive is removable (`Removable` or `MediaRemovable`).
    pub removable: bool,
    /// The drive is an optical disc drive.
    pub optical: bool,
    /// UDisks2 says the block is a system partition (`HintSystem`).
    pub hint_system: bool,
    /// UDisks2 says to hide the block (`HintIgnore`).
    pub hint_ignore: bool,
    /// What the block holds: "filesystem", "crypto" (a locked LUKS container) or something else.
    pub usage: String,
    /// The mount points the block has now.
    pub mounts: Vec<String>,
    /// For an unlocked LUKS container, the locked block it came from (empty otherwise).
    pub crypt_backing: String,
    /// The drive can be powered off (`CanPowerOff`), as USB drives can.
    pub can_power_off: bool,
    /// The drive's medium can be ejected (`Ejectable`), as a card reader's may.
    pub ejectable: bool,
}

/// Gives each unlocked LUKS volume the facts of the drive its locked block is on: UDisks2 gives the unlocked device no
/// drive of its own, and without this it would be neither shown nor unmounted by Eject.
pub fn fold_unlocked(blocks: &mut [Block]) {
    let known: Vec<Block> = blocks.iter().filter(|b| !b.drive.is_empty()).cloned().collect();
    for block in blocks.iter_mut().filter(|b| b.drive.is_empty() && !b.crypt_backing.is_empty()) {
        let Some(backing) = known.iter().find(|k| k.path == block.crypt_backing) else { continue };
        block.drive = backing.drive.clone();
        block.removable = backing.removable;
        block.optical = backing.optical;
        block.hint_system = backing.hint_system;
        block.model = backing.model.clone();
        block.can_power_off = backing.can_power_off;
        block.ejectable = backing.ejectable;
    }
}

/// What makes a drive safe to take out once nothing on it is mounted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Release {
    PowerOff,
    /// A card reader that cannot be powered off: the card is ejected.
    Eject,
    /// Neither is offered: unmounted is as safe as it gets.
    Nothing,
}

pub fn release(block: &Block) -> Release {
    match (block.can_power_off, block.ejectable) {
        (true, _) => Release::PowerOff,
        (false, true) => Release::Eject,
        (false, false) => Release::Nothing,
    }
}

/// A removable drive as the card shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The drive's object path (the key of the entry).
    pub drive: String,
    /// The block to mount when Open is pressed.
    pub block: String,
    /// The name shown: the label its owner gave it, else the model, else "Drive".
    pub name: String,
    pub size: u64,
    /// Where the block is mounted now, if it is.
    pub mounted: Option<String>,
    /// The block is a locked LUKS container: Open asks for the passphrase first.
    pub encrypted: bool,
}

/// True when a mount point belongs to the system: the root, or one of the system folders or below.
pub fn is_system_mount(point: &str) -> bool {
    point == "/" || point == "[SWAP]" || SYSTEM_MOUNTS.iter().any(|m| point == *m || point.starts_with(&format!("{m}/")))
}

/// True when a block may be listed: a removable drive's file system or locked container, not a system disk or
/// partition, not optical, not hidden by UDisks2, and not holding a system folder.
pub fn listable(block: &Block) -> bool {
    block.removable
        && !block.optical
        && !block.hint_system
        && !block.hint_ignore
        && block.size > 0
        && !block.drive.is_empty()
        && (block.usage == "filesystem" || block.usage == "crypto")
        && !block.mounts.iter().any(|m| is_system_mount(m))
}

/// A name made safe to show, or "Drive" when nothing is left.
pub fn clean_label(text: &str) -> String {
    let cut = clean_text(text, NAME_LENGTH);
    if cut.is_empty() { "Drive".to_owned() } else { cut }
}

/// The cards: one entry per drive, by the drive's path so that the order does not change between reads. A drive with a
/// system partition on it is not listed at all. Of several volumes the one shown is a mounted one, else an unlocked one,
/// else the largest (a stick's small boot partition must not stand for the stick).
pub fn entries(blocks: &[Block]) -> Vec<Entry> {
    let system: Vec<&str> = blocks
        .iter()
        .filter(|b| b.hint_system || b.mounts.iter().any(|m| is_system_mount(m)))
        .map(|b| b.drive.as_str())
        .collect();
    // a locked block whose unlocked volume is there is not offered again
    let unlocked: Vec<&str> = blocks.iter().map(|b| b.crypt_backing.as_str()).filter(|p| !p.is_empty()).collect();
    let mut shown: Vec<&Block> = blocks
        .iter()
        .filter(|b| listable(b) && !system.contains(&b.drive.as_str()) && !unlocked.contains(&b.path.as_str()))
        .collect();
    shown.sort_by(|a, b| {
        (&a.drive, a.mounts.is_empty(), a.usage == "crypto", u64::MAX - a.size, &a.path)
            .cmp(&(&b.drive, b.mounts.is_empty(), b.usage == "crypto", u64::MAX - b.size, &b.path))
    });
    shown.dedup_by(|later, first| later.drive == first.drive);
    shown
        .into_iter()
        .map(|block| Entry {
            drive: block.drive.clone(),
            block: block.path.clone(),
            name: if block.label.trim().is_empty() { clean_label(&block.model) } else { clean_label(&block.label) },
            size: block.size,
            mounted: block.mounts.first().cloned(),
            encrypted: block.usage == "crypto",
        })
        .collect()
}

/// Whether a block may be opened: a listable volume of a drive that is on the card. It need not be the one the card
/// shows now, as a stick's partitions can appear one after another, after its notice was made.
pub fn may_open(blocks: &[Block], path: &str) -> bool {
    let shown = entries(blocks);
    blocks.iter().any(|b| b.path == path && listable(b) && shown.iter().any(|e| e.drive == b.drive))
}

/// Drives that are in `now` but were not in `before`: the new ones get a notice.
pub fn newly_added(before: &[String], now: &[String]) -> Vec<String> {
    now.iter().filter(|d| !before.contains(d)).cloned().collect()
}

/// Bytes as a short size: "512 B", "14.9 GB" (decimal units, as drive makers print them).
pub fn size_text(bytes: u64) -> String {
    const UNITS: [(&str, u64); 4] = [("TB", 1_000_000_000_000), ("GB", 1_000_000_000), ("MB", 1_000_000), ("KB", 1_000)];
    for (unit, factor) in UNITS {
        if bytes >= factor {
            let tenths = (bytes as u128 * 10 / factor as u128) as u64;
            return format!("{}.{} {unit}", tenths / 10, tenths % 10);
        }
    }
    format!("{bytes} B")
}

/// The room left on a drive, or "Room unknown" when it is not mounted.
pub fn free_text(free: Option<u64>) -> String {
    match free {
        Some(bytes) => format!("{} free", size_text(bytes)),
        None => "Room unknown until it is opened".to_owned(),
    }
}

/// A drive's name in the body of a notice: the body is read as markup (bold, links), so a label must not write any.
pub fn notice_text(name: &str) -> String {
    name.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The words for a failed Eject, from the UDisks2 error name. The text never repeats the error itself.
pub fn eject_failure(error: &str) -> &'static str {
    if error.ends_with("DeviceBusy") {
        "A program is using the drive. Close its files, then try Eject again."
    } else if error.contains("NotAuthorized") {
        "You are not allowed to eject this drive."
    } else {
        "The drive could not be ejected. Do not unplug it yet."
    }
}

/// The words for a failed Open, from the UDisks2 error name.
pub fn open_failure(error: &str) -> &'static str {
    if error.ends_with("NotAuthorizedCanObtain") {
        "Ask an administrator to open this drive."
    } else if error.contains("NotAuthorized") {
        "You are not allowed to open this drive."
    } else if error.ends_with("AlreadyMounted") {
        "The drive is already open."
    } else {
        "The drive could not be opened."
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stick(path: &str, drive: &str, usage: &str) -> Block {
        Block {
            path: path.into(),
            drive: drive.into(),
            size: 16_000_000_000,
            label: "PHOTOS".into(),
            model: "SanDisk Ultra".into(),
            removable: true,
            usage: usage.into(),
            ..Block::default()
        }
    }

    #[test]
    fn a_label_cannot_write_a_link_into_a_notice() {
        assert_eq!(notice_text("<a href=\"http://x\">A&B</a>"), "&lt;a href=\"http://x\"&gt;A&amp;B&lt;/a&gt;");
    }

    #[test]
    fn a_removable_file_system_is_listed() {
        assert!(listable(&stick("/b/sdb1", "/d/sdb", "filesystem")));
    }

    #[test]
    fn a_fixed_disk_is_never_listed() {
        let mut block = stick("/b/sda1", "/d/sda", "filesystem");
        block.removable = false;
        assert!(!listable(&block));
    }

    #[test]
    fn system_and_hidden_blocks_are_never_listed() {
        let mut system = stick("/b/sdb2", "/d/sdb", "filesystem");
        system.hint_system = true;
        assert!(!listable(&system));
        let mut hidden = stick("/b/sdb3", "/d/sdb", "filesystem");
        hidden.hint_ignore = true;
        assert!(!listable(&hidden));
        let mut optical = stick("/b/sr0", "/d/sr0", "filesystem");
        optical.optical = true;
        assert!(!listable(&optical));
    }

    #[test]
    fn a_drive_holding_a_system_folder_is_never_listed() {
        for point in ["/", "/home", "/home/zed", "/usr/share", "[SWAP]"] {
            let mut block = stick("/b/sdb1", "/d/sdb", "filesystem");
            block.mounts = vec![point.to_owned()];
            assert!(!listable(&block), "{point}");
        }
    }

    #[test]
    fn a_stick_mounted_under_media_is_listed() {
        let mut block = stick("/b/sdb1", "/d/sdb", "filesystem");
        block.mounts = vec!["/media/zohaib/PHOTOS".into()];
        assert!(listable(&block));
        // a folder whose name only starts like a system one is not a system folder
        assert!(!is_system_mount("/homework"));
    }

    #[test]
    fn a_block_without_a_drive_or_a_size_is_not_listed() {
        let mut nodrive = stick("/b/sdb1", "", "filesystem");
        assert!(!listable(&nodrive));
        nodrive.drive = "/d/sdb".into();
        nodrive.size = 0;
        assert!(!listable(&nodrive));
    }

    #[test]
    fn one_card_per_drive_and_the_unlocked_container_wins() {
        let locked = stick("/b/sdb1", "/d/sdb", "crypto");
        let mut open = stick("/b/dm-0", "/d/sdb", "filesystem");
        open.crypt_backing = "/b/sdb1".into();
        open.mounts = vec!["/media/zohaib/SECRET".into()];
        let list = entries(&[locked, open]);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].block, "/b/dm-0");
        assert!(!list[0].encrypted);
        assert_eq!(list[0].mounted.as_deref(), Some("/media/zohaib/SECRET"));
    }

    #[test]
    fn an_unlocked_volume_belongs_to_the_drive_of_its_locked_block() {
        let mut locked = stick("/b/sdb1", "/d/sdb", "crypto");
        locked.can_power_off = true;
        // as UDisks2 gives it: no drive, not marked removable
        let open = Block {
            path: "/b/dm_2d0".into(),
            size: 15_000_000_000,
            usage: "filesystem".into(),
            crypt_backing: "/b/sdb1".into(),
            mounts: vec!["/media/zohaib/SECRET".into()],
            ..Block::default()
        };
        let mut blocks = vec![locked, open];
        fold_unlocked(&mut blocks);
        assert_eq!(blocks[1].drive, "/d/sdb");
        assert!(blocks[1].removable && blocks[1].can_power_off);
        let list = entries(&blocks);
        assert_eq!((list.len(), list[0].block.as_str(), list[0].encrypted), (1, "/b/dm_2d0", false));
        // a system volume inside takes the whole drive off the list
        blocks[1].mounts = vec!["/".into()];
        assert!(entries(&blocks).is_empty());
    }

    #[test]
    fn a_drive_with_a_system_partition_is_not_listed_at_all() {
        let data = stick("/b/sdb2", "/d/sdb", "filesystem");
        for point in ["/", "/home", "/boot/efi", "/run/archiso/bootmnt", "[SWAP]"] {
            let mut system = stick("/b/sdb1", "/d/sdb", "filesystem");
            system.mounts = vec![point.to_owned()];
            assert!(entries(&[system, data.clone()]).is_empty(), "{point}");
        }
    }

    #[test]
    fn one_drive_shows_the_same_volume_whatever_the_order() {
        let mut small = stick("/b/sdb2", "/d/sdb", "filesystem");
        small.size = 32_000_000;
        let large = stick("/b/sdb1", "/d/sdb", "filesystem");
        assert_eq!(entries(&[small.clone(), large.clone()])[0].block, "/b/sdb1");
        assert_eq!(entries(&[large.clone(), small.clone()])[0].block, "/b/sdb1");
        small.mounts = vec!["/media/zohaib/BOOT".into()];
        assert_eq!(entries(&[large, small])[0].block, "/b/sdb2", "a mounted one wins");
        let two = entries(&[stick("/b/sdc1", "/d/sdc", "filesystem"), stick("/b/sdb1", "/d/sdb", "filesystem")]);
        assert_eq!(two.iter().map(|e| e.drive.as_str()).collect::<Vec<_>>(), ["/d/sdb", "/d/sdc"]);
    }

    #[test]
    fn a_drive_that_cannot_power_off_is_ejected_or_left_unmounted() {
        let mut block = stick("/b/mmc0", "/d/card", "filesystem");
        assert_eq!(release(&block), Release::Nothing);
        block.ejectable = true;
        assert_eq!(release(&block), Release::Eject);
        block.can_power_off = true;
        assert_eq!(release(&block), Release::PowerOff);
    }

    #[test]
    fn any_volume_of_a_listed_drive_may_be_opened_and_nothing_else() {
        let large = stick("/b/sdb1", "/d/sdb", "filesystem");
        let mut small = stick("/b/sdb2", "/d/sdb", "filesystem");
        small.size = 1;
        let mut fixed = stick("/b/sda1", "/d/sda", "filesystem");
        fixed.removable = false;
        let mut blocks = vec![large, small, fixed];
        assert!(may_open(&blocks, "/b/sdb1") && may_open(&blocks, "/b/sdb2"));
        assert!(!may_open(&blocks, "/b/sda1") && !may_open(&blocks, "/b/none"));
        blocks[0].mounts = vec!["/".into()];
        assert!(!may_open(&blocks, "/b/sdb2"), "a system drive");
    }

    #[test]
    fn a_locked_drive_is_shown_as_encrypted() {
        let list = entries(&[stick("/b/sdb1", "/d/sdb", "crypto")]);
        assert!(list[0].encrypted);
        assert_eq!(list[0].block, "/b/sdb1");
    }

    #[test]
    fn the_name_is_the_label_then_the_model() {
        let mut block = stick("/b/sdb1", "/d/sdb", "filesystem");
        assert_eq!(entries(std::slice::from_ref(&block))[0].name, "PHOTOS");
        block.label = String::new();
        assert_eq!(entries(std::slice::from_ref(&block))[0].name, "SanDisk Ultra");
        block.model = "\u{202e}\n".into();
        assert_eq!(entries(std::slice::from_ref(&block))[0].name, "Drive");
    }

    #[test]
    fn hostile_names_are_bounded_and_cleaned() {
        let long = format!("evil\u{202e}\u{7}name {}", "x".repeat(300));
        let name = clean_label(&long);
        assert!(name.chars().count() <= NAME_LENGTH);
        assert!(!name.contains('\u{202e}') && !name.contains('\u{7}'));
    }

    #[test]
    fn only_new_drives_get_a_notice() {
        let before = vec!["/d/sdb".to_owned()];
        let now = vec!["/d/sdb".to_owned(), "/d/sdc".to_owned()];
        assert_eq!(newly_added(&before, &now), vec!["/d/sdc".to_owned()]);
        assert!(newly_added(&now, &before).is_empty());
    }

    #[test]
    fn sizes_read_as_drive_makers_print_them() {
        assert_eq!(size_text(0), "0 B");
        assert_eq!(size_text(999), "999 B");
        assert_eq!(size_text(1_500), "1.5 KB");
        assert_eq!(size_text(14_900_000_000), "14.9 GB");
        assert_eq!(size_text(u64::MAX), "18446744.0 TB");
    }

    #[test]
    fn free_room_is_named_or_unknown() {
        assert_eq!(free_text(Some(2_000_000_000)), "2.0 GB free");
        assert_eq!(free_text(None), "Room unknown until it is opened");
    }

    #[test]
    fn busy_and_denied_ejects_say_why() {
        assert!(eject_failure("org.freedesktop.UDisks2.Error.DeviceBusy").contains("using"));
        assert!(eject_failure("org.freedesktop.UDisks2.Error.NotAuthorizedCanObtain").contains("not allowed"));
        assert!(eject_failure("something else").contains("Do not unplug"));
        assert!(!eject_failure("org.freedesktop.UDisks2.Error.DeviceBusy").contains("Error"));
    }

    #[test]
    fn open_errors_are_named_in_plain_words() {
        assert!(open_failure("org.freedesktop.UDisks2.Error.AlreadyMounted").contains("already"));
        assert!(open_failure("x.NotAuthorizedCanObtain").contains("administrator"));
        assert!(open_failure("x.Other").contains("could not"));
    }
}
