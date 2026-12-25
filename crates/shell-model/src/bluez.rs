//! Bluetooth pairing's rules: which devices are offered, what they are called and what they look like, what BlueZ may
//! ask and what is answered, and the sentences the page shows. Everything BlueZ or a device sends is text of its own
//! choosing, so each of it is bounded here. Pure logic, no bus and no display.

/// The longest device name shown, in characters.
pub const MOST_NAME: usize = 64;
/// Most devices offered on the pairing page.
pub const MOST_FOUND: usize = 40;
/// How long BlueZ is given to pair (it gives up about a minute in itself), to connect, and for the short calls.
pub const PAIR_MS: u32 = 60_000;
pub const CONNECT_MS: u32 = 30_000;
pub const CALL_MS: u32 = 5_000;
/// A question that is not answered in this many seconds is refused.
pub const ASK_SECS: u64 = 45;

/// What the page says when the device takes back its question.
pub const STOPPED: &str = "The device stopped the pairing.";

/// The kind of a device, from its icon (BlueZ's `Icon`) or else from its class: a picture is chosen by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Headset,
    Speaker,
    Keyboard,
    Mouse,
    Gamepad,
    Phone,
    Computer,
    Tablet,
    Display,
    Camera,
    Printer,
    Other,
}

/// The kind of a device from its icon name and its class of device (the major class is in bits 8 to 12).
pub fn kind_of(icon: &str, class: u32) -> Kind {
    match icon {
        "audio-headset" | "audio-headphones" => Kind::Headset,
        "audio-card" | "audio-speakers" | "multimedia-player" => Kind::Speaker,
        "input-keyboard" => Kind::Keyboard,
        "input-mouse" => Kind::Mouse,
        "input-gaming" => Kind::Gamepad,
        "input-tablet" => Kind::Tablet,
        "phone" => Kind::Phone,
        "computer" => Kind::Computer,
        "video-display" => Kind::Display,
        "camera-photo" | "camera-video" => Kind::Camera,
        "printer" => Kind::Printer,
        _ => match (class >> 8) & 0x1f {
            1 => Kind::Computer,
            2 => Kind::Phone,
            4 => Kind::Speaker,
            6 => Kind::Camera,
            _ => Kind::Other,
        },
    }
}

/// The picture names for a kind, the first one the theme has. The last one is always Bluetooth's own.
pub fn icon_names(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Headset => &["audio-headset-symbolic", "audio-headphones-symbolic", "bluetooth-symbolic"],
        Kind::Speaker => &["audio-speakers-symbolic", "audio-card-symbolic", "bluetooth-symbolic"],
        Kind::Keyboard => &["input-keyboard-symbolic", "bluetooth-symbolic"],
        Kind::Mouse => &["input-mouse-symbolic", "bluetooth-symbolic"],
        Kind::Gamepad => &["input-gaming-symbolic", "bluetooth-symbolic"],
        Kind::Tablet => &["input-tablet-symbolic", "bluetooth-symbolic"],
        Kind::Phone => &["phone-symbolic", "bluetooth-symbolic"],
        Kind::Computer => &["computer-symbolic", "bluetooth-symbolic"],
        Kind::Display => &["video-display-symbolic", "bluetooth-symbolic"],
        Kind::Camera => &["camera-photo-symbolic", "bluetooth-symbolic"],
        Kind::Printer => &["printer-symbolic", "bluetooth-symbolic"],
        Kind::Other => &["bluetooth-symbolic"],
    }
}

/// A device name as shown: control characters and the text-direction marks become spaces, the ends are trimmed and it
/// is cut to `MOST_NAME` characters. None when nothing is left.
pub fn clean_name(text: &str) -> Option<String> {
    let name: String = text
        .chars()
        .map(|c| match c {
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .take(MOST_NAME)
        .collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// A device's object path: `/org/bluez/hciN/dev_` and letters, digits or underscores. Nothing below it.
pub fn is_device_path(path: &str) -> bool {
    path.strip_prefix("/org/bluez/")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(adapter, dev)| {
            adapter.starts_with("hci")
                && dev.strip_prefix("dev_").is_some_and(|mac| {
                    !mac.is_empty() && mac.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                })
        })
}

/// One device on the pairing page: where BlueZ has it, its name and its kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub path: String,
    pub name: String,
    pub kind: Kind,
}

/// The devices to offer: only those with a path BlueZ gave, one entry each, by name, and at most `MOST_FOUND`.
pub fn listed(mut found: Vec<Found>) -> Vec<Found> {
    found.retain(|f| is_device_path(&f.path) && !f.name.is_empty());
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found.dedup_by(|a, b| a.path == b.path);
    found.sort_by_key(|f| (f.name.to_lowercase(), f.path.clone()));
    found.truncate(MOST_FOUND);
    found
}

/// The six digits of a passkey, as the device shows them. None above 999999.
pub fn passkey_text(code: u32) -> Option<String> {
    (code <= 999_999).then(|| format!("{code:06}"))
}

/// A passkey typed here: one to six digits.
pub fn passkey_typed(text: &str) -> Option<u32> {
    let text = text.trim();
    (!text.is_empty() && text.len() <= 6 && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse::<u32>().ok())
        .flatten()
        .filter(|code| *code <= 999_999)
}

/// A PIN typed here: one to sixteen printable ASCII characters, as BlueZ takes them.
pub fn pin_ok(pin: &str) -> bool {
    (1..=16).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_graphic())
}

/// Whether BlueZ may ask this device something now: only for the device the person started pairing (or connecting)
/// from the page. Anything else is refused.
pub fn request_for(started: Option<&str>, device: &str) -> bool {
    is_device_path(device) && started == Some(device)
}

/// What BlueZ asks the person, as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// The number to compare with the device's: Yes or No.
    Compare(String),
    /// The number to type on the device: nothing to answer, only Cancel.
    Type(String),
    /// A PIN typed here.
    Pin,
    /// A passkey typed here.
    Passkey,
    /// Yes or No to pairing without a number.
    Allow,
}

/// The question in plain words. `name` is the device's name as shown.
pub fn ask_sentence(ask: &Ask, name: &str) -> String {
    match ask {
        Ask::Compare(code) => format!("Pair with {name}? Check that {code} shows on it too, then press Yes."),
        Ask::Type(code) => format!("Type {code} on {name}, then press Enter on it."),
        Ask::Pin => format!("{name} asks for a PIN. Type it, then press Enter."),
        Ask::Passkey => format!("{name} asks for a six-digit code. Type it, then press Enter."),
        Ask::Allow => format!("Pair with {name}?"),
    }
}

/// Where the search for devices stands, when it is not simply looking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Search {
    Looking,
    Off,
    NoAdapter,
    NoService,
    Unavailable,
}

impl Search {
    pub fn sentence(self) -> &'static str {
        match self {
            Self::Looking => "Looking for devices nearby. Put the device in pairing mode.",
            Self::Off => "Bluetooth is off. Switch it on first.",
            Self::NoAdapter => "This computer has no Bluetooth adapter.",
            Self::NoService => "The Bluetooth service is not running.",
            Self::Unavailable => "Could not look for devices.",
        }
    }
}

/// A plain sentence for a failed call, from BlueZ's error name (`org.bluez.Error.X`). Anything else is "Could not pair."
pub fn error_sentence(name: &str) -> &'static str {
    match name.strip_prefix("org.bluez.Error.").unwrap_or_default() {
        "AuthenticationCanceled" | "AuthenticationRejected" | "Rejected" | "Canceled" => {
            "Pairing was refused or cancelled."
        }
        "AuthenticationFailed" | "AuthenticationTimeout" => "The code did not match, or the device did not answer.",
        "ConnectionAttemptFailed" => "The device did not answer.",
        "AlreadyExists" => "The device is already paired.",
        "InProgress" => "Another pairing or search is under way.",
        "NotReady" | "NotAvailable" => "Bluetooth is not ready. Switch it on and try again.",
        "DoesNotExist" => "The device is no longer nearby.",
        _ => "Could not pair.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_names_pick_the_kind() {
        assert_eq!(kind_of("audio-headset", 0), Kind::Headset);
        assert_eq!(kind_of("input-keyboard", 0), Kind::Keyboard);
        assert_eq!(kind_of("", 0x0000_0414), Kind::Speaker, "major class 4 is audio");
        assert_eq!(kind_of("", 0x0000_0400), Kind::Speaker);
        assert_eq!(kind_of("something-else", 0x0000_0100), Kind::Computer);
        assert_eq!(kind_of("\u{1b}[31m", 0x0000_1f00), Kind::Other);
        assert_eq!(kind_of("", 0), Kind::Other);
    }

    #[test]
    fn every_kind_ends_with_bluetooths_own_picture() {
        for kind in [Kind::Headset, Kind::Keyboard, Kind::Phone, Kind::Other] {
            assert_eq!(icon_names(kind).last(), Some(&"bluetooth-symbolic"));
        }
    }

    #[test]
    fn a_name_is_cleaned_and_cut() {
        assert_eq!(clean_name("  Buds\nline two  "), Some("Buds line two".to_owned()));
        assert_eq!(clean_name("a\u{202e}b"), Some("a b".to_owned()));
        assert_eq!(clean_name(" \t\n "), None);
        assert_eq!(clean_name(&"x".repeat(300)).map(|n| n.chars().count()), Some(MOST_NAME));
        assert_eq!(clean_name("زہرا"), Some("زہرا".to_owned()), "letters outside ASCII stay");
    }

    #[test]
    fn only_a_device_path_is_taken() {
        assert!(is_device_path("/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF"));
        assert!(!is_device_path("/org/bluez/hci0"));
        assert!(!is_device_path("/org/bluez/hci0/dev_AA/service0001"));
        assert!(!is_device_path("/org/bluez/hci0/dev_AA;rm"));
        assert!(!is_device_path("/org/bluez/hci0/dev_"));
        assert!(!is_device_path("/org/other/hci0/dev_AA"));
    }

    #[test]
    fn the_list_keeps_named_devices_once_by_name() {
        let found = |path: &str, name: &str| Found { path: path.into(), name: name.into(), kind: Kind::Other };
        let list = listed(vec![
            found("/org/bluez/hci0/dev_BB", "Speaker"),
            found("/org/bluez/hci0/dev_AA", "Buds"),
            found("/org/bluez/hci0/dev_AA", "Buds"),
            found("/org/bluez/hci0/dev_CC", ""),
            found("/org/bluez/hci0/dev_DD/x", "Bad path"),
        ]);
        let names: Vec<&str> = list.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Buds", "Speaker"]);
    }

    #[test]
    fn the_list_is_cut() {
        let many = (0..MOST_FOUND + 5)
            .map(|i| Found { path: format!("/org/bluez/hci0/dev_{i:02}"), name: format!("d{i:02}"), kind: Kind::Other })
            .collect();
        assert_eq!(listed(many).len(), MOST_FOUND);
    }

    #[test]
    fn a_passkey_has_six_digits() {
        assert_eq!(passkey_text(42), Some("000042".to_owned()));
        assert_eq!(passkey_text(999_999), Some("999999".to_owned()));
        assert_eq!(passkey_text(1_000_000), None);
        assert_eq!(passkey_typed("000042"), Some(42));
        assert_eq!(passkey_typed(" 123456 "), Some(123_456));
        assert_eq!(passkey_typed("1234567"), None);
        assert_eq!(passkey_typed("12a"), None);
        assert_eq!(passkey_typed("1000000"), None);
        assert_eq!(passkey_typed(""), None);
    }

    #[test]
    fn a_pin_is_printable_and_short() {
        assert!(pin_ok("0000"));
        assert!(pin_ok(&"p".repeat(16)));
        assert!(!pin_ok(""));
        assert!(!pin_ok(&"p".repeat(17)));
        assert!(!pin_ok("12\n"));
        assert!(!pin_ok("a b"));
    }

    #[test]
    fn only_the_device_the_person_started_may_ask() {
        let dev = "/org/bluez/hci0/dev_AA_BB";
        assert!(request_for(Some(dev), dev));
        assert!(!request_for(None, dev), "nothing started");
        assert!(!request_for(Some("/org/bluez/hci0/dev_CC"), dev), "another device");
        assert!(!request_for(Some("/org/bluez/hci0/dev_AA;x"), "/org/bluez/hci0/dev_AA;x"), "not a device path");
    }

    #[test]
    fn the_questions_read_plainly() {
        let text = ask_sentence(&Ask::Compare("123456".into()), "Buds");
        assert!(text.contains("123456") && text.contains("Buds") && text.contains("Yes"));
        assert!(ask_sentence(&Ask::Type("000042".into()), "Keys").contains("Type 000042 on Keys"));
        assert!(ask_sentence(&Ask::Pin, "Mouse").contains("PIN"));
    }

    #[test]
    fn a_bluez_error_gets_a_sentence() {
        assert_eq!(error_sentence("org.bluez.Error.AuthenticationCanceled"), "Pairing was refused or cancelled.");
        assert_eq!(error_sentence("org.bluez.Error.AuthenticationFailed"), "The code did not match, or the device did not answer.");
        assert_eq!(error_sentence("org.bluez.Error.Something"), "Could not pair.");
        assert_eq!(error_sentence("evil \"name\""), "Could not pair.");
    }

    #[test]
    fn a_search_says_why_it_finds_nothing() {
        assert!(Search::Off.sentence().contains("off"));
        assert!(Search::NoService.sentence().contains("not running"));
        assert!(Search::Looking.sentence().starts_with("Looking"));
    }
}
