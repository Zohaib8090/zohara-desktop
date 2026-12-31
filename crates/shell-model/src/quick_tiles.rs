//! The tiles of the quick settings panel: which are shown and in which order. Plain data, no GTK: the shell keeps the
//! choice in a state file (`shell_services::tiles`). The default layout keeps the panel as it was before tiles could
//! be chosen, so the new tiles start hidden.

/// Most lines a state file is read for.
pub const MAX_LINES: usize = 64;

/// One tile of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tile {
    Wifi,
    Bluetooth,
    Power,
    Quiet,
    Airplane,
    NightLight,
    /// The hotspot this computer makes, on a page of its own.
    Hotspot,
    StayAwake,
    BatterySaver,
    TextSize,
    /// The on-screen keyboard shown or hidden.
    Keyboard,
    /// The accessibility page: the keys, the pointer, the magnifier, the colour filter, animations and the text size.
    Access,
    /// Tablet mode on or off. It draws nothing on a computer with no touchscreen.
    Tablet,
    /// The screen keeps its turn while the laptop is turned. It draws nothing with no sensor for the turn.
    RotationLock,
    /// The touch screen on or off for this session. It draws nothing on a computer with no touch screen.
    Touchscreen,
    /// Opens the colour picker.
    ColourPicker,
}

/// Every tile, in the default order.
pub const ALL: [Tile; 16] = [
    Tile::Wifi,
    Tile::Bluetooth,
    Tile::Power,
    Tile::Quiet,
    Tile::Airplane,
    Tile::NightLight,
    Tile::Hotspot,
    Tile::StayAwake,
    Tile::BatterySaver,
    Tile::TextSize,
    Tile::Keyboard,
    Tile::Access,
    Tile::Tablet,
    Tile::RotationLock,
    Tile::Touchscreen,
    Tile::ColourPicker,
];

/// Tiles that are hidden until the person shows them in the Edit page. The accessibility tile also shows by itself while
/// one of the options that help is on (see `with_shown`).
const HIDDEN_AT_START: [Tile; 7] =
    [Tile::StayAwake, Tile::BatterySaver, Tile::TextSize, Tile::Keyboard, Tile::Access, Tile::Touchscreen, Tile::ColourPicker];

impl Tile {
    /// The word a state file names the tile by.
    pub fn id(self) -> &'static str {
        match self {
            Tile::Wifi => "wifi",
            Tile::Bluetooth => "bluetooth",
            Tile::Power => "power",
            Tile::Quiet => "quiet",
            Tile::Airplane => "airplane",
            Tile::NightLight => "night-light",
            Tile::Hotspot => "hotspot",
            Tile::StayAwake => "stay-awake",
            Tile::BatterySaver => "battery-saver",
            Tile::TextSize => "text-size",
            Tile::Keyboard => "keyboard",
            Tile::Access => "accessibility",
            Tile::Tablet => "tablet",
            Tile::RotationLock => "rotation-lock",
            Tile::Touchscreen => "touchscreen",
            Tile::ColourPicker => "colour-picker",
        }
    }

    /// The tile a word names; any other word names none.
    pub fn from_id(word: &str) -> Option<Tile> {
        ALL.into_iter().find(|tile| tile.id() == word)
    }

    /// Whether the tile is shown when the person has not chosen.
    pub fn shown_at_start(self) -> bool {
        !HIDDEN_AT_START.contains(&self)
    }
}

/// A tile in the panel's list, and whether it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub tile: Tile,
    pub shown: bool,
}

/// Every tile in its default place, shown or not as the default says.
pub fn default_layout() -> Vec<Entry> {
    ALL.into_iter()
        .map(|tile| Entry {
            tile,
            shown: tile.shown_at_start(),
        })
        .collect()
}

/// Reads a state file. One line a tile, in the order wanted; a `-` before the name hides it. Unknown, repeated and
/// extra lines are skipped, and a tile the file does not name comes after the others in its default place. A file
/// with no tile in it gives the default layout.
pub fn parse(text: &str) -> Vec<Entry> {
    let mut list: Vec<Entry> = Vec::new();
    for line in text.lines().take(MAX_LINES) {
        let line = line.trim();
        let (shown, word) = match line.strip_prefix('-') {
            Some(rest) => (false, rest),
            None => (true, line),
        };
        let Some(tile) = Tile::from_id(word) else {
            continue;
        };
        if list.iter().all(|entry| entry.tile != tile) {
            list.push(Entry { tile, shown });
        }
    }
    if list.is_empty() {
        return default_layout();
    }
    for entry in default_layout() {
        if list.iter().all(|kept| kept.tile != entry.tile) {
            list.push(entry);
        }
    }
    list
}

/// The text a state file is written with: `parse` reads it back to the same list.
pub fn to_text(list: &[Entry]) -> String {
    list.iter()
        .map(|entry| {
            if entry.shown {
                format!("{}\n", entry.tile.id())
            } else {
                format!("-{}\n", entry.tile.id())
            }
        })
        .collect()
}

/// The tiles shown, in their order.
pub fn shown(list: &[Entry]) -> Vec<Tile> {
    list.iter().filter(|e| e.shown).map(|e| e.tile).collect()
}

/// Tiles in one row of the panel.
const ROW: usize = 4;

/// The list with `tile` shown, as the panel draws it when the tile must show by itself. The Edit page keeps the list
/// the person chose.
pub fn with_shown(list: &[Entry], tile: Tile) -> Vec<Entry> {
    list.iter().map(|e| if e.tile == tile { Entry { shown: true, ..*e } } else { *e }).collect()
}

/// The shown tiles in their rows. A row is made by the place in the list, not by what can be drawn now: a tile with
/// nothing to show leaves its row short, and the tiles of the next row do not move up into it.
pub fn rows(list: &[Entry]) -> Vec<Vec<Tile>> {
    shown(list).chunks(ROW).map(<[Tile]>::to_vec).collect()
}

/// The place of the tile a word names in the list.
pub fn position(list: &[Entry], word: &str) -> Option<usize> {
    list.iter().position(|entry| entry.tile.id() == word)
}

/// The list with the entry at `from` put at `to` (both positions in the list; `to` is clamped to its end).
pub fn moved(list: &[Entry], from: usize, to: usize) -> Vec<Entry> {
    let mut next = list.to_vec();
    if from >= next.len() {
        return next;
    }
    let entry = next.remove(from);
    next.insert(to.min(next.len()), entry);
    next
}

/// The list with the entry at `index` shown or hidden.
pub fn toggled(list: &[Entry], index: usize) -> Vec<Entry> {
    let mut next = list.to_vec();
    if let Some(entry) = next.get_mut(index) {
        entry.shown = !entry.shown;
    }
    next
}

/// The text size the tile steps to: 100, 125, 150, 200 percent, then 100 again. Any other size steps to the next
/// one up, and past 200 it starts again at 100.
pub fn next_text_size(percent: f64) -> f64 {
    const STEPS: [f64; 4] = [100.0, 125.0, 150.0, 200.0];
    STEPS
        .into_iter()
        .find(|step| *step > percent + 0.5)
        .unwrap_or(STEPS[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[Entry]) -> Vec<&'static str> {
        list.iter().map(|e| e.tile.id()).collect()
    }

    #[test]
    fn the_default_panel_is_the_one_there_was() {
        let list = default_layout();
        assert_eq!(
            shown(&list),
            vec![
                Tile::Wifi,
                Tile::Bluetooth,
                Tile::Power,
                Tile::Quiet,
                Tile::Airplane,
                Tile::NightLight,
                Tile::Hotspot,
                // draws nothing without a touchscreen
                Tile::Tablet,
                // draws nothing without a sensor for the turn
                Tile::RotationLock,
            ]
        );
        // the hidden ones: stay awake, battery saver, text size, the keyboard, the accessibility page, the touch screen and the colour picker
        assert_eq!(list.iter().filter(|e| !e.shown).count(), 7);
        assert!(!shown(&list).contains(&Tile::Touchscreen), "hidden until added on the Edit page");
        assert_eq!(Tile::from_id("touchscreen"), Some(Tile::Touchscreen));
    }

    #[test]
    fn the_accessibility_tile_shows_by_itself_only_when_asked_for_here() {
        let list = default_layout();
        assert!(!shown(&list).contains(&Tile::Access));
        let forced = with_shown(&list, Tile::Access);
        assert!(shown(&forced).contains(&Tile::Access));
        assert_eq!(list.len(), forced.len(), "the list keeps every tile");
        assert!(!shown(&list).contains(&Tile::Access), "the list the person chose is not changed");
        assert_eq!(Tile::from_id("accessibility"), Some(Tile::Access));
    }

    #[test]
    fn the_default_rows_keep_their_first_places() {
        // the second row starts where it did also where Bluetooth is missing: VM tests click these places
        assert_eq!(
            rows(&default_layout()),
            vec![
                vec![Tile::Wifi, Tile::Bluetooth, Tile::Power, Tile::Quiet],
                vec![Tile::Airplane, Tile::NightLight, Tile::Hotspot, Tile::Tablet],
                vec![Tile::RotationLock],
            ]
        );
        assert_eq!(Tile::from_id("rotation-lock"), Some(Tile::RotationLock));
        assert!(rows(&[]).is_empty());
    }

    #[test]
    fn a_state_file_is_read_back_as_it_was_written() {
        let mut list = default_layout();
        list = moved(&list, 5, 0);
        list = toggled(&list, 1);
        let text = to_text(&list);
        assert_eq!(parse(&text), list);
    }

    #[test]
    fn a_bad_file_gives_the_default_layout() {
        assert_eq!(parse(""), default_layout());
        assert_eq!(parse("\u{0}\u{1}junk\n;;;\n"), default_layout());
        assert_eq!(parse("-\n--\n   \nnot-a-tile\n"), default_layout());
    }

    #[test]
    fn unknown_and_repeated_lines_are_skipped() {
        let list = parse("quiet\nquiet\nbogus\n-wifi\n");
        assert_eq!(list[0], Entry { tile: Tile::Quiet, shown: true });
        assert_eq!(list[1], Entry { tile: Tile::Wifi, shown: false });
        assert_eq!(list.len(), ALL.len());
        assert_eq!(list.iter().filter(|e| e.tile == Tile::Quiet).count(), 1);
    }

    #[test]
    fn a_tile_the_file_leaves_out_comes_in_its_default_place() {
        let list = parse("text-size\n");
        assert_eq!(list[0].tile, Tile::TextSize);
        assert!(list[0].shown);
        assert_eq!(list.len(), ALL.len());
        assert!(!list.iter().find(|e| e.tile == Tile::StayAwake).unwrap().shown);
    }

    #[test]
    fn very_long_files_are_read_only_to_their_limit() {
        // a hide line after the limit is not read: bluetooth stays at its default, shown
        let text = "wifi\n".repeat(MAX_LINES) + "-bluetooth\n";
        let list = parse(&text);
        assert_eq!(list.len(), ALL.len());
        assert_eq!(ids(&list)[0], "wifi");
        assert!(list.iter().find(|e| e.tile == Tile::Bluetooth).unwrap().shown);
    }

    #[test]
    fn a_tile_moves_up_and_down_and_stays_in_the_list() {
        let list = default_layout();
        let up = moved(&list, 1, 0);
        assert_eq!(up[0].tile, Tile::Bluetooth);
        assert_eq!(up[1].tile, Tile::Wifi);
        let down = moved(&list, 0, 99);
        assert_eq!(down.last().unwrap().tile, Tile::Wifi);
        assert_eq!(down.len(), list.len());
        assert_eq!(moved(&list, 50, 0), list);
    }

    #[test]
    fn a_tile_is_found_by_its_word() {
        let list = default_layout();
        assert_eq!(position(&list, "bluetooth"), Some(1));
        assert_eq!(position(&list, "stay-awake"), Some(7));
        assert_eq!(position(&list, "nothing"), None);
        assert_eq!(position(&list, ""), None);
    }

    #[test]
    fn a_tile_is_shown_or_hidden_by_its_place() {
        let list = toggled(&default_layout(), 0);
        assert!(!list[0].shown);
        assert!(!shown(&list).contains(&Tile::Wifi));
        assert_eq!(toggled(&list, 40), list);
    }

    #[test]
    fn text_size_steps_through_the_four_sizes() {
        assert_eq!(next_text_size(100.0), 125.0);
        assert_eq!(next_text_size(125.0), 150.0);
        assert_eq!(next_text_size(150.0), 200.0);
        assert_eq!(next_text_size(200.0), 100.0);
        assert_eq!(next_text_size(90.0), 100.0);
        assert_eq!(next_text_size(140.0), 150.0);
        assert_eq!(next_text_size(199.9), 100.0);
    }
}
