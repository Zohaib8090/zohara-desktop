//! The pages of Zohara Settings that the Start menu's search and the Super+X menu can open. The labels are the ones
//! `zohara-settings --page` takes; the words are what a person may type for them.

/// (page label, further words), in the order rows are shown.
const PAGES: &[(&str, &str)] = &[
    ("System", "system computer"),
    ("Bluetooth & devices", "bluetooth devices pair headset headphones"),
    ("Network & internet", "network internet wifi wi-fi wireless ethernet vpn hotspot"),
    ("Personalization", "personalization personalisation wallpaper background theme colors colours dark light look"),
    ("Apps", "apps applications programs installed uninstall"),
    ("Accounts", "accounts users password sign-in"),
    ("Time & language", "time date clock language region timezone"),
    ("Accessibility", "accessibility magnifier zoom contrast captions"),
    ("Privacy & security", "privacy security firewall permissions camera microphone"),
    ("Display", "display screen resolution brightness scale monitor night"),
    ("Sound", "sound audio volume speaker microphone"),
    ("Notifications", "notifications alerts disturb"),
    ("Power & battery", "power battery sleep energy charge"),
    ("Storage", "storage disk space drive"),
    ("Mouse", "mouse pointer cursor scroll"),
    ("Touchpad", "touchpad trackpad gestures"),
    ("Keyboard", "keyboard layout shortcuts typing"),
    ("Printers", "printers printer printing scanner"),
    ("Default apps", "default apps browser open with"),
    ("About", "about version computer name"),
];

/// Whether `label` is one of the pages: nothing else is passed on to Settings.
pub fn is_page(label: &str) -> bool {
    PAGES.iter().any(|(page, _)| *page == label)
}

/// The most rows a search lists.
const MOST_ROWS: usize = 4;

/// The pages for what was typed: a word of the page's name or one of its words starts with it. Under two letters is
/// too little.
pub fn find(query: &str) -> Vec<&'static str> {
    let query = query.trim().to_ascii_lowercase();
    if query.chars().count() < 2 {
        return Vec::new();
    }
    PAGES
        .iter()
        .filter(|(page, words)| {
            let page = page.to_ascii_lowercase();
            page.starts_with(&query) || page.split_whitespace().chain(words.split_whitespace()).any(|w| w.starts_with(&query))
        })
        .map(|(page, _)| *page)
        .take(MOST_ROWS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_person_types_finds_the_page() {
        for (typed, page) in [("wifi", "Network & internet"), ("Wi-Fi", "Network & internet"), ("blue", "Bluetooth & devices"),
            ("volume", "Sound"), ("sound", "Sound"), ("display", "Display"), ("network & int", "Network & internet")] {
            assert!(find(typed).contains(&page), "{typed}: {:?}", find(typed));
        }
    }

    #[test]
    fn nothing_for_too_little_or_nonsense() {
        for typed in ["", " ", "w", "zzz", "日本"] {
            assert!(find(typed).is_empty(), "{typed}");
        }
    }

    #[test]
    fn every_label_is_one_settings_takes() {
        let labels: Vec<&str> = PAGES.iter().map(|(page, _)| *page).collect();
        assert_eq!(labels, ["System", "Bluetooth & devices", "Network & internet", "Personalization", "Apps", "Accounts",
            "Time & language", "Accessibility", "Privacy & security", "Display", "Sound", "Notifications",
            "Power & battery", "Storage", "Mouse", "Touchpad", "Keyboard", "Printers", "Default apps", "About"]);
        assert!(is_page("Sound") && !is_page("sound") && !is_page("Sound; rm -rf /") && !is_page(""));
    }
}
