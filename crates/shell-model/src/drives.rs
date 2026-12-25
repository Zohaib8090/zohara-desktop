//! USB drives and memory cards as the shell shows them: which of the system's drives they are, what is on them, and what
//! ejecting one takes. Plain data, no D-Bus: `shell_parts::udisks_bus` reads it from UDisks2 and does the steps.

/// The most of a name from a drive, in characters.
const NAME_CHARS: usize = 48;

/// A drive as UDisks2 describes it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawDrive {
    pub path: String,
    pub vendor: String,
    pub model: String,
    /// `usb`, `sdio`, or nothing for one inside the computer.
    pub bus: String,
    /// Such as `thumb` or `flash_sd`; often nothing.
    pub media: String,
    pub media_removable: bool,
    pub media_available: bool,
    pub ejectable: bool,
    pub can_power_off: bool,
    pub optical: bool,
    pub size: u64,
}

/// A block device (a partition, or a whole disk without any) as UDisks2 describes it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawBlock {
    pub path: String,
    pub drive: String,
    pub label: String,
    /// `filesystem`, `crypto`, or something that is not shown.
    pub usage: String,
    pub size: u64,
    pub ignore: bool,
    pub mounts: Vec<String>,
    /// The locked device this is the open side of.
    pub backing: String,
}

/// What a person can open on a drive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub path: String,
    pub name: String,
    pub size: u64,
    /// Where it is open, if it is; more than once is rare.
    pub mounts: Vec<String>,
    /// Encrypted and not unlocked: it cannot be opened here.
    pub locked: bool,
    /// The encrypted device it was unlocked from: locked again when the drive is ejected.
    pub backing: Option<String>,
}

/// A drive with what is on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drive {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub volumes: Vec<Volume>,
    last: Last,
}

/// What ends an ejection, once nothing on the drive is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Last {
    PowerOff,
    Eject,
    Nothing,
}

/// One step of an ejection, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Unmount(String),
    Lock(String),
    PowerOff(String),
    Eject(String),
}

/// A name from a device or a disk, made safe to show in one line.
fn clean(text: &str) -> String {
    let text: String = text.chars().map(|c| if c.is_control() || c == '_' { ' ' } else { c }).filter(|c| !turns(*c)).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(NAME_CHARS).collect()
}

/// The characters that turn the direction of the text around them.
fn turns(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// A size as it stands on the box of a drive: `32 GB`, `1.5 TB`.
pub fn size_text(bytes: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB", "PB"];
    let (mut value, mut unit) = (bytes as f64, 0);
    while value >= 999.5 && unit + 1 < units.len() {
        value /= 1000.0;
        unit += 1;
    }
    let text = if value < 9.95 && unit > 0 { format!("{value:.1}") } else { format!("{value:.0}") };
    format!("{} {}", text.strip_suffix(".0").unwrap_or(&text), units[unit])
}

/// Whether the computer itself runs from a folder: a drive that holds one is never offered.
fn of_the_system(mount: &str) -> bool {
    mount == "/" || ["/boot", "/efi", "/usr", "/var", "/home", "/nix", "/run/archiso"].iter().any(|s| mount == *s || mount.strip_prefix(s).is_some_and(|r| r.starts_with('/')))
}

/// Whether a drive is one that is plugged in and pulled out.
fn comes_and_goes(d: &RawDrive) -> bool {
    let outside = d.bus == "usb" || (d.bus == "sdio" && d.media_removable);
    outside && d.media_available && !d.optical
}

/// The drives to show, by name, each with what can be opened on it.
pub fn list(drives: &[RawDrive], blocks: &[RawBlock]) -> Vec<Drive> {
    let mut out: Vec<Drive> = drives
        .iter()
        .filter(|d| comes_and_goes(d))
        .filter_map(|d| {
            let direct: Vec<&RawBlock> = blocks.iter().filter(|b| b.drive == d.path).collect();
            // the open side of an encrypted volume is a device of its own that names no drive
            let opened: Vec<&RawBlock> = blocks.iter().filter(|b| !b.backing.is_empty() && direct.iter().any(|p| p.path == b.backing)).collect();
            if direct.iter().chain(&opened).any(|b| b.mounts.iter().any(|m| of_the_system(m))) {
                return None;
            }
            let whole = [clean(&d.vendor), clean(&d.model)].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" ");
            let name = if whole.is_empty() { "USB drive".to_owned() } else { whole };
            let mut volumes: Vec<Volume> = direct
                .iter()
                .chain(&opened)
                .filter(|b| !b.ignore)
                .filter_map(|b| {
                    let locked = b.usage == "crypto";
                    let unlocked = locked && opened.iter().any(|o| o.backing == b.path);
                    if !(b.usage == "filesystem" || (locked && !unlocked)) {
                        return None;
                    }
                    let label = clean(&b.label);
                    Some(Volume {
                        path: b.path.clone(),
                        name: if label.is_empty() { format!("{} volume", size_text(b.size)) } else { label },
                        size: b.size,
                        mounts: b.mounts.clone(),
                        locked,
                        backing: Some(b.backing.clone()).filter(|p| !p.is_empty()),
                    })
                })
                .collect();
            volumes.sort_by(|a, b| a.path.cmp(&b.path));
            // a card is taken out of its reader; switched off, the reader would be gone until it is plugged in again
            let card = d.media.starts_with("flash") || d.bus == "sdio";
            let last = if d.can_power_off && !card {
                Last::PowerOff
            } else if d.ejectable {
                Last::Eject
            } else {
                Last::Nothing
            };
            Some(Drive { path: d.path.clone(), name, size: d.size, volumes, last })
        })
        .collect();
    out.sort_by(|a, b| (a.name.to_lowercase(), &a.path).cmp(&(b.name.to_lowercase(), &b.path)));
    out
}

impl Drive {
    /// What ejecting it takes: everything closed, what was unlocked locked, then the drive let go.
    pub fn eject_steps(&self) -> Vec<Step> {
        let mut steps: Vec<Step> = self.volumes.iter().flat_map(|v| v.mounts.iter().map(|_| Step::Unmount(v.path.clone()))).collect();
        steps.extend(self.volumes.iter().filter_map(|v| v.backing.clone()).map(Step::Lock));
        match self.last {
            Last::PowerOff => steps.push(Step::PowerOff(self.path.clone())),
            Last::Eject => steps.push(Step::Eject(self.path.clone())),
            Last::Nothing => {}
        }
        steps
    }

    /// The words under its name in a notification: the names of what is on it, else its size.
    pub fn about(&self) -> String {
        let names: Vec<&str> = self.volumes.iter().map(|v| v.name.as_str()).take(3).collect();
        if names.is_empty() { size_text(self.size) } else { format!("{}, {}", names.join(", "), size_text(self.size)) }
    }

    /// The only thing on it that can be opened, for a notification's Open button.
    pub fn only_volume(&self) -> Option<&Volume> {
        match self.volumes.as_slice() {
            [one] if !one.locked => Some(one),
            _ => None,
        }
    }
}

/// The drives that came since `known`, which is brought up to date. One with nothing on it yet waits: its partitions
/// are read a moment after it.
pub fn arrived(known: &mut Vec<String>, now: &[Drive]) -> Vec<Drive> {
    known.retain(|k| now.iter().any(|d| d.path == *k));
    let new: Vec<Drive> = now.iter().filter(|d| !d.volumes.is_empty() && !known.contains(&d.path)).cloned().collect();
    known.extend(new.iter().map(|d| d.path.clone()));
    new
}

/// Why something could not be done, from the name of UDisks2's error.
pub fn error_sentence(name: &str, ejecting: bool) -> &'static str {
    match name.rsplit('.').next().unwrap_or_default() {
        "DeviceBusy" => "A program is still using it. Close its files and try again.",
        "NotAuthorized" | "NotAuthorizedCanObtain" | "NotAuthorizedDismissed" => "It is not allowed without an administrator.",
        "NoReply" | "Timeout" | "TimedOut" => "It is taking very long. Leave the drive in until its light stops.",
        "ServiceUnknown" => "The program that looks after drives (udisks2) is not there.",
        _ if ejecting => "It could not be ejected. Leave the drive in and try again.",
        _ => "It could not be opened. The drive may be damaged or of a kind that is not known here.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stick() -> RawDrive {
        RawDrive {
            path: "/d/stick".into(), vendor: "SanDisk".into(), model: "Ultra_Fit".into(), bus: "usb".into(), media_removable: true,
            media_available: true, ejectable: true, can_power_off: true, size: 31_914_983_424, ..RawDrive::default()
        }
    }

    fn block(path: &str, drive: &str, usage: &str) -> RawBlock {
        RawBlock { path: path.into(), drive: drive.into(), usage: usage.into(), size: 1_000_000_000, ..RawBlock::default() }
    }

    #[test]
    fn only_what_is_plugged_in_is_shown() {
        let inside = RawDrive { path: "/d/ssd".into(), bus: String::new(), ..stick() };
        let empty_reader = RawDrive { path: "/d/reader".into(), media_available: false, ..stick() };
        let soldered = RawDrive { path: "/d/emmc".into(), bus: "sdio".into(), media_removable: false, ..stick() };
        let disc = RawDrive { path: "/d/dvd".into(), optical: true, ..stick() };
        let card = RawDrive { path: "/d/card".into(), bus: "sdio".into(), vendor: String::new(), model: String::new(), ..stick() };
        let got = list(&[inside, empty_reader, soldered, disc, card, stick()], &[]);
        let names: Vec<&str> = got.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["SanDisk Ultra Fit", "USB drive"]);
    }

    #[test]
    fn volumes_have_names_and_hidden_ones_are_left_out() {
        let named = RawBlock { label: "PHOTOS\u{202e}\n".into(), mounts: vec!["/run/media/a/PHOTOS".into()], ..block("/b/1", "/d/stick", "filesystem") };
        let plain = block("/b/2", "/d/stick", "filesystem");
        let table = block("/b/0", "/d/stick", "");
        let ignored = RawBlock { ignore: true, ..block("/b/3", "/d/stick", "filesystem") };
        let other = block("/b/9", "/d/other", "filesystem");
        let got = list(&[stick()], &[plain, named, table, ignored, other]);
        let names: Vec<&str> = got[0].volumes.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["PHOTOS", "1 GB volume"]);
        assert_eq!(got[0].about(), "PHOTOS, 1 GB volume, 32 GB");
        assert!(got[0].only_volume().is_none());
        assert_eq!(got[0].eject_steps(), [Step::Unmount("/b/1".into()), Step::PowerOff("/d/stick".into())]);
    }

    #[test]
    fn a_drive_the_computer_runs_from_is_never_offered() {
        for mount in ["/", "/boot", "/boot/efi", "/home", "/run/archiso/bootmnt"] {
            let b = RawBlock { mounts: vec![mount.into()], ..block("/b/1", "/d/stick", "filesystem") };
            assert!(list(&[stick()], &[b]).is_empty(), "{mount}");
        }
        let b = RawBlock { mounts: vec!["/homework".into()], ..block("/b/1", "/d/stick", "filesystem") };
        assert_eq!(list(&[stick()], &[b]).len(), 1);
    }

    #[test]
    fn an_encrypted_one_is_locked_until_it_is_unlocked_and_locked_again_when_ejected() {
        let crypt = block("/b/1", "/d/stick", "crypto");
        let locked = list(&[stick()], &[crypt.clone()]);
        assert!(locked[0].volumes[0].locked && locked[0].only_volume().is_none());
        let open = RawBlock { backing: "/b/1".into(), label: "Secret".into(), mounts: vec!["/run/media/a/Secret".into()], ..block("/b/dm", "/", "filesystem") };
        let got = list(&[stick()], &[crypt, open]);
        assert_eq!(got[0].volumes.len(), 1);
        assert_eq!(got[0].eject_steps(), [Step::Unmount("/b/dm".into()), Step::Lock("/b/1".into()), Step::PowerOff("/d/stick".into())]);
    }

    #[test]
    fn a_card_is_ejected_and_its_reader_stays_on() {
        let card = RawDrive { media: "flash_sd".into(), ..stick() };
        assert_eq!(list(&[card], &[])[0].eject_steps(), [Step::Eject("/d/stick".into())]);
        let plain = RawDrive { can_power_off: false, ejectable: false, ..stick() };
        assert!(list(&[plain], &[])[0].eject_steps().is_empty());
    }

    #[test]
    fn a_drive_is_told_once_when_something_is_on_it() {
        let mut known = Vec::new();
        let bare = list(&[stick()], &[]);
        assert!(arrived(&mut known, &bare).is_empty());
        let full = list(&[stick()], &[block("/b/1", "/d/stick", "filesystem")]);
        assert_eq!(arrived(&mut known, &full).len(), 1);
        assert!(arrived(&mut known, &full).is_empty());
        assert!(arrived(&mut known, &[]).is_empty());
        assert_eq!(arrived(&mut known, &full).len(), 1, "plugged in again");
    }

    #[test]
    fn sizes_are_as_on_the_box() {
        let got: Vec<String> = [0, 999, 1000, 8_000_000, 31_914_983_424, 1_500_301_910_016, 999_999_999_999].map(size_text).to_vec();
        assert_eq!(got, ["0 B", "999 B", "1 KB", "8 MB", "32 GB", "1.5 TB", "1 TB"]);
    }

    #[test]
    fn errors_say_what_to_do() {
        assert!(error_sentence("org.freedesktop.UDisks2.Error.DeviceBusy", true).starts_with("A program is still using it"));
        assert!(error_sentence("", true).contains("ejected") && error_sentence("", false).contains("opened"));
    }
}
