//! The system tray's rules: which icons are on the bar and which behind the arrow, what a program may send as an
//! icon, where a registered item is, and the caps on its text and its menu. Everything a program sends is text and bytes
//! of its own choosing. Pure logic, no display and no bus.

/// Icons on the bar when the preset sets no number, and the most it can set.
pub const DEFAULT_ON_BAR: usize = 4;
pub const MOST_ON_BAR: usize = 32;
/// Most items shown, and most that one bus connection may register.
pub const MOST_ITEMS: usize = 32;
pub const MOST_PER_OWNER: usize = 4;
/// The largest side of an icon sent as pixels, or read from a program's own icon folder.
pub const MOST_SIDE: i32 = 256;
/// The largest icon file read.
pub const MOST_ICON_FILE: u64 = 512 * 1024;
/// The longest name, title or menu label shown.
pub const MOST_TEXT: usize = 128;
/// The most menu entries, in all, and the most levels of submenus.
pub const MOST_MENU_ITEMS: usize = 128;
pub const MOST_MENU_DEPTH: usize = 4;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Status {
    Passive,
    #[default]
    Active,
    Attention,
}

impl Status {
    /// The item's `Status`. A word that is not one of the three is taken as active.
    pub fn from_word(word: &str) -> Self {
        match word {
            "Passive" => Self::Passive,
            "NeedsAttention" => Self::Attention,
            _ => Self::Active,
        }
    }
}

/// Most items kept whose program has not answered yet: they are not shown.
pub const MOST_UNANSWERED: usize = 32;

/// What happens to a new registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admit {
    No,
    Yes,
    /// Taken, and the item at this place (the oldest that never answered) goes for it.
    Instead(usize),
}

/// Whether a new item is taken. `kept` are the items there are, oldest first: the connection that registered each and
/// whether its program has answered. The limit of one program is charged to the connection that registers (`caller`),
/// not to the owner of the name it gives, and programs that never answer cannot shut out the ones that come after.
pub fn admit(kept: &[(&str, bool)], caller: &str) -> Admit {
    let own = kept.iter().filter(|(by, _)| *by == caller).count();
    let shown = kept.iter().filter(|(_, answered)| *answered).count();
    if own >= MOST_PER_OWNER || shown >= MOST_ITEMS {
        Admit::No
    } else if kept.len() - shown >= MOST_UNANSWERED {
        kept.iter().position(|(_, answered)| !answered).map_or(Admit::No, Admit::Instead)
    } else {
        Admit::Yes
    }
}

/// The space between icons when the preset sets none, and the most it can set.
pub const DEFAULT_SPACING: i32 = 2;
pub const MOST_SPACING: u16 = 32;

/// Whether the person has hidden an item: one of `hidden` is the program's name for itself, its title or the first line
/// of its tip. Capitals and spaces at the ends make no difference.
pub fn is_hidden(hidden: &[String], names: [&str; 3]) -> bool {
    hidden.iter().map(|h| h.trim().to_lowercase()).filter(|h| !h.is_empty()).any(|h| {
        names.iter().any(|name| name.lines().next().is_some_and(|line| line.trim().to_lowercase() == h))
    })
}

/// Splits the items into those on the bar and those behind the arrow, each list in the items' own order. One that needs
/// attention is on the bar, whatever the number; active ones fill what is left of it; passive ones are behind the arrow.
pub fn split(statuses: &[Status], on_bar: usize) -> (Vec<usize>, Vec<usize>) {
    let urgent = statuses.iter().filter(|s| **s == Status::Attention).count();
    let mut room = on_bar.min(MOST_ON_BAR).saturating_sub(urgent);
    let (mut bar, mut behind) = (Vec::new(), Vec::new());
    for (i, status) in statuses.iter().enumerate() {
        match status {
            Status::Attention => bar.push(i),
            Status::Active if room > 0 => {
                room -= 1;
                bar.push(i);
            }
            _ => behind.push(i),
        }
    }
    (bar, behind)
}

/// Whether pixels sent as an icon are what they say: sides of 1 to `MOST_SIDE` and four bytes for each pixel.
pub fn valid_pixmap(width: i32, height: i32, bytes: usize) -> bool {
    let side = 1..=MOST_SIDE;
    side.contains(&width) && side.contains(&height) && bytes == width as usize * height as usize * 4
}

/// Which of the sizes to show at `want` pixels: the smallest that is large enough, else the largest.
pub fn best_size(sizes: &[(i32, i32)], want: i32) -> Option<usize> {
    let large = sizes.iter().enumerate().filter(|(_, s)| s.0 >= want).min_by_key(|(_, s)| s.0);
    large.or_else(|| sizes.iter().enumerate().max_by_key(|(_, s)| s.0)).map(|(i, _)| i)
}

/// The protocol's pixels (alpha, red, green, blue) as red, green, blue, alpha.
pub fn argb_to_rgba(argb: &[u8]) -> Vec<u8> {
    argb.as_chunks::<4>().0.iter().flat_map(|p| [p[1], p[2], p[3], p[0]]).collect()
}

/// The sides written at the start of a PNG, when both are within `MOST_SIDE`: a small file can unpack to a huge picture,
/// so this is looked at before the file is decoded.
pub fn png_size(data: &[u8]) -> Option<(i32, i32)> {
    if data.len() < 24 || !data.starts_with(b"\x89PNG\r\n\x1a\n") || &data[12..16] != b"IHDR" {
        return None;
    }
    let side = |at: usize| i32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
    let (width, height) = (side(16), side(20));
    ((1..=MOST_SIDE).contains(&width) && (1..=MOST_SIDE).contains(&height)).then_some((width, height))
}

/// A themed icon's name: never a path, so that a program cannot name a file of its choosing.
pub fn icon_name(name: &str) -> Option<&str> {
    let fine = |c: char| c.is_ascii_alphanumeric() || "._-+".contains(c);
    (!name.is_empty() && name.len() <= MOST_TEXT && !name.starts_with('.') && name.chars().all(fine)).then_some(name)
}

/// The picture file in a program's own icon folder (`IconThemePath`): a PNG of the icon's name, straight in the folder.
/// None for a folder that is not a plain full path, or a name that is not a plain name.
pub fn theme_file(folder: &str, name: &str) -> Option<String> {
    let plain = folder.starts_with('/')
        && folder.len() <= 512
        && !folder.chars().any(char::is_control)
        && !folder.split('/').any(|part| part == "..");
    let name = icon_name(name)?;
    plain.then(|| format!("{}/{name}.png", folder.trim_end_matches('/')))
}

fn bus_name(name: &str) -> bool {
    let fine = |c: char| c.is_ascii_alphanumeric() || "._-:".contains(c);
    name.len() <= 255 && name.contains('.') && !name.starts_with('.') && name.chars().all(fine)
}

fn object_path(path: &str) -> bool {
    path.len() <= 256
        && path.starts_with('/')
        && (path == "/" || !path.ends_with('/'))
        && !path.contains("//")
        && path.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '/')
}

/// Where a registered item is: its bus name and object path. A program registers either a path of its own (libappindicator)
/// or a bus name, whose item is at `/StatusNotifierItem`.
pub fn registration(argument: &str, sender: &str) -> Option<(String, String)> {
    let (name, path) = if argument.starts_with('/') {
        (sender, argument)
    } else {
        (argument, "/StatusNotifierItem")
    };
    (bus_name(name) && object_path(path)).then(|| (name.to_owned(), path.to_owned()))
}

/// Text from a program as it is shown: one line, without control characters, at most `MOST_TEXT` characters.
pub fn plain(text: &str) -> String {
    text.trim().chars().map(|c| if c.is_control() { ' ' } else { c }).take(MOST_TEXT).collect()
}

/// A menu label without its mnemonic marks: `_File` is `File`, and `__` is one underscore.
pub fn menu_label(label: &str) -> String {
    let mut out = String::new();
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '_' {
            out.push(c);
        } else if chars.next_if_eq(&'_').is_some() {
            out.push('_');
        }
    }
    plain(&out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Status::{Active, Attention, Passive};

    #[test]
    fn icons_beyond_the_number_go_behind_the_arrow() {
        assert_eq!(split(&[Active; 6], 4), (vec![0, 1, 2, 3], vec![4, 5]));
        assert_eq!(split(&[Active; 3], 4), (vec![0, 1, 2], vec![]));
        assert_eq!(split(&[Active; 2], 0), (vec![], vec![0, 1]));
    }

    #[test]
    fn attention_is_on_the_bar_and_passive_is_behind_the_arrow() {
        let items = [Passive, Active, Active, Active, Active, Attention];
        assert_eq!(split(&items, 4), (vec![1, 2, 3, 5], vec![0, 4]));
        assert_eq!(split(&[Attention, Attention], 1), (vec![0, 1], vec![]));
        assert_eq!(split(&[Attention], 0), (vec![0], vec![]));
        assert_eq!(Status::from_word("NeedsAttention"), Attention);
        assert_eq!(Status::from_word("Passive"), Passive);
        assert_eq!(Status::from_word("nonsense"), Active);
    }

    #[test]
    fn a_program_that_registers_others_names_uses_up_its_own_share() {
        let kept = [(":1.9", false); MOST_PER_OWNER];
        assert_eq!(admit(&kept, ":1.9"), Admit::No);
        assert_eq!(admit(&kept, ":1.2"), Admit::Yes);
    }

    #[test]
    fn items_that_never_answer_do_not_shut_out_new_ones() {
        let callers: Vec<String> = (0..MOST_UNANSWERED).map(|i| format!(":1.{}", i / MOST_PER_OWNER)).collect();
        let mut kept: Vec<(&str, bool)> = callers.iter().map(|c| (c.as_str(), false)).collect();
        assert_eq!(admit(&kept, ":2.1"), Admit::Instead(0), "the oldest gives way");
        kept.insert(0, (":3.1", true));
        assert_eq!(admit(&kept, ":2.1"), Admit::Instead(1), "never one that is shown");
        let full: Vec<(&str, bool)> = callers.iter().map(|c| (c.as_str(), true)).collect();
        assert_eq!(full.len(), MOST_ITEMS);
        assert_eq!(admit(&full, ":2.1"), Admit::No);
    }

    #[test]
    fn pixels_are_checked_against_their_size() {
        assert!(valid_pixmap(22, 22, 22 * 22 * 4));
        assert!(!valid_pixmap(22, 22, 22 * 22 * 4 - 1));
        assert!(!valid_pixmap(0, 22, 0));
        assert!(!valid_pixmap(-4, -4, 64));
        assert!(!valid_pixmap(257, 1, 257 * 4));
        assert!(!valid_pixmap(i32::MAX, i32::MAX, 0));
        assert_eq!(argb_to_rgba(&[1, 2, 3, 4, 9]), vec![2, 3, 4, 1]);
        assert_eq!(best_size(&[(16, 16), (64, 64), (22, 22)], 20), Some(2));
        assert_eq!(best_size(&[(16, 16), (18, 18)], 20), Some(1));
        assert_eq!(best_size(&[], 20), None);
    }

    #[test]
    fn a_png_is_measured_before_it_is_decoded() {
        let png = |w: i32, h: i32| {
            let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
            data.extend(w.to_be_bytes());
            data.extend(h.to_be_bytes());
            data
        };
        assert_eq!(png_size(&png(22, 24)), Some((22, 24)));
        assert_eq!(png_size(&png(30000, 30000)), None);
        assert_eq!(png_size(b"<svg/>"), None);
    }

    #[test]
    fn a_name_or_folder_from_a_program_cannot_leave_its_place() {
        assert_eq!(icon_name("nm-signal-50.symbolic"), Some("nm-signal-50.symbolic"));
        assert_eq!(icon_name("/etc/passwd"), None);
        assert_eq!(icon_name("..hidden"), None);
        assert_eq!(theme_file("/tmp/icons/", "a").as_deref(), Some("/tmp/icons/a.png"));
        assert_eq!(theme_file("/tmp/../etc", "a"), None);
        assert_eq!(theme_file("icons", "a"), None);
        assert_eq!(theme_file("/tmp", "a/b"), None);
    }

    #[test]
    fn an_item_is_a_path_of_the_sender_or_a_bus_name() {
        let at = |name: &str, path: &str| Some((name.to_owned(), path.to_owned()));
        assert_eq!(registration("/org/ayatana/x", ":1.5"), at(":1.5", "/org/ayatana/x"));
        assert_eq!(registration(":1.9", ":1.5"), at(":1.9", "/StatusNotifierItem"));
        assert_eq!(registration("org.kde.StatusNotifierItem-4-1", ":1.5"), at("org.kde.StatusNotifierItem-4-1", "/StatusNotifierItem"));
        assert_eq!(registration("", ":1.5"), None);
        assert_eq!(registration("/a//b", ":1.5"), None);
        assert_eq!(registration("no spaces.allowed here", ":1.5"), None);
    }

    #[test]
    fn labels_are_one_bounded_line_without_mnemonics() {
        assert_eq!(menu_label("_Quit"), "Quit");
        assert_eq!(menu_label("a__b\nc"), "a_b c");
        assert_eq!(plain(&"x".repeat(500)).len(), MOST_TEXT);
    }

    #[test]
    fn an_item_is_hidden_by_any_of_its_names() {
        let hidden = vec![" Discord ".to_owned(), "network".to_owned(), String::new()];
        assert!(is_hidden(&hidden, ["discord", "", ""]));
        assert!(is_hidden(&hidden, ["nm-applet", "Network", ""]));
        assert!(is_hidden(&hidden, ["x", "", "Network\nConnected"]));
        assert!(!is_hidden(&hidden, ["discord-canary", "", ""]));
        assert!(!is_hidden(&[String::new()], ["", "", ""]));
    }
}
