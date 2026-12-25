//! The rest of the network page: VPN connections, the hotspot, forgetting a network and leaving the one in use. Asked of
//! NetworkManager's `nmcli`. A name always follows `id` or is checked not to be a flag, and no password is ever on a
//! command line where other programs could read it: a connection that has one is made over D-Bus (`shell-parts/src/
//! nm_bus.rs`).

use std::{collections::BTreeMap, io::Read, path::PathBuf, sync::Mutex};

use crate::system::{WifiNetwork, done, fields, output, plain, state_home};

/// The connection the hotspot is kept as. Its name is never shown as the network's name: that is the SSID.
pub const HOTSPOT: &str = "Zohara hotspot";
/// Most VPN connections listed.
const MAX_VPNS: usize = 32;
/// Longest name of a connection that is acted on (NetworkManager's own limit).
const MAX_CONNECTION: usize = 255;
/// Longest network name (SSID) a Wi-Fi network may have, in bytes.
const MAX_SSID: usize = 32;
/// Shortest and longest password a WPA network takes, in characters.
const PASSWORD_MIN: usize = 8;
const PASSWORD_MAX: usize = 63;
/// The characters a generated password is made of: 64 of them, so that no character is more likely than another.
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// A VPN or WireGuard connection, and whether it is up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vpn {
    /// What it is acted on by: two connections may have one name.
    pub uuid: String,
    /// The connection's name, as NetworkManager has it.
    pub name: String,
    pub on: bool,
}

/// The hotspot: its network name and whether it is up. None when there is no hotspot yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hotspot {
    pub ssid: String,
    pub on: bool,
}

fn is_vpn(kind: &str) -> bool {
    matches!(kind, "vpn" | "wireguard")
}

/// A name that is safe to pass to `nmcli` as a value: not empty, not too long, not a flag, no control characters.
fn safe_name(name: &str, max: usize) -> bool {
    !name.is_empty()
        && name.len() <= max
        && !name.starts_with('-')
        && name.chars().all(|c| !c.is_control())
}

/// Reads `nmcli -t -f UUID,TYPE,NAME connection show`, with the connections that are up in `active`: the VPN
/// and WireGuard connections only, at most `MAX_VPNS` of them.
pub fn parse_vpns(all: &str, active: &str) -> Vec<Vpn> {
    let up: Vec<String> = active
        .lines()
        .filter_map(|line| match fields(line).as_slice() {
            [uuid, kind, ..] if is_vpn(kind) => Some(uuid.clone()),
            _ => None,
        })
        .collect();
    all.lines()
        .filter_map(|line| match fields(line).as_slice() {
            [uuid, kind, name, ..] if is_vpn(kind) && is_uuid(uuid) && safe_name(name, MAX_CONNECTION) => Some(Vpn {
                on: up.contains(uuid),
                uuid: uuid.clone(),
                name: name.clone(),
            }),
            _ => None,
        })
        .take(MAX_VPNS)
        .collect()
}

/// The VPN connections there are, and which are up.
pub fn vpns() -> Vec<Vpn> {
    let all = output("nmcli", &["-t", "-f", "UUID,TYPE,NAME", "connection", "show"]).unwrap_or_default();
    let active = output(
        "nmcli",
        &["-t", "-f", "UUID,TYPE,NAME", "connection", "show", "--active"],
    )
    .unwrap_or_default();
    parse_vpns(&all, &active)
}

/// Brings a VPN connection up or down.
pub fn set_vpn(uuid: &str, on: bool) -> bool {
    is_uuid(uuid) && done("nmcli", &["--wait", "20", "connection", if on { "up" } else { "down" }, "uuid", uuid])
}

/// Most saved Wi-Fi connections that are looked at for one network.
const MAX_PROFILES: usize = 64;

/// Reads `nmcli -t -f UUID,TYPE,NAME connection show`: the Wi-Fi connections, by UUID. The hotspot is not one.
pub fn parse_wifi_profiles(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| match fields(line).as_slice() {
            [uuid, kind, name, ..] if kind == "802-11-wireless" && name != HOTSPOT && is_uuid(uuid) => {
                Some(uuid.clone())
            }
            _ => None,
        })
        .take(MAX_PROFILES)
        .collect()
}

/// The saved connections of the network with this name (SSID), only those that are up when `active`. A connection's
/// own name need not be the network's, and another kind of connection (a VPN) may have the network's name: so they are
/// found by what they join, and acted on by UUID. The hotspot is never one of them.
fn profiles_of(ssid: &str, active: bool) -> Vec<String> {
    if ssid.is_empty() {
        return Vec::new();
    }
    let mut args = vec!["-t", "-f", "UUID,TYPE,NAME", "connection", "show"];
    if active {
        args.push("--active");
    }
    let list = output("nmcli", &args).unwrap_or_default();
    parse_wifi_profiles(&list)
        .into_iter()
        .filter(|uuid| ssid_of(uuid).as_deref() == Some(ssid) && !is_access_point(uuid))
        .collect()
}

/// The network name a saved connection joins, if it has one.
fn ssid_of(uuid: &str) -> Option<String> {
    let args = ["-e", "no", "-g", "802-11-wireless.ssid", "connection", "show", "uuid", uuid];
    output("nmcli", &args).map(|t| t.strip_suffix('\n').unwrap_or(&t).to_owned())
}

/// Whether a saved connection is an access point (a hotspot), not a network to join.
fn is_access_point(uuid: &str) -> bool {
    let args = ["-e", "no", "-g", "802-11-wireless.mode", "connection", "show", "uuid", uuid];
    output("nmcli", &args).is_some_and(|t| t.trim() == "ap")
}

/// The saved connections that join the network with this name (SSID), by UUID. Joining a listed network uses these,
/// never a connection that only has the same name.
pub fn saved_for(ssid: &str) -> Vec<String> {
    profiles_of(ssid, false)
}

/// The connections that are new since `before`: a failed join deletes only these, never one that was there already.
pub fn made_since(before: &[String], after: &[String]) -> Vec<String> {
    after.iter().filter(|uuid| !before.contains(uuid)).cloned().collect()
}

/// Takes the network in use down. The connection is kept.
pub fn disconnect_wifi(ssid: &str) -> bool {
    let up = profiles_of(ssid, true);
    // each one is asked, also after one that failed
    let failed = up.iter().filter(|uuid| !done("nmcli", &["connection", "down", "uuid", uuid])).count();
    !up.is_empty() && failed == 0
}

/// Forgets a network: each saved connection that joins it is deleted, so the next join asks for the password again.
pub fn forget_wifi(ssid: &str) -> bool {
    let saved = profiles_of(ssid, false);
    let failed = saved.iter().filter(|uuid| !delete(uuid)).count();
    !saved.is_empty() && failed == 0
}

/// 8-4-4-4-12 hexadecimal digits.
fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// A version 4 UUID made of these random bytes.
pub fn uuid_from(mut bytes: [u8; 16]) -> String {
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..])
}

/// A new UUID for a connection that is about to be made, so that exactly it can be brought up or taken away again.
pub fn new_uuid() -> Option<String> {
    Some(uuid_from(random()?))
}

/// Brings a connection up.
pub fn up(uuid: &str) -> bool {
    is_uuid(uuid) && done("nmcli", &["--wait", "20", "connection", "up", "uuid", uuid])
}

/// Deletes a connection.
pub fn delete(uuid: &str) -> bool {
    is_uuid(uuid) && done("nmcli", &["connection", "delete", "uuid", uuid])
}

/// Deletes the hotspot there is, if any, by its UUID. True when there was one and it is gone.
pub fn delete_hotspot() -> bool {
    let gone = hotspot_uuid().is_some_and(|uuid| delete(&uuid));
    if gone && let Some(file) = hotspot_file() {
        let _ = std::fs::remove_file(file);
    }
    gone
}

/// The file that keeps the UUID of the hotspot this computer made, so it is known by more than its name.
fn hotspot_file() -> Option<PathBuf> {
    Some(state_home()?.join("zohara/hotspot-uuid"))
}

/// Keeps the UUID of the hotspot made, so that it is found again whatever its name.
pub fn remember_hotspot(uuid: &str) -> bool {
    let Some(file) = hotspot_file().filter(|_| is_uuid(uuid)) else {
        return false;
    };
    if let Some(folder) = file.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    std::fs::write(file, uuid).is_ok()
}

/// The UUID kept by `remember_hotspot`, if it is still a UUID.
fn kept_hotspot() -> Option<String> {
    let text = std::fs::read_to_string(hotspot_file()?).ok()?;
    let uuid = text.trim().to_owned();
    is_uuid(&uuid).then_some(uuid)
}

/// The hotspot among the saved connections: the one whose UUID was kept, or a Wi-Fi connection in access point mode
/// (`mode_of` gives a connection's Wi-Fi mode). A connection of the right name in client mode is not the hotspot.
pub fn find_hotspot(list: &str, mode_of: impl Fn(&str) -> Option<String>, kept: Option<&str>) -> Option<String> {
    let wifi: Vec<String> = list
        .lines()
        .filter_map(|line| match fields(line).as_slice() {
            [uuid, kind, ..] if kind == "802-11-wireless" && is_uuid(uuid) => Some(uuid.clone()),
            _ => None,
        })
        .take(MAX_PROFILES)
        .collect();
    if let Some(kept) = kept.filter(|k| wifi.iter().any(|u| u == k)) {
        return Some(kept.to_owned());
    }
    wifi.into_iter().find(|uuid| mode_of(uuid).as_deref() == Some("ap"))
}

/// The UUID of the hotspot there is, if any.
pub fn hotspot_uuid() -> Option<String> {
    let list = output("nmcli", &["-t", "-f", "UUID,TYPE,NAME", "connection", "show"])?;
    let mode_of = |uuid: &str| known_mode(&MODES, uuid, || {
        let args = ["-e", "no", "-g", "802-11-wireless.mode", "connection", "show", "uuid", uuid];
        output("nmcli", &args).map(|t| t.trim().to_owned())
    });
    find_hotspot(&list, mode_of, kept_hotspot().as_deref())
}

/// The Wi-Fi mode of each connection that has been asked about. Without a hotspot every saved network would be asked
/// about at every drawing of the panel, one run of `nmcli` each.
static MODES: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

/// The mode kept for a connection, else the one `ask` gives, kept from now on. An `ask` that fails keeps nothing.
fn known_mode(
    kept: &Mutex<BTreeMap<String, String>>,
    uuid: &str,
    ask: impl FnOnce() -> Option<String>,
) -> Option<String> {
    if let Some(mode) = kept.lock().unwrap_or_else(|e| e.into_inner()).get(uuid) {
        return Some(mode.clone());
    }
    let mode = ask()?;
    kept.lock().unwrap_or_else(|e| e.into_inner()).insert(uuid.to_owned(), mode.clone());
    Some(mode)
}

/// Every saved connection, by UUID. None when the list cannot be read: then nothing is known to be new.
pub fn all_connections() -> Option<Vec<String>> {
    let list = output("nmcli", &["-t", "-f", "UUID", "connection", "show"])?;
    Some(list.lines().filter(|l| is_uuid(l)).map(str::to_owned).collect())
}

/// Whether the connection with this UUID is up.
pub fn is_up(uuid: &str) -> bool {
    output("nmcli", &["-t", "-f", "UUID", "connection", "show", "--active"])
        .is_some_and(|t| t.lines().any(|l| l == uuid))
}

/// A network name typed by the person: a Wi-Fi name is at most 32 bytes.
pub fn valid_ssid(name: &str) -> bool {
    safe_name(name, MAX_SSID)
}

/// A WPA password: 8 to 63 printable ASCII characters, spaces too.
pub fn valid_password(password: &str) -> bool {
    (PASSWORD_MIN..=PASSWORD_MAX).contains(&password.len())
        && password.bytes().all(|b| (0x20..=0x7e).contains(&b))
}

/// A password made of random bytes, one character a byte. Each of the 64 characters is equally likely.
pub fn password_from(bytes: &[u8]) -> String {
    bytes
        .iter()
        .take(PASSWORD_MAX)
        .map(|b| char::from(ALPHABET[usize::from(*b) % ALPHABET.len()]))
        .collect()
}

/// Bytes from the system's random source; None when that cannot be read.
fn random() -> Option<[u8; 16]> {
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .ok()?;
    Some(bytes)
}

/// A new password from the system's random source; None when that cannot be read.
pub fn new_password() -> Option<String> {
    Some(password_from(&random()?))
}

/// The hotspot, if there is one: its name and whether it is up.
pub fn hotspot() -> Option<Hotspot> {
    let uuid = hotspot_uuid()?;
    let ssid = output(
        "nmcli",
        &["-e", "no", "-g", "802-11-wireless.ssid", "connection", "show", "uuid", &uuid],
    )
    .unwrap_or_default();
    Some(Hotspot {
        ssid: plain(ssid.trim(), MAX_SSID),
        on: is_up(&uuid),
    })
}

/// The networks to choose from: the scan also lists the hotspot this computer makes itself, which is not one to join or
/// to leave. Another network of the same name, not in use, stays.
pub fn without_own_hotspot(mut found: Vec<WifiNetwork>, hotspot: Option<&Hotspot>) -> Vec<WifiNetwork> {
    if let Some(own) = hotspot.filter(|h| h.on) {
        found.retain(|n| !(n.in_use && n.name == own.ssid));
    }
    found
}

/// The hotspot's password. It is asked for only when the person asks to see it, and never logged.
pub fn hotspot_password() -> Option<String> {
    let uuid = hotspot_uuid()?;
    output(
        "nmcli",
        &[
            "-s",
            // without it a `:` or a `\` of the password is shown with a `\` before it
            "-e",
            "no",
            "-g",
            "802-11-wireless-security.psk",
            "connection",
            "show",
            "uuid",
            &uuid,
        ],
    )
    .map(|t| t.trim_end_matches('\n').to_owned())
    .filter(|p| !p.is_empty())
}

/// Brings the hotspot up or down.
pub fn set_hotspot(on: bool) -> bool {
    hotspot_uuid().is_some_and(|uuid| {
        done(
            "nmcli",
            &["--wait", "20", "connection", if on { "up" } else { "down" }, "uuid", &uuid],
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_own_hotspot_is_not_a_network_to_join() {
        let net = |name: &str, in_use| WifiNetwork { name: name.into(), signal: 80, secured: true, in_use };
        let all = || vec![net("Zohara", true), net("Zohara", false), net("Home", false)];
        let spot = |on| Hotspot { ssid: "Zohara".into(), on };
        assert_eq!(without_own_hotspot(all(), Some(&spot(true))), [net("Zohara", false), net("Home", false)]);
        assert_eq!(without_own_hotspot(all(), Some(&spot(false))), all(), "it is off: the one in use is another's");
        assert_eq!(without_own_hotspot(all(), None), all());
        assert_eq!(without_own_hotspot(vec![net("Home", true)], Some(&spot(true))), [net("Home", true)]);
    }

    #[test]
    fn the_vpns_are_read_with_the_ones_up_marked() {
        let id = |n: u8| uuid_from([n; 16]);
        let all = format!(
            "{}:vpn:home\n{}:wireguard:work\n{}:802-3-ethernet:wired\n{}:vpn:my\\:net\n{}:vpn:home\n",
            id(1), id(2), id(3), id(4), id(5)
        );
        let active = format!("{}:wireguard:work\n{}:vpn:home\n", id(2), id(5));
        let found: Vec<_> = parse_vpns(&all, &active).into_iter().map(|v| (v.uuid, v.name, v.on)).collect();
        assert_eq!(
            found,
            vec![
                (id(1), "home".to_owned(), false),
                (id(2), "work".to_owned(), true),
                (id(4), "my:net".to_owned(), false),
                (id(5), "home".to_owned(), true),
            ],
            "two of one name are told apart"
        );
    }

    #[test]
    fn a_vpn_with_no_name_or_no_uuid_is_left_out() {
        let id = uuid_from([9; 16]);
        let list = parse_vpns(&format!("x:vpn:a\n{id}:vpn:\n{id}:vpn:ok\n"), "");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "ok");
    }

    #[test]
    fn the_vpn_list_is_capped() {
        let text: String = (0..100u8).map(|i| format!("{}:vpn:v{i}\n", uuid_from([i; 16]))).collect();
        assert_eq!(parse_vpns(&text, "").len(), MAX_VPNS);
    }

    #[test]
    fn names_that_are_flags_or_control_text_are_refused_before_nmcli() {
        assert!(!set_vpn("-x", true));
        assert!(!set_vpn("", true));
        assert!(!disconnect_wifi(""));
        assert!(!forget_wifi(""));
        assert!(!up("--x"));
        assert!(!delete("home"));
    }

    #[test]
    fn only_wifi_connections_are_forgotten_and_never_the_hotspot() {
        let id = |n: u8| uuid_from([n; 16]);
        let text = format!(
            "{}:802-11-wireless:Home\n{}:vpn:Home\n{}:802-11-wireless:{HOTSPOT}\nnot-a-uuid:802-11-wireless:x\n{}:802-3-ethernet:Home\n{}:802-11-wireless:Home 1\n",
            id(1), id(2), id(3), id(4), id(5)
        );
        assert_eq!(parse_wifi_profiles(&text), vec![id(1), id(5)]);
    }

    #[test]
    fn a_new_uuid_has_the_shape_of_one() {
        assert_eq!(uuid_from([0; 16]), "00000000-0000-4000-8000-000000000000");
        assert_eq!(uuid_from([255; 16]), "ffffffff-ffff-4fff-bfff-ffffffffffff");
        assert!(is_uuid(&uuid_from([0xa7; 16])));
        assert!(!is_uuid("00000000-0000-4000-8000-00000000000g"));
        assert!(!is_uuid(""));
    }

    #[test]
    fn a_wifi_name_is_at_most_32_bytes() {
        assert!(valid_ssid("Cafe Wi-Fi"));
        assert!(valid_ssid(&"s".repeat(32)));
        assert!(!valid_ssid(&"s".repeat(33)));
        assert!(!valid_ssid("tab\there"));
    }

    #[test]
    fn a_password_is_8_to_63_printable_ascii() {
        assert!(valid_password("abcdefgh"));
        assert!(valid_password(&"p".repeat(63)));
        assert!(!valid_password("abcdefg"));
        assert!(!valid_password(&"p".repeat(64)));
        assert!(valid_password("has spaces in it"));
        assert!(!valid_password("tab\tinside!"));
        assert!(!valid_password("ünïcödé!"));
    }

    #[test]
    fn a_generated_password_takes_each_byte_as_one_character() {
        let bytes: Vec<u8> = (0..16).collect();
        let password = password_from(&bytes);
        assert_eq!(password.len(), 16);
        assert!(valid_password(&password));
        assert_eq!(password_from(&[0, 63, 64, 255]), "A_A_");
        assert_eq!(password_from(&[0]), "A");
        assert_eq!(password_from(&[63]), "_");
        assert_eq!(password_from(&[64]), "A");
    }

    #[test]
    fn a_generated_password_is_never_longer_than_the_limit() {
        assert_eq!(password_from(&[7u8; 100]).len(), PASSWORD_MAX);
    }

    #[test]
    fn the_hotspot_is_an_access_point_or_the_kept_uuid_not_just_a_name() {
        let id = |n: u8| uuid_from([n; 16]);
        let list = format!(
            "{}:802-11-wireless:Home\n{}:802-3-ethernet:wired\n{}:802-11-wireless:Zohara hotspot\n{}:802-11-wireless:Cafe\n",
            id(1), id(2), id(3), id(4)
        );
        let modes = |uuid: &str| {
            Some(match uuid {
                u if u == id(3) => "infrastructure".to_owned(),
                u if u == id(4) => "ap".to_owned(),
                _ => "infrastructure".to_owned(),
            })
        };
        // a connection of the old name in client mode is not the hotspot; one in access point mode is, whatever its name
        assert_eq!(find_hotspot(&list, modes, None), Some(id(4)));
        // the kept UUID wins, even when another profile is an access point
        assert_eq!(find_hotspot(&list, modes, Some(&id(1))), Some(id(1)));
        // a kept UUID that is no longer there is not used
        assert_eq!(find_hotspot(&list, modes, Some(&id(9))), Some(id(4)));
        assert_eq!(find_hotspot(&format!("{}:802-11-wireless:Home\n", id(1)), |_| None, None), None);
        assert_eq!(find_hotspot("", modes, None), None);
    }

    #[test]
    fn a_connections_mode_is_asked_for_once() {
        let kept = Mutex::new(BTreeMap::new());
        assert_eq!(known_mode(&kept, "a", || None), None);
        assert_eq!(known_mode(&kept, "a", || Some("ap".into())).as_deref(), Some("ap"), "a failure was not kept");
        assert_eq!(known_mode(&kept, "a", || panic!("asked again")).as_deref(), Some("ap"));
    }

    #[test]
    fn a_failed_join_removes_only_the_connections_it_made() {
        let (a, b, c) = (uuid_from([1; 16]), uuid_from([2; 16]), uuid_from([3; 16]));
        assert_eq!(made_since(std::slice::from_ref(&a), &[a.clone(), b.clone()]), vec![b.clone()]);
        assert_eq!(made_since(&[a.clone(), c.clone()], &[a.clone(), b.clone(), c.clone()]), vec![b]);
        assert!(made_since(std::slice::from_ref(&a), std::slice::from_ref(&a)).is_empty());
    }
}
