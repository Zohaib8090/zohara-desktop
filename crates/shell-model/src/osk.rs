//! The on-screen keyboard's keys and what a press sends. Pure logic: no GTK, no Wayland, no xkb.
//!
//! The keys are places on a US keyboard (evdev codes). The labels come from the layout in use (the shell reads them
//! with xkb), and the program in use turns the codes into text with the compositor's keymap. A press sends the real keys:
//! Shift, Ctrl, Alt and Super are pressed just before the key they change and let go just after it, so a program never
//! has one held between two taps (nothing sticks when the focus moves or the keyboard goes). Shift, Ctrl, Alt and Super
//! "hold" for the next key; a second tap of Shift locks it, a second tap of the others lets it go.

use std::time::Duration;

/// evdev codes of the keys the keyboard sends by themselves.
pub mod code {
    pub const ESC: u32 = 1;
    pub const BACKSPACE: u32 = 14;
    pub const TAB: u32 = 15;
    pub const ENTER: u32 = 28;
    pub const LCTRL: u32 = 29;
    pub const LSHIFT: u32 = 42;
    pub const LALT: u32 = 56;
    pub const SPACE: u32 = 57;
    pub const UP: u32 = 103;
    pub const LEFT: u32 = 105;
    /// The right Alt key, which is AltGr where the layout has a third level.
    pub const RALT: u32 = 100;
    pub const RIGHT: u32 = 106;
    pub const DOWN: u32 = 108;
    pub const LSUPER: u32 = 125;
}

/// A key held down this long starts to repeat; then it repeats this often while held.
pub const REPEAT_DELAY: Duration = Duration::from_millis(500);
pub const REPEAT_EVERY: Duration = Duration::from_millis(60);

/// The width of a standard key, in grid columns.
pub const UNIT: u32 = 4;
/// The rows of a page.
pub const ROW_COUNT: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// Letters and the shift key.
    Letters,
    /// Numbers and signs.
    Symbols,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modifier {
    Shift,
    Ctrl,
    Alt,
    Super,
    /// The layout's third level: only on a keyboard whose layout has one.
    AltGr,
}

impl Modifier {
    /// The evdev code of the key itself (the left one).
    pub fn code(self) -> u32 {
        match self {
            Self::Shift => code::LSHIFT,
            Self::Ctrl => code::LCTRL,
            Self::Alt => code::LALT,
            Self::Super => code::LSUPER,
            Self::AltGr => code::RALT,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A key that types what its place types in the layout in use.
    Char(u32),
    /// Backspace, Enter, Tab, Escape, Space and the arrows: sent as the key itself.
    Special(u32),
    Modifier(Modifier),
    /// Switches the page of keys.
    Page(Page),
    /// Takes the next keyboard layout (as Super+Space does).
    Layout,
    /// Hides the keyboard.
    Hide,
    /// Takes the next shape of the keyboard (wide, floating, split: `osk_shape`).
    Shape,
    /// Takes room in a row and does nothing.
    Gap,
}

/// A key and how many units of width it takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub key: Key,
    pub width: u32,
}

const fn key(key: Key, width: u32) -> Cell {
    Cell { key, width }
}

const fn ch(code: u32) -> Cell {
    key(Key::Char(code), UNIT)
}

const fn gap(width: u32) -> Cell {
    key(Key::Gap, width)
}

/// The rows of a page, top to bottom: three rows that type, a row of modifiers and arrows, and the bottom row. The
/// letters page has the keys right of the letters too: many layouts have letters there (German, Urdu).
pub fn rows(page: Page) -> Vec<Vec<Cell>> {
    rows_with(page, false)
}

/// The same, with the AltGr key when the layout has a third level.
pub fn rows_with(page: Page, altgr: bool) -> Vec<Vec<Cell>> {
    let chars = |codes: &[u32]| codes.iter().map(|&c| ch(c)).collect::<Vec<_>>();
    let shifted = |codes: &[u32]| {
        let mut row = vec![key(Key::Modifier(Modifier::Shift), UNIT + UNIT / 2)];
        row.extend(chars(codes));
        row.push(key(Key::Special(code::BACKSPACE), UNIT + UNIT / 2));
        row
    };
    let mut rows = match page {
        Page::Letters => {
            let mut home = vec![gap(UNIT / 2)];
            home.extend(chars(&[30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40]));
            vec![chars(&[16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27]), home, shifted(&[44, 45, 46, 47, 48, 49, 50, 51, 52])]
        }
        Page::Symbols => vec![chars(&[2, 3, 4, 5, 6, 7, 8, 9, 10, 11]), chars(&[12, 13, 26, 27, 39, 40, 41, 43, 86]), shifted(&[51, 52, 53])],
    };
    rows.push(modifier_row(altgr));
    rows.push(bottom_row(page));
    rows
}

fn modifier_row(altgr: bool) -> Vec<Cell> {
    if altgr {
        // one key more: the others give up a little room, so that the grid stays as wide
        let modifier = |m| key(Key::Modifier(m), UNIT + 1);
        let mut row = vec![key(Key::Special(code::ESC), UNIT + 1), key(Key::Special(code::TAB), UNIT + 1)];
        row.extend([Modifier::Ctrl, Modifier::Alt, Modifier::Super, Modifier::AltGr].map(modifier));
        row.extend([code::LEFT, code::UP, code::DOWN, code::RIGHT].map(|c| key(Key::Special(c), UNIT)));
        return row;
    }
    vec![
        key(Key::Special(code::ESC), UNIT + UNIT / 2),
        key(Key::Special(code::TAB), UNIT + UNIT / 2),
        key(Key::Modifier(Modifier::Ctrl), UNIT + UNIT / 2),
        key(Key::Modifier(Modifier::Alt), UNIT + 1),
        key(Key::Modifier(Modifier::Super), UNIT + 1),
        key(Key::Special(code::LEFT), UNIT + 1),
        key(Key::Special(code::UP), UNIT + 1),
        key(Key::Special(code::DOWN), UNIT + 1),
        key(Key::Special(code::RIGHT), UNIT + 1),
    ]
}

fn bottom_row(page: Page) -> Vec<Cell> {
    let other = match page {
        Page::Letters => Key::Page(Page::Symbols),
        Page::Symbols => Key::Page(Page::Letters),
    };
    vec![
        key(other, UNIT + UNIT / 2),
        key(Key::Layout, UNIT),
        key(Key::Shape, UNIT),
        key(Key::Special(code::SPACE), UNIT * 5),
        key(Key::Special(code::ENTER), UNIT * 2),
        key(Key::Hide, UNIT + UNIT / 2),
    ]
}

/// The columns a page's grid needs: the width of its widest row.
pub fn columns(page: Page) -> u32 {
    rows(page).iter().map(|row| row.iter().map(|c| c.width).sum::<u32>()).max().unwrap_or(0)
}

/// Where each cell of a row goes on a grid of `columns` units: its first column and how many it takes. Each cell keeps its
/// share of the width, so that every row fills the same width; what rounding leaves is spread along the row.
pub fn place(row: &[Cell], columns: u32) -> Vec<(Key, u32, u32)> {
    let total: u32 = row.iter().map(|c| c.width).sum::<u32>().max(1);
    let mut before = 0;
    let mut start = 0;
    row.iter()
        .map(|cell| {
            before += cell.width;
            let end = (before * columns / total).max(start + 1);
            let placed = (cell.key, start, end - start);
            start = end;
            placed
        })
        .collect()
}

/// Whether a key repeats while it is held.
pub fn repeats(key: Key) -> bool {
    matches!(key, Key::Special(c) if c == code::BACKSPACE || c == code::LEFT || c == code::RIGHT || c == code::UP || c == code::DOWN)
}

/// How many times a held key has repeated after `held` has passed.
pub fn repeats_by(held: Duration) -> u32 {
    match held.checked_sub(REPEAT_DELAY) {
        None => 0,
        Some(after) => 1 + u32::try_from(after.as_millis() / REPEAT_EVERY.as_millis()).unwrap_or(u32::MAX),
    }
}

/// A sticky modifier: off, for the next key, or until a second tap (Shift only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    Off,
    Once,
    Locked,
}

/// One key event sent to the program in use: an evdev code and whether it is pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub code: u32,
    pub down: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pad {
    pub page: Page,
    pub shift: Hold,
    pub ctrl: Hold,
    pub alt: Hold,
    pub sup: Hold,
    pub altgr: Hold,
}

impl Default for Pad {
    fn default() -> Self {
        Self { page: Page::Letters, shift: Hold::Off, ctrl: Hold::Off, alt: Hold::Off, sup: Hold::Off, altgr: Hold::Off }
    }
}

impl Pad {
    fn hold(&mut self, m: Modifier) -> &mut Hold {
        match m {
            Modifier::Shift => &mut self.shift,
            Modifier::Ctrl => &mut self.ctrl,
            Modifier::Alt => &mut self.alt,
            Modifier::Super => &mut self.sup,
            Modifier::AltGr => &mut self.altgr,
        }
    }

    /// Whether the key has a sticky modifier on that is shown as in use.
    pub fn held(&self, m: Modifier) -> Hold {
        match m {
            Modifier::Shift => self.shift,
            Modifier::Ctrl => self.ctrl,
            Modifier::Alt => self.alt,
            Modifier::Super => self.sup,
            Modifier::AltGr => self.altgr,
        }
    }

    /// A key was tapped. Returns the events to send to the program in use: none for a modifier, a page, layout or hide.
    pub fn tap(&mut self, key: Key) -> Vec<Event> {
        match key {
            Key::Page(page) => {
                self.page = page;
                Vec::new()
            }
            Key::Modifier(m) => {
                self.tap_modifier(m);
                Vec::new()
            }
            Key::Char(c) | Key::Special(c) => self.press(c),
            Key::Layout | Key::Hide | Key::Shape | Key::Gap => Vec::new(),
        }
    }

    fn tap_modifier(&mut self, m: Modifier) {
        let slot = self.hold(m);
        *slot = match *slot {
            Hold::Off => Hold::Once,
            Hold::Once if m == Modifier::Shift => Hold::Locked,
            Hold::Once | Hold::Locked => Hold::Off,
        };
    }

    /// A key that types: the modifiers that are on go down, the key is pressed and let go, and they come up again. Those
    /// that were for one key are off afterwards.
    fn press(&mut self, c: u32) -> Vec<Event> {
        let on: Vec<u32> = MODIFIERS.iter().filter(|&&m| self.held(m) != Hold::Off).map(|m| m.code()).collect();
        let mut events: Vec<Event> = on.iter().map(|&code| Event { code, down: true }).collect();
        events.extend([Event { code: c, down: true }, Event { code: c, down: false }]);
        events.extend(on.iter().rev().map(|&code| Event { code, down: false }));
        for m in MODIFIERS {
            let slot = self.hold(m);
            if *slot == Hold::Once {
                *slot = Hold::Off;
            }
        }
        events
    }

    /// Lets AltGr go: the layout in use has no third level.
    pub fn drop_altgr(&mut self) {
        self.altgr = Hold::Off;
    }

    /// Turns every sticky modifier off (the keyboard is hidden). Nothing is held by a program, so nothing is sent.
    pub fn release_all(&mut self) {
        for m in MODIFIERS {
            *self.hold(m) = Hold::Off;
        }
    }
}

const MODIFIERS: [Modifier; 5] = [Modifier::Shift, Modifier::Ctrl, Modifier::Alt, Modifier::Super, Modifier::AltGr];

#[cfg(test)]
mod tests {
    use super::*;

    fn down(code: u32) -> Event {
        Event { code, down: true }
    }

    fn up(code: u32) -> Event {
        Event { code, down: false }
    }

    #[test]
    fn altgr_is_a_key_only_where_there_is_a_third_level_and_goes_with_one_key() {
        for page in [Page::Letters, Page::Symbols] {
            let has = |rows: Vec<Vec<Cell>>| rows.iter().flatten().any(|c| c.key == Key::Modifier(Modifier::AltGr));
            assert!(has(rows_with(page, true)) && !has(rows(page)));
            for row in rows_with(page, true) {
                assert!(row.iter().map(|c| c.width).sum::<u32>() <= columns(page), "{row:?}");
                assert_eq!(place(&row, columns(page)).last().map(|(_, start, span)| start + span), Some(columns(page)));
            }
        }
        let mut pad = Pad::default();
        pad.tap(Key::Modifier(Modifier::AltGr));
        assert_eq!(pad.tap(Key::Char(18)), vec![down(code::RALT), down(18), up(18), up(code::RALT)]);
        assert_eq!(pad.altgr, Hold::Off);
        pad.tap(Key::Modifier(Modifier::AltGr));
        pad.drop_altgr();
        assert_eq!(pad.tap(Key::Char(18)), vec![down(18), up(18)]);
    }

    #[test]
    fn a_letter_is_pressed_and_let_go() {
        let mut pad = Pad::default();
        assert_eq!(pad.tap(Key::Char(30)), vec![down(30), up(30)]);
        assert_eq!(pad.page, Page::Letters);
    }

    #[test]
    fn shift_is_for_one_key_then_locked_by_a_second_tap() {
        let mut pad = Pad::default();
        let shifted = |c| vec![down(code::LSHIFT), down(c), up(c), up(code::LSHIFT)];
        assert!(pad.tap(Key::Modifier(Modifier::Shift)).is_empty(), "nothing is held in the program between taps");
        assert_eq!(pad.tap(Key::Char(30)), shifted(30));
        assert_eq!(pad.shift, Hold::Off);
        pad.tap(Key::Modifier(Modifier::Shift));
        pad.tap(Key::Modifier(Modifier::Shift));
        assert_eq!(pad.shift, Hold::Locked);
        assert_eq!(pad.tap(Key::Char(31)), shifted(31));
        assert_eq!(pad.tap(Key::Char(32)), shifted(32));
        assert_eq!(pad.shift, Hold::Locked);
        assert!(pad.tap(Key::Modifier(Modifier::Shift)).is_empty());
        assert_eq!(pad.shift, Hold::Off);
        assert_eq!(pad.tap(Key::Char(30)), vec![down(30), up(30)]);
    }

    #[test]
    fn ctrl_and_alt_are_for_one_key_and_a_second_tap_lets_go() {
        let mut pad = Pad::default();
        pad.tap(Key::Modifier(Modifier::Ctrl));
        pad.tap(Key::Modifier(Modifier::Ctrl));
        assert_eq!(pad.ctrl, Hold::Off);
        pad.tap(Key::Modifier(Modifier::Alt));
        assert_eq!(pad.tap(Key::Special(code::LEFT)), vec![down(code::LALT), down(code::LEFT), up(code::LEFT), up(code::LALT)]);
        assert_eq!(pad.alt, Hold::Off);
    }

    #[test]
    fn two_modifiers_go_with_one_key_and_both_let_go_after_it() {
        let mut pad = Pad::default();
        pad.tap(Key::Modifier(Modifier::Ctrl));
        pad.tap(Key::Modifier(Modifier::Super));
        assert_eq!(
            pad.tap(Key::Char(46)),
            vec![down(code::LCTRL), down(code::LSUPER), down(46), up(46), up(code::LSUPER), up(code::LCTRL)]
        );
        assert_eq!(pad.tap(Key::Char(46)), vec![down(46), up(46)]);
    }

    #[test]
    fn release_all_turns_off_what_is_on() {
        let mut pad = Pad::default();
        pad.tap(Key::Modifier(Modifier::Shift));
        pad.tap(Key::Modifier(Modifier::Shift));
        pad.tap(Key::Modifier(Modifier::Alt));
        pad.release_all();
        assert_eq!((pad.shift, pad.alt), (Hold::Off, Hold::Off));
    }

    #[test]
    fn page_layout_and_hide_send_nothing_but_the_page_changes() {
        let mut pad = Pad::default();
        assert!(pad.tap(Key::Page(Page::Symbols)).is_empty());
        assert_eq!(pad.page, Page::Symbols);
        assert!(pad.tap(Key::Layout).is_empty());
        assert!(pad.tap(Key::Hide).is_empty());
        assert!(pad.tap(Key::Gap).is_empty());
    }

    #[test]
    fn backspace_and_the_arrows_repeat_and_the_letters_do_not() {
        assert!(repeats(Key::Special(code::BACKSPACE)));
        assert!(repeats(Key::Special(code::LEFT)));
        assert!(repeats(Key::Special(code::DOWN)));
        assert!(!repeats(Key::Special(code::ENTER)));
        assert!(!repeats(Key::Char(30)));
        assert!(!repeats(Key::Modifier(Modifier::Shift)));
    }

    #[test]
    fn repeats_start_after_the_delay_and_come_at_the_interval() {
        assert_eq!(repeats_by(Duration::from_millis(499)), 0);
        assert_eq!(repeats_by(Duration::from_millis(500)), 1);
        assert_eq!(repeats_by(Duration::from_millis(559)), 1);
        assert_eq!(repeats_by(Duration::from_millis(560)), 2);
        assert_eq!(repeats_by(Duration::from_millis(1000)), 9);
    }

    #[test]
    fn every_row_fits_the_grid_and_every_key_is_real() {
        for page in [Page::Letters, Page::Symbols] {
            let grid = columns(page);
            assert!(grid > 0);
            for row in rows(page) {
                let width: u32 = row.iter().map(|c| c.width).sum();
                assert!(width <= grid, "{page:?} row of {width} is wider than {grid}");
                assert!(row.iter().all(|c| c.width > 0));
            }
        }
        let letters = rows(Page::Letters);
        assert_eq!(letters[0].iter().map(|c| c.key).collect::<Vec<_>>()[0], Key::Char(16));
        assert!(rows(Page::Symbols).iter().flatten().any(|c| c.key == Key::Char(12)));
    }

    #[test]
    fn a_row_fills_the_grid_with_each_key_keeping_its_share() {
        for page in [Page::Letters, Page::Symbols] {
            let grid = columns(page);
            for row in rows(page) {
                let placed = place(&row, grid);
                assert_eq!(placed.len(), row.len());
                let mut next = 0;
                for (_, start, span) in &placed {
                    assert_eq!(*start, next);
                    assert!(*span >= 1);
                    next = start + span;
                }
                assert_eq!(next, grid, "the row ends at the grid's edge");
                let typed: Vec<u32> = placed.iter().filter(|(k, _, _)| matches!(k, Key::Char(_))).map(|p| p.2).collect();
                let (least, most) = (typed.iter().min().unwrap_or(&0), typed.iter().max().unwrap_or(&0));
                assert!(most - least <= 1, "keys of one row are about one width: {typed:?}");
            }
        }
        let row = [ch(16), key(Key::Special(code::SPACE), UNIT * 4)];
        let placed = place(&row, 40);
        assert_eq!(placed[0].2, 8);
        assert_eq!(placed[1].2, 32);
    }

    #[test]
    fn every_page_has_five_rows_as_the_height_counts() {
        for page in [Page::Letters, Page::Symbols] {
            assert_eq!(rows(page).len(), ROW_COUNT, "{page:?}");
        }
    }

    #[test]
    fn the_letters_page_has_the_keys_that_other_layouts_put_letters_on() {
        // German has its umlauts and Urdu some of its letters right of the letters of English
        for code in [26, 27, 39, 40, 51, 52] {
            assert!(rows(Page::Letters).iter().flatten().any(|c| c.key == Key::Char(code)), "{code}");
        }
    }

    #[test]
    fn the_bottom_rows_have_escape_and_switch_page_both_ways() {
        let has = |page, key| rows(page).iter().flatten().any(|c| c.key == key);
        assert!(has(Page::Letters, Key::Page(Page::Symbols)));
        assert!(has(Page::Symbols, Key::Page(Page::Letters)));
        assert!(has(Page::Letters, Key::Hide));
        assert!(has(Page::Letters, Key::Layout));
        assert!(has(Page::Letters, Key::Shape));
        assert!(has(Page::Letters, Key::Special(code::ESC)));
    }
}
