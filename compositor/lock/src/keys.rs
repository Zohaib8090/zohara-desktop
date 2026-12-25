//! The lock screen's own keyboard: which keys it has, where they stand in the grid, and what a press does. Pure logic
//! apart from the layout's own text (read from the compositor's keymap, which the lock program already has).
//!
//! The keys are the shell's (`shell_model::osk`): letters, numbers and signs, Shift, Backspace, Space, Enter, the other
//! page, Hide, and AltGr where the layout has a third level. The keys that do nothing in a password (Esc, Tab, the arrows, Ctrl, Alt, Super, the layout and shape
//! keys) are left out. Nothing here is logged, and a key shows no press: a held key looks as an idle one does.

use crate::osk::{self, Hold, Key, Page, code};
use xkbcommon::xkb;

/// What a key on the lock screen does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// A key that types what its place types in the layout (an evdev code).
    Char(u32),
    Backspace,
    Enter,
    Space,
    Shift,
    AltGr,
    Page(Page),
    Hide,
}

/// A key placed on the grid: its first column and how many columns it takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub act: Act,
    pub row: u32,
    pub start: u32,
    pub len: u32,
}

/// The keys of one page on their grid of `columns` columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    pub keys: Vec<Placed>,
    pub rows: u32,
    pub columns: u32,
}

fn act_of(key: Key) -> Option<Act> {
    Some(match key {
        Key::Char(c) => Act::Char(c),
        Key::Special(c) if c == code::BACKSPACE => Act::Backspace,
        Key::Special(c) if c == code::ENTER => Act::Enter,
        Key::Special(c) if c == code::SPACE => Act::Space,
        Key::Modifier(osk::Modifier::Shift) => Act::Shift,
        Key::Modifier(osk::Modifier::AltGr) => Act::AltGr,
        Key::Page(page) => Act::Page(page),
        Key::Hide => Act::Hide,
        _ => return None,
    })
}

/// The grid of a page. Rows with no key left are dropped; the others share the widest row's width. AltGr stands in the
/// bottom row, after the page key, as the row it has on the desktop's keyboard is not here.
pub fn grid(page: Page, altgr: bool) -> Grid {
    let mut rows = osk::rows(page);
    if let Some(at) = rows.last_mut().filter(|_| altgr) {
        at.insert(1, osk::Cell { key: Key::Modifier(osk::Modifier::AltGr), width: osk::UNIT + osk::UNIT / 2 });
    }
    let rows: Vec<Vec<osk::Cell>> = rows
        .into_iter()
        .map(|row| row.into_iter().filter(|c| c.key == Key::Gap || act_of(c.key).is_some()).collect::<Vec<_>>())
        .filter(|row| row.iter().any(|c| c.key != Key::Gap))
        .collect();
    let columns = rows.iter().map(|row| row.iter().map(|c| c.width).sum::<u32>()).max().unwrap_or(0);
    let mut keys = Vec::new();
    for (row, cells) in rows.iter().enumerate() {
        for (key, start, len) in osk::place(cells, columns) {
            if let Some(act) = act_of(key) {
                keys.push(Placed { act, row: row as u32, start, len });
            }
        }
    }
    Grid { keys, rows: rows.len() as u32, columns }
}

/// What the on-screen keyboard is doing: the page, Shift (off, for one key, or locked) and AltGr (for one key).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Board {
    pub page: Page,
    pub shift: Hold,
    pub altgr: bool,
}

/// Which of a key's signs is typed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Level {
    pub shift: bool,
    pub altgr: bool,
}

impl Default for Board {
    fn default() -> Self {
        Self { page: Page::Letters, shift: Hold::Off, altgr: false }
    }
}

impl Board {
    /// A press. The page and Shift change here and return nothing. A key that types or edits returns itself, and which
    /// of its signs is meant (the caller reads the text from the keymap). Hide is the caller's.
    pub fn press(&mut self, act: Act) -> Option<(Act, Level)> {
        match act {
            Act::Shift => {
                self.shift = match self.shift {
                    Hold::Off => Hold::Once,
                    Hold::Once => Hold::Locked,
                    Hold::Locked => Hold::Off,
                };
                None
            }
            Act::AltGr => {
                self.altgr = !self.altgr;
                None
            }
            Act::Page(page) => {
                self.page = page;
                None
            }
            Act::Hide => None,
            Act::Char(_) | Act::Space => {
                let level = self.level();
                self.altgr = false;
                if self.shift == Hold::Once {
                    self.shift = Hold::Off;
                }
                Some((act, level))
            }
            Act::Backspace | Act::Enter => Some((act, Level::default())),
        }
    }

    /// What the next typed character is (Shift held or locked, AltGr held).
    pub fn level(&self) -> Level {
        Level { shift: self.shift != Hold::Off, altgr: self.altgr }
    }
}

/// Whether the right Alt key of the layout in use is AltGr, so that there is a third level to type.
pub fn third_level(keymap: &xkb::Keymap, layout: u32) -> bool {
    let right_alt = xkb::Keycode::new(code::RALT + 8);
    // a key with fewer layouts than the keymap has counts them round
    let layout = layout % keymap.num_layouts_for_key(right_alt).max(1);
    keymap.key_get_syms_by_level(right_alt, layout, 0).contains(&xkb::Keysym::ISO_Level3_Shift)
}

/// Wipes text that was typed (a password may be in it) before it is freed.
pub fn wipe(text: String) {
    let mut bytes = text.into_bytes();
    bytes.fill(0);
    std::hint::black_box(&bytes);
}

/// The layout in use and the lock of Caps Lock, as the compositor last said.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Typing {
    pub layout: u32,
    pub caps_lock: bool,
}

/// What a dead key stands for: tapped here it types its own sign, as there is no second key to put it on.
fn sign_of_dead_key(sym: xkb::Keysym) -> Option<&'static str> {
    use xkb::Keysym;
    Some(match sym {
        Keysym::dead_acute => "'",
        Keysym::dead_grave => "`",
        Keysym::dead_circumflex => "^",
        Keysym::dead_tilde => "~",
        Keysym::dead_diaeresis => "\"",
        _ => return None,
    })
}

/// The text a letter or sign key types in `keymap` as it is being typed on, at that level. Empty where the layout types
/// nothing for the key.
pub fn text(keymap: &xkb::Keymap, key: u32, level: Level, typing: Typing) -> String {
    let Some(code) = key.checked_add(8).map(xkb::Keycode::new) else { return String::new() };
    let mask = |on: bool, name| match keymap.mod_get_index(name) {
        index if on && index != xkb::MOD_INVALID => 1 << index,
        _ => 0,
    };
    let mut state = xkb::State::new(keymap);
    let held = mask(level.shift, xkb::MOD_NAME_SHIFT) | mask(level.altgr, xkb::MOD_NAME_ISO_LEVEL3_SHIFT);
    state.update_mask(held, 0, mask(typing.caps_lock, xkb::MOD_NAME_CAPS), 0, 0, typing.layout);
    if let Some(sign) = sign_of_dead_key(state.key_get_one_sym(code)) {
        return sign.to_owned();
    }
    // what was read may be part of a password: that copy is wiped too
    let read = state.key_get_utf8(code);
    let typed = read.chars().filter(|c| !c.is_control()).collect();
    wipe(read);
    typed
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIFT: Level = Level { shift: true, altgr: false };
    const ALTGR: Level = Level { shift: false, altgr: true };

    #[test]
    fn letters_page_has_its_rows_and_no_leftover_keys() {
        let grid = grid(Page::Letters, false);
        assert_eq!(grid.rows, 4);
        assert!(grid.keys.iter().all(|k| k.start + k.len <= grid.columns));
        // the letter row fills the width with twelve keys
        assert_eq!(grid.keys.iter().filter(|k| k.row == 0).count(), 12);
        assert!(grid.keys.iter().any(|k| k.act == Act::Shift));
        assert!(grid.keys.iter().any(|k| k.act == Act::Backspace));
        assert!(grid.keys.iter().any(|k| k.act == Act::Enter));
        assert!(grid.keys.iter().any(|k| k.act == Act::Hide));
        assert!(grid.keys.iter().any(|k| k.act == Act::Page(Page::Symbols)));
        assert!(!grid.keys.iter().any(|k| matches!(k.act, Act::Char(c) if c == code::LSHIFT)));
    }

    #[test]
    fn symbols_page_is_a_grid_of_its_own() {
        let grid = grid(Page::Symbols, false);
        assert_eq!(grid.rows, 4);
        assert!(grid.keys.iter().any(|k| k.act == Act::Page(Page::Letters)));
        assert!(grid.keys.iter().filter(|k| k.row == 0).all(|k| matches!(k.act, Act::Char(_))));
    }

    #[test]
    fn shift_is_for_one_key_then_locked_by_a_second_tap() {
        let mut board = Board::default();
        assert_eq!(board.press(Act::Shift), None);
        assert!(board.level().shift);
        assert_eq!(board.press(Act::Char(16)), Some((Act::Char(16), SHIFT)));
        assert!(!board.level().shift);
        board.press(Act::Shift);
        board.press(Act::Shift);
        assert_eq!(board.shift, Hold::Locked);
        board.press(Act::Char(16));
        assert!(board.level().shift, "a locked Shift stays");
        board.press(Act::Shift);
        assert_eq!(board.shift, Hold::Off);
    }

    #[test]
    fn pages_and_hide_do_not_type() {
        let mut board = Board::default();
        assert_eq!(board.press(Act::Page(Page::Symbols)), None);
        assert_eq!(board.page, Page::Symbols);
        assert_eq!(board.press(Act::Hide), None);
        assert_eq!(board.press(Act::Backspace), Some((Act::Backspace, Level::default())));
    }

    #[test]
    fn letters_are_read_from_the_layout_and_shifted_by_shift() {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_names(&context, "", "", "us", "", None, xkb::KEYMAP_COMPILE_NO_FLAGS)
            .expect("the keyboard data of xkeyboard-config is installed for the tests");
        let plain = Typing::default();
        assert_eq!(text(&keymap, 16, Level::default(), plain), "q");
        assert_eq!(text(&keymap, 16, SHIFT, plain), "Q");
        assert_eq!(text(&keymap, 2, Level::default(), plain), "1");
        assert_eq!(text(&keymap, 2, SHIFT, plain), "!");
        assert_eq!(text(&keymap, u32::MAX, Level::default(), plain), "");
        let caps = Typing { caps_lock: true, ..plain };
        assert_eq!((text(&keymap, 16, Level::default(), caps), text(&keymap, 2, Level::default(), caps)), ("Q".into(), "1".into()));
    }

    #[test]
    fn the_keys_type_the_layout_in_use_and_not_the_first_one() {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_names(&context, "", "", "us,de", "", None, xkb::KEYMAP_COMPILE_NO_FLAGS)
            .expect("the keyboard data of xkeyboard-config is installed for the tests");
        // the key right of T types y in the US layout and z in the German one
        let typed = |layout| text(&keymap, 21, Level::default(), Typing { layout, caps_lock: false });
        assert_eq!((typed(0).as_str(), typed(1).as_str()), ("y", "z"));
        // the German key left of Backspace is a dead accent: it types its own sign
        assert_eq!(text(&keymap, 13, Level::default(), Typing { layout: 1, caps_lock: false }), "'");
    }

    #[test]
    fn altgr_is_there_for_a_third_level_and_types_it_once() {
        assert!(grid(Page::Letters, true).keys.iter().any(|k| k.act == Act::AltGr));
        assert_eq!(grid(Page::Letters, true).columns, grid(Page::Letters, false).columns);
        assert!(!grid(Page::Letters, false).keys.iter().any(|k| k.act == Act::AltGr));
        let mut board = Board::default();
        assert_eq!(board.press(Act::AltGr), None);
        assert_eq!(board.press(Act::Char(16)), Some((Act::Char(16), ALTGR)));
        assert_eq!(board.level(), Level::default());
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_names(&context, "", "", "us,de", "", None, xkb::KEYMAP_COMPILE_NO_FLAGS)
            .expect("the keyboard data of xkeyboard-config is installed for the tests");
        assert!(!third_level(&keymap, 0) && third_level(&keymap, 1));
        let german = Typing { layout: 1, caps_lock: false };
        let typed = |key, level| text(&keymap, key, level, german);
        assert_eq!((typed(16, ALTGR), typed(8, ALTGR)), ("@".into(), "{".into()));
        // the key between Shift and Y, on the page of signs
        assert_eq!((typed(86, Level::default()), typed(86, SHIFT), typed(86, ALTGR)), ("<".into(), ">".into(), "|".into()));
        assert!(grid(Page::Symbols, true).keys.iter().any(|k| k.act == Act::Char(86)));
    }
}
