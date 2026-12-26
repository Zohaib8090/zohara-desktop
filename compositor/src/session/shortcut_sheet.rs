//! The list of the shortcuts as they are now, with the settings' own, for the shell's cheat sheet (Super+slash or
//! Super+F1). It goes to `zohara-shortcuts-$WAYLAND_DISPLAY` in the runtime directory: a line a shortcut, with a tab
//! between the group, what it does and each of its keys.

use crate::config::{Action, Chord};

/// The most keys shown for one action.
const MOST_KEYS: usize = 3;

/// The groups in their order: what each action is called in the settings, and what it does.
const SHEET: &[(&str, &[(&str, &str)])] = &[
    ("Programs", &[
        ("terminal", "Terminal"),
        ("files", "Files"),
        ("run", "Run a command"),
        ("taskbar-*", "Program N of the taskbar"),
    ]),
    ("Desktop", &[
        ("overview", "Overview of the windows"),
        ("show-desktop", "Show the desktop, or bring the windows back"),
        ("quick-settings", "Quick settings"),
        ("notifications", "Notifications"),
        ("clipboard", "Clipboard history"),
        ("emoji", "Emoji"),
        ("displays", "Displays"),
        ("wallpaper", "Change the wallpaper"),
        ("power-menu", "Power menu"),
        ("power-button", "Power button"),
        ("lock", "Lock the screen"),
        ("shortcuts", "This list"),
    ]),
    ("Windows", &[
        ("next-window", "Next window"),
        ("next-program-window", "Next window of the same program"),
        ("close", "Close"),
        ("force-close", "Pick a window and force it to close"),
        ("maximise", "Maximise, or back"),
        ("minimise", "Minimise"),
        ("lower", "Smaller: from full screen, maximised or half"),
        ("fullscreen", "Full screen"),
        ("snap-left", "Left half"),
        ("snap-right", "Right half"),
        ("snap-layouts", "Snap layouts"),
        ("maximise-vertical", "Full height, or back"),
        ("maximise-horizontal", "Full width, or back"),
        ("window-menu", "Window menu"),
        ("move-window", "Move with the arrow keys"),
        ("resize-window", "Resize with the arrow keys"),
        ("keep-above", "Keep above the others"),
        ("keep-below", "Keep below the others"),
        ("all-desktops", "Show on every desktop"),
        ("screen-left", "To the screen on the left"),
        ("screen-right", "To the screen on the right"),
    ]),
    ("Desktops", &[
        ("desktop-*", "Go to desktop N"),
        ("desktop-left", "Desktop before"),
        ("desktop-right", "Desktop after"),
        ("last-desktop", "Desktop shown before"),
        ("to-desktop-*", "Send the window to desktop N"),
        ("carry-left", "Take the window to the desktop before"),
        ("carry-right", "Take the window to the desktop after"),
    ]),
    ("Screenshots", &[
        ("screenshot", "The whole screen"),
        ("screenshot-area", "A part of the screen"),
        ("screenshot-window", "The window in use"),
        ("pick-colour", "Copy a colour from the screen"),
    ]),
    ("Seeing and typing", &[
        ("magnify-in", "Magnifier: larger"),
        ("magnify-out", "Magnifier: smaller"),
        ("magnify-reset", "Magnifier: off"),
        ("colour-filter", "Next colour filter"),
        ("night-light", "Night light"),
        ("on-screen-keyboard", "On-screen keyboard"),
        ("accessibility", "Accessibility"),
        ("next-layout", "Next keyboard layout"),
    ]),
    ("Sound and light", &[
        ("volume-up", "Volume up"),
        ("volume-down", "Volume down"),
        ("volume-mute", "Sound off or on"),
        ("mic-mute", "Microphone off or on"),
        ("media-play-pause", "Play or pause"),
        ("media-pause", "Pause"),
        ("media-next", "Next track"),
        ("media-previous", "Previous track"),
        ("media-stop", "Stop"),
        ("brightness-up", "Brighter screen"),
        ("brightness-down", "Darker screen"),
        ("keyboard-light-up", "Brighter keyboard"),
        ("keyboard-light-down", "Darker keyboard"),
        ("keyboard-light-toggle", "Keyboard light off or on"),
        ("touchpad-toggle", "Touchpad off or on"),
        ("touchpad-on", "Touchpad on"),
        ("touchpad-off", "Touchpad off"),
        ("touchscreen-toggle", "Touch screen off or on"),
        ("rotation-lock", "Keep the screen as it is turned, or let it turn"),
    ]),
];

/// The ones that are not settings, at the end of their groups.
const FIXED: [(&str, &str, &str); 6] = [
    ("Desktop", "Start menu", "Super alone"),
    ("Windows", "Move a window from anywhere on it", "Super+drag"),
    ("Windows", "Resize a window from its nearest corner", "Super+right drag"),
    ("Seeing and typing", "Take the keys back from a program that has them all", "Super+Escape"),
    ("Session", "Another console", "Ctrl+Alt+F1 to F12"),
    ("Session", "End the session at once", "Ctrl+Alt+Backspace"),
];

/// The highest number of an action with a number in its name.
const MOST_NUMBER: u8 = 9;

/// A key's name as it stands on a keyboard, from the name xkb has for it.
pub fn key_text(name: &str) -> String {
    let known = match name {
        "Return" => "Enter",
        "BackSpace" => "Backspace",
        "Escape" => "Esc",
        "Prior" => "Page Up",
        "Next" => "Page Down",
        "Print" => "Print Screen",
        "space" => "Space",
        "grave" => "`",
        "minus" => "-",
        "equal" => "=",
        "plus" => "Plus",
        "period" => ".",
        "comma" => ",",
        "slash" => "/",
        "backslash" => "\\",
        "semicolon" => ";",
        "apostrophe" => "'",
        "bracketleft" => "[",
        "bracketright" => "]",
        "KP_Add" => "Plus (number pad)",
        "KP_Subtract" => "Minus (number pad)",
        "XF86AudioRaiseVolume" => "Volume up key",
        "XF86AudioLowerVolume" => "Volume down key",
        "XF86AudioMute" => "Mute key",
        "XF86AudioMicMute" => "Microphone key",
        "XF86MonBrightnessUp" | "XF86KbdBrightnessUp" => "Brighter key",
        "XF86MonBrightnessDown" | "XF86KbdBrightnessDown" => "Darker key",
        "XF86KbdLightOnOff" => "Keyboard light key",
        "XF86AudioPlay" => "Play key",
        "XF86AudioPause" => "Pause key",
        "XF86AudioNext" => "Next key",
        "XF86AudioPrev" => "Previous key",
        "XF86AudioStop" => "Stop key",
        "XF86TouchpadToggle" | "XF86TouchpadOn" | "XF86TouchpadOff" => "Touchpad key",
        "" => "?",
        _ => {
            if let Some(rest) = name.strip_prefix("XF86") {
                return format!("{rest} key");
            }
            if name.chars().count() == 1 {
                return name.to_uppercase();
            }
            name
        }
    };
    known.to_owned()
}

/// The keys of an action, by its name in the settings, the person's own first.
fn keys_of(name: &str, shortcuts: &[(Chord, Action)]) -> Vec<String> {
    let Some(action) = Action::named(name) else { return Vec::new() };
    let mut keys: Vec<String> = Vec::new();
    for (chord, _) in shortcuts.iter().filter(|(_, a)| *a == action) {
        let text = chord.text();
        if !keys.contains(&text) {
            keys.push(text);
        }
    }
    keys.truncate(MOST_KEYS);
    keys
}

/// The rows of a family such as `desktop-*`: one for all of it when its keys differ only by the number at their end
/// ("Super+1 to 4"), else one for each.
fn family(prefix: &str, words: &str, shortcuts: &[(Chord, Action)]) -> Vec<(String, Vec<String>)> {
    let members: Vec<(u8, Vec<String>)> =
        (1..=MOST_NUMBER).map(|n| (n, keys_of(&format!("{prefix}{n}"), shortcuts))).filter(|(_, keys)| !keys.is_empty()).collect();
    let stem = members.first().and_then(|(n, keys)| keys[0].strip_suffix(&n.to_string()).map(str::to_owned));
    if let (Some(stem), [(first, _), .., (last, _)]) = (stem, members.as_slice()) {
        let regular = members.iter().zip(*first..).all(|((n, keys), expected)| *n == expected && keys.len() == 1 && keys[0] == format!("{stem}{n}"));
        if regular {
            return vec![(words.replace('N', &format!("{first} to {last}")), vec![format!("{stem}{first} to {last}")])];
        }
    }
    members.into_iter().map(|(n, keys)| (words.replace('N', &n.to_string()), keys)).collect()
}

/// The file's text for the shortcuts in use. An action without keys is not listed.
pub fn text(shortcuts: &[(Chord, Action)]) -> String {
    let mut out = String::new();
    let mut row = |group: &str, words: &str, keys: &[String]| {
        if !keys.is_empty() {
            out.push_str(&format!("{group}\t{words}\t{}\n", keys.join("\t")));
        }
    };
    for (group, entries) in SHEET {
        for (name, words) in *entries {
            match name.strip_suffix('*') {
                Some(prefix) => family(prefix, words, shortcuts).iter().for_each(|(words, keys)| row(group, words, keys)),
                None => row(group, words, &keys_of(name, shortcuts)),
            }
        }
        for (_, words, keys) in FIXED.iter().filter(|(g, ..)| g == group) {
            row(group, words, &[(*keys).to_owned()]);
        }
    }
    for (group, words, keys) in FIXED.iter().filter(|(g, ..)| !SHEET.iter().any(|(name, _)| name == g)) {
        row(group, words, &[(*keys).to_owned()]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn sheet(settings: &str) -> Vec<Vec<String>> {
        let config = Config::from_text(settings).unwrap();
        text(&config.shortcuts).lines().map(|l| l.split('\t').map(str::to_owned).collect()).collect()
    }

    fn keys(rows: &[Vec<String>], words: &str) -> Vec<String> {
        rows.iter().find(|r| r[1] == words).map(|r| r[2..].to_vec()).unwrap_or_default()
    }

    #[test]
    fn every_usual_shortcut_is_on_the_sheet() {
        let names: Vec<String> = SHEET
            .iter()
            .flat_map(|(_, entries)| *entries)
            .flat_map(|(name, _)| match name.strip_suffix('*') {
                Some(prefix) => (1..=MOST_NUMBER).map(|n| format!("{prefix}{n}")).collect(),
                None => vec![(*name).to_owned()],
            })
            .collect();
        for (chord, action) in &Config::default().shortcuts {
            let listed = names.iter().any(|n| Action::named(n) == Some(*action));
            assert!(listed, "{action:?} ({}) has no line in shortcut_sheet.rs", chord.text());
        }
    }

    #[test]
    fn keys_are_written_as_they_stand_on_the_keyboard() {
        let rows = sheet("");
        assert_eq!(keys(&rows, "Terminal"), ["Super+Enter"]);
        assert_eq!(keys(&rows, "Close"), ["Alt+F4", "Super+Q"]);
        assert_eq!(keys(&rows, "This list"), ["Super+/", "Super+F1"]);
        assert_eq!(keys(&rows, "To the screen on the left"), ["Super+Shift+Left"]);
        assert_eq!(keys(&rows, "Volume up"), ["Volume up key"]);
        assert_eq!(keys(&rows, "Emoji"), ["Super+."]);
        assert_eq!(keys(&rows, "Start menu"), ["Super alone"]);
        assert!(keys(&rows, "Magnifier: larger").len() <= MOST_KEYS);
    }

    #[test]
    fn numbered_ones_are_one_line_unless_one_was_moved() {
        let rows = sheet("");
        assert_eq!(keys(&rows, "Go to desktop 1 to 4"), ["Super+1 to 4"]);
        assert_eq!(keys(&rows, "Program 1 to 9 of the taskbar"), ["Super+Alt+1 to 9"]);
        let moved = sheet("[shortcuts]\ndesktop-2 = \"Super+F2\"\n");
        assert_eq!(keys(&moved, "Go to desktop 1"), ["Super+1"]);
        assert_eq!(keys(&moved, "Go to desktop 2"), ["Super+F2"]);
    }

    #[test]
    fn the_persons_own_keys_are_shown_and_an_action_without_keys_is_not() {
        let rows = sheet("[shortcuts]\nterminal = \"Super+T\"\nclose = []\nwallpaper = \"Super+Alt+W\"\n");
        assert_eq!(keys(&rows, "Terminal"), ["Super+T"]);
        assert!(keys(&rows, "Close").is_empty());
        assert_eq!(keys(&rows, "Change the wallpaper"), ["Super+Alt+W"]);
        assert!(keys(&rows, "Touch screen off or on").is_empty(), "no usual keys");
    }

    #[test]
    fn other_key_names_are_made_readable() {
        assert_eq!([key_text("a"), key_text("F5"), key_text("XF86Calculator"), key_text("Left")], ["A", "F5", "Calculator key", "Left"]);
    }
}
