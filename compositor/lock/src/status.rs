//! The battery and the network for the lock screen's corner, read from the system's own files in a thread of its own (a
//! slow battery chip must not hold up typing). The network is only "connected or not": no name of it is read at all.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use smithay_client_toolkit::reexports::calloop::channel::Sender;

/// How often they are read.
const EVERY: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Device {
    /// None on a computer without one.
    pub battery: Option<Battery>,
    /// None when it cannot be told.
    pub connected: Option<bool>,
}

fn word(dir: &Path, name: &str) -> Option<String> {
    std::fs::read_to_string(dir.join(name)).ok().map(|s| s.trim().to_owned())
}

fn folders(root: &Path) -> Option<Vec<PathBuf>> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(root).ok()?.flatten().map(|e| e.path()).collect();
    found.sort();
    Some(found)
}

/// The computer's own battery: not a mouse's, and not a charger.
fn battery_in(root: &Path) -> Option<Battery> {
    folders(root)?.into_iter().find_map(|dir| {
        if word(&dir, "type")? != "Battery" || word(&dir, "scope").is_some_and(|s| s == "Device") {
            return None;
        }
        let percent: u32 = word(&dir, "capacity")?.parse().ok()?;
        let status = word(&dir, "status").unwrap_or_default();
        Some(Battery { percent: percent.min(100) as u8, charging: matches!(status.as_str(), "Charging" | "Full") })
    })
}

/// Whether a real network device has a link. Bridges, tunnels and the loopback have no `device` and do not count.
fn connected_in(root: &Path) -> Option<bool> {
    let up = |dir: &PathBuf| match word(dir, "operstate").as_deref() {
        Some("up") => true,
        // some mobile and USB devices do not say
        Some("unknown") => word(dir, "carrier").as_deref() == Some("1"),
        _ => false,
    };
    Some(folders(root)?.iter().filter(|dir| dir.join("device").exists()).any(up))
}

fn root(variable: &str, usual: &str) -> PathBuf {
    std::env::var_os(variable).map_or_else(|| PathBuf::from(usual), PathBuf::from)
}

fn now() -> Device {
    Device {
        battery: battery_in(&root("ZOHARA_POWER_SUPPLY_DIR", "/sys/class/power_supply")),
        connected: connected_in(&root("ZOHARA_NET_DIR", "/sys/class/net")),
    }
}

/// The corner's line: `lead` (the keyboard layout, when there is no button for it), the network and the battery.
pub fn line(device: &Device, lead: Option<&str>) -> String {
    let network = device.connected.map(|up| if up { "Network: connected" } else { "Network: not connected" }.to_owned());
    let battery = device.battery.map(|b| format!("Battery {}%{}", b.percent, if b.charging { ", charging" } else { "" }));
    [lead.map(str::to_owned), network, battery].into_iter().flatten().collect::<Vec<_>>().join("    ")
}

/// Sends what is so now, and then each change.
pub fn watch(changes: Sender<Device>) {
    let started = std::thread::Builder::new().name("status".into()).spawn(move || {
        let mut last = None;
        loop {
            let device = now();
            if last != Some(device) {
                if changes.send(device).is_err() {
                    return;
                }
                last = Some(device);
            }
            std::thread::sleep(EVERY);
        }
    });
    if let Err(e) = started {
        eprintln!("zohara-lock: no battery or network shown: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("zohara-lock-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (file, text) in files {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
            std::fs::write(path, text).expect("written");
        }
        root
    }

    #[test]
    fn the_computers_own_battery_is_read() {
        let root = tree(
            "battery",
            &[
                ("AC/type", "Mains\n"),
                ("mouse/type", "Battery\n"),
                ("mouse/scope", "Device\n"),
                ("mouse/capacity", "5\n"),
                ("zBAT/type", "Battery\n"),
                ("zBAT/capacity", "140\n"),
                ("zBAT/status", "Charging\n"),
            ],
        );
        assert_eq!(battery_in(&root), Some(Battery { percent: 100, charging: true }));
        assert_eq!(battery_in(&root.join("AC")), None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn only_a_real_device_with_a_link_counts_as_connected() {
        let root = tree("net", &[("lo/operstate", "unknown\n"), ("lo/carrier", "1\n"), ("br0/operstate", "up\n"), ("eth0/operstate", "down\n"), ("eth0/device/x", "")]);
        assert_eq!(connected_in(&root), Some(false));
        std::fs::write(root.join("eth0/operstate"), "up\n").expect("written");
        assert_eq!(connected_in(&root), Some(true));
        assert_eq!(connected_in(&root.join("nowhere")), None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_line_names_no_network() {
        let device = Device { battery: Some(Battery { percent: 80, charging: false }), connected: Some(true) };
        assert_eq!(line(&device, Some("German")), "German    Network: connected    Battery 80%");
        assert_eq!(line(&Device::default(), None), "");
    }
}
