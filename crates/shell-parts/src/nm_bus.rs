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
    // kept by UUID, so the hotspot is found again even if its name is changed
    add(&wifi) && {
        nm::remember_hotspot(&uuid);
        nm::up(&uuid)
    }
}

/// A connection's settings as NetworkManager gives and takes them: `a{sa{sv}}`.
type Settings = HashMap<String, HashMap<String, Variant>>;

/// The settings with a new network name or password. `secrets` are the ones the connection keeps, which its settings do
/// not carry: an update without them would lose the password.
fn changed(mut all: Settings, secrets: Settings, ssid: Option<&str>, password: Option<&str>) -> Settings {
    for (name, values) in secrets {
        all.entry(name).or_default().extend(values);
    }
    if let Some(ssid) = ssid {
        all.entry("802-11-wireless".into()).or_default().insert("ssid".into(), ssid.as_bytes().to_variant());
    }
    if let Some(password) = password {
        let secured = all.entry("802-11-wireless-security".into()).or_default();
        let kind: Option<String> = secured.get("key-mgmt").and_then(Variant::get);
        if !matches!(kind.as_deref(), Some("wpa-psk" | "sae")) {
            secured.insert("key-mgmt".into(), "wpa-psk".to_variant());
        }
        secured.insert("psk".into(), password.to_variant());
    }
    all
}

/// One call to NetworkManager. An error is named without its text, which might repeat what was sent.
fn call(bus: &gio::DBusConnection, path: &str, interface: &str, method: &str, parameters: Option<&Variant>) -> Option<Variant> {
    bus.call_sync(
        Some(NM),
        path,
        interface,
        method,
        parameters,
        None,
        gio::DBusCallFlags::NONE,
        20_000,
        gio::Cancellable::NONE,
    )
    .map_err(|e| {
        let name = gio::DBusError::remote_error(&e).unwrap_or_default();
        eprintln!("shell-parts: NetworkManager refused {method}: {name}");
    })
    .ok()
}

/// Saves the saved connection `uuid` with a new name or password, everything else kept.
fn update(uuid: &str, ssid: Option<&str>, password: Option<&str>) -> Option<()> {
    const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
    const CONNECTION: &str = "org.freedesktop.NetworkManager.Settings.Connection";
    let bus = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).ok()?;
    let found = call(&bus, "/org/freedesktop/NetworkManager/Settings", SETTINGS, "GetConnectionByUuid", Some(&(uuid,).to_variant()))?;
    let path = found.child_value(0).str()?.to_owned();
    let all: Settings = call(&bus, &path, CONNECTION, "GetSettings", None)?.child_value(0).get()?;
    let secrets: Settings = if all.contains_key("802-11-wireless-security") {
        let wanted = ("802-11-wireless-security",).to_variant();
        call(&bus, &path, CONNECTION, "GetSecrets", Some(&wanted))?.child_value(0).get()?
    } else {
        Settings::new()
    };
    let new = changed(all, secrets, ssid, password);
    call(&bus, &path, CONNECTION, "Update", Some(&(new,).to_variant()))?;
    Some(())
}

/// Gives the hotspot a new network name, a new password, or both. It is started again when it was on, so that the change
/// holds at once. The password goes over D-Bus, never on a command line.
pub fn change_hotspot(ssid: Option<&str>, password: Option<&str>) -> bool {
    if ssid.is_some_and(|s| !nm::valid_ssid(s)) || password.is_some_and(|p| !nm::valid_password(p)) {
        return false;
    }
    let Some(uuid) = nm::hotspot_uuid() else {
        return false;
    };
    let on = nm::is_up(&uuid);
    if update(&uuid, ssid, password).is_none() {
        return false;
    }
    !on || nm::up(&uuid)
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
    fn a_change_keeps_the_rest_and_the_password_that_is_kept() {
        let part = |pairs: &[(&str, Variant)]| pairs.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect::<HashMap<_, _>>();
        let all: Settings = [
            ("802-11-wireless".to_owned(), part(&[("ssid", b"Old".as_slice().to_variant()), ("mode", "ap".to_variant()), ("band", "a".to_variant())])),
            ("802-11-wireless-security".to_owned(), part(&[("key-mgmt", "wpa-psk".to_variant())])),
        ]
        .into();
        let secrets: Settings = [("802-11-wireless-security".to_owned(), part(&[("psk", "kept-password".to_variant())]))].into();

        let renamed = (changed(all.clone(), secrets.clone(), Some("New"), None),).to_variant();
        assert_eq!(renamed.type_().as_str(), "(a{sa{sv}})");
        let ssid: Option<Vec<u8>> = value(&renamed, "802-11-wireless", "ssid").and_then(|v| v.get());
        assert_eq!(ssid.as_deref(), Some(b"New".as_slice()));
        assert_eq!(text(&renamed, "802-11-wireless", "band").as_deref(), Some("a"), "the rest is kept");
        assert_eq!(text(&renamed, "802-11-wireless-security", "psk").as_deref(), Some("kept-password"));

        let new_password = (changed(all, secrets, None, Some("another-one")),).to_variant();
        assert_eq!(text(&new_password, "802-11-wireless-security", "psk").as_deref(), Some("another-one"));
        let ssid: Option<Vec<u8>> = value(&new_password, "802-11-wireless", "ssid").and_then(|v| v.get());
        assert_eq!(ssid.as_deref(), Some(b"Old".as_slice()));

        let open = (changed(Settings::new(), Settings::new(), None, Some("another-one")),).to_variant();
        assert_eq!(text(&open, "802-11-wireless-security", "key-mgmt").as_deref(), Some("wpa-psk"), "an open hotspot is secured");
    }

    #[test]
    fn a_bad_name_or_password_is_refused_before_anything_is_asked() {
        assert!(!connect_hidden("", None));
        assert!(!connect_hidden(&"s".repeat(33), None));
        assert!(!connect_hidden("home", Some("short")));
        assert!(!create_hotspot("Zohara", "short"));
        assert!(!create_hotspot("", "long-enough-1"));
        assert!(!change_hotspot(Some(""), None));
        assert!(!change_hotspot(None, Some("short")));
    }
}
