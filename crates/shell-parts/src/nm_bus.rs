//! Connections that carry a password are given to NetworkManager over D-Bus (`AddConnection`, as `nmcli` itself does):
//! a password is never a word of a command line, where other programs could read it, and `nmcli` cannot be given one for
//! a new connection any other way (`nmcli --ask connection add` does not ask for it). Every call takes a while: make it
//! off the thread that draws.

use std::collections::HashMap;

use gtk4::gio;
use gtk4::glib::{Variant, variant::ToVariant};
use shell_services::network as nm;

const NM: &str = "org.freedesktop.NetworkManager";

/// A new Wi-Fi connection.
struct Wifi<'a> {
    uuid: &'a str,
    /// What the connection is called.
    id: &'a str,
    ssid: &'a str,
    password: Option<&'a str>,
    /// An access point of our own (the hotspot), else a hidden network that is joined.
    hotspot: bool,
}

/// One group of settings: its keys and values.
fn group(pairs: &[(&'static str, Variant)]) -> HashMap<&'static str, Variant> {
    pairs.iter().cloned().collect()
}

/// The parameters of `AddConnection`: `(a{sa{sv}})`.
fn settings(wifi: &Wifi) -> Variant {
    let mut all: HashMap<&str, HashMap<&str, Variant>> = HashMap::new();
    let mut connection = vec![
        ("uuid", wifi.uuid.to_variant()),
        ("id", wifi.id.to_variant()),
        ("type", "802-11-wireless".to_variant()),
    ];
    let mut radio = vec![("ssid", wifi.ssid.as_bytes().to_variant())];
    if wifi.hotspot {
        // not started by itself at a start of the computer
        connection.push(("autoconnect", false.to_variant()));
        radio.push(("mode", "ap".to_variant()));
        all.insert("ipv4", group(&[("method", "shared".to_variant())]));
    } else {
        radio.push(("hidden", true.to_variant()));
    }
    all.insert("connection", group(&connection));
    all.insert("802-11-wireless", group(&radio));
    if let Some(password) = wifi.password {
        let mut secured = vec![("key-mgmt", "wpa-psk".to_variant()), ("psk", password.to_variant())];
        if wifi.hotspot {
            // our own access point takes WPA2 with AES only, never the old WPA or TKIP
            secured.push(("proto", vec!["rsn"].to_variant()));
            secured.push(("pairwise", vec!["ccmp"].to_variant()));
            secured.push(("group", vec!["ccmp"].to_variant()));
        }
        all.insert("802-11-wireless-security", group(&secured));
    }
    (all,).to_variant()
}

/// Saves the connection. An error is named without its text, which might repeat what was sent.
fn add(wifi: &Wifi) -> bool {
    let made = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).and_then(|bus| {
        bus.call_sync(
            Some(NM),
            "/org/freedesktop/NetworkManager/Settings",
            "org.freedesktop.NetworkManager.Settings",
            "AddConnection",
            Some(&settings(wifi)),
            None,
            gio::DBusCallFlags::NONE,
            20_000,
            gio::Cancellable::NONE,
        )
    });
    if let Err(e) = &made {
        let name = gio::DBusError::remote_error(e).unwrap_or_default();
        eprintln!("shell-parts: NetworkManager did not take the connection: {name}");
    }
    made.is_ok()
}

/// Joins a network that does not show in the list. With a password it is secured. A join that fails leaves nothing
/// behind, and no connection that was there before is touched.
pub fn connect_hidden(name: &str, password: Option<&str>) -> bool {
    if !nm::valid_ssid(name) || password.is_some_and(|p| !nm::valid_password(p)) {
        return false;
    }
    let Some(uuid) = nm::new_uuid() else {
        return false;
    };
    let wifi = Wifi { uuid: &uuid, id: name, ssid: name, password, hotspot: false };
    if !add(&wifi) {
        return false;
    }
    let joined = nm::up(&uuid);
    if !joined {
        nm::delete(&uuid);
    }
    joined
}

/// Makes the hotspot (replacing one there is) with its network name and password, and brings it up.
pub fn create_hotspot(ssid: &str, password: &str) -> bool {
    if !nm::valid_ssid(ssid) || !nm::valid_password(password) {
        return false;
    }
    let Some(uuid) = nm::new_uuid() else {
        return false;
    };
    // the old one goes first: its name is the same
    nm::delete_hotspot();
    let wifi = Wifi { uuid: &uuid, id: nm::HOTSPOT, ssid, password: Some(password), hotspot: true };
    add(&wifi) && nm::up(&uuid)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value of a key in a group of the parameters.
    fn value(parameters: &Variant, group: &str, key: &str) -> Option<Variant> {
        let all: HashMap<String, HashMap<String, Variant>> = parameters.child_value(0).get()?;
        all.get(group)?.get(key).cloned()
    }

    fn text(parameters: &Variant, group: &str, key: &str) -> Option<String> {
        value(parameters, group, key)?.get()
    }

    #[test]
    fn a_hotspot_is_an_access_point_with_its_password() {
        let parameters = settings(&Wifi {
            uuid: "u",
            id: nm::HOTSPOT,
            ssid: "Zohara",
            password: Some("secret-pw-1"),
            hotspot: true,
        });
        assert_eq!(parameters.type_().as_str(), "(a{sa{sv}})");
        assert_eq!(text(&parameters, "802-11-wireless", "mode").as_deref(), Some("ap"));
        assert_eq!(text(&parameters, "802-11-wireless-security", "psk").as_deref(), Some("secret-pw-1"));
        assert_eq!(text(&parameters, "ipv4", "method").as_deref(), Some("shared"));
        for (key, only) in [("proto", "rsn"), ("pairwise", "ccmp"), ("group", "ccmp")] {
            let list: Option<Vec<String>> = value(&parameters, "802-11-wireless-security", key).and_then(|v| v.get());
            assert_eq!(list, Some(vec![only.to_owned()]), "{key}");
        }
        let ssid: Option<Vec<u8>> = value(&parameters, "802-11-wireless", "ssid").and_then(|v| v.get());
        assert_eq!(ssid.as_deref(), Some(b"Zohara".as_slice()));
        let auto: Option<bool> = value(&parameters, "connection", "autoconnect").and_then(|v| v.get());
        assert_eq!(auto, Some(false));
    }

    #[test]
    fn a_hidden_network_without_a_password_has_no_security() {
        let parameters = settings(&Wifi { uuid: "u", id: "n", ssid: "n", password: None, hotspot: false });
        let hidden: Option<bool> = value(&parameters, "802-11-wireless", "hidden").and_then(|v| v.get());
        assert_eq!(hidden, Some(true));
        assert!(value(&parameters, "802-11-wireless-security", "psk").is_none());
        assert!(value(&parameters, "ipv4", "method").is_none(), "a joined network gets its address as usual");
    }

    #[test]
    fn a_bad_name_or_password_is_refused_before_anything_is_asked() {
        assert!(!connect_hidden("", None));
        assert!(!connect_hidden(&"s".repeat(33), None));
        assert!(!connect_hidden("home", Some("short")));
        assert!(!create_hotspot("Zohara", "short"));
        assert!(!create_hotspot("", "long-enough-1"));
    }
}
