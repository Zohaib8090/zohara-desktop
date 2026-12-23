//! The buttons a title bar can have. Each is one entry in a table: its name in a preset, its sign and what it does.
//! A new kind of button is a new entry here; the layout, drawing, pointer and finger handling work from the table.
//! A preset can only name entries, never add behaviour of its own.

use crate::{
    state::State,
    windows::{self, Mode, Side},
};
use smithay::desktop::Window;

/// A straight stroke of a sign, in a square from (0, 0) to (1, 1).
pub type Stroke = ((f32, f32), (f32, f32));

pub struct Button {
    /// The name a preset uses.
    pub name: &'static str,
    pub sign: &'static [Stroke],
    /// Lit red under the pointer: it throws something away.
    pub warns: bool,
    /// Kept when a window is too narrow for all its buttons.
    pub essential: bool,
    pub press: fn(&mut State, &Window),
}

impl PartialEq for Button {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Eq for Button {}

impl std::fmt::Debug for Button {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

const SQUARE: [Stroke; 4] =
    [((0.0, 0.0), (1.0, 0.0)), ((1.0, 0.0), (1.0, 1.0)), ((1.0, 1.0), (0.0, 1.0)), ((0.0, 1.0), (0.0, 0.0))];

pub static BUTTONS: &[Button] = &[
    Button {
        name: "close",
        sign: &[((0.0, 0.0), (1.0, 1.0)), ((0.0, 1.0), (1.0, 0.0))],
        warns: true,
        essential: true,
        press: |_, window| {
            if let Some(t) = window.toplevel() {
                t.send_close();
            }
        },
    },
    Button {
        name: "maximise",
        sign: &SQUARE,
        warns: false,
        essential: false,
        press: |state, window| match windows::mode(window) {
            Mode::Maximized => state.unmaximize(window),
            _ => state.maximize(window),
        },
    },
    Button {
        name: "minimise",
        sign: &[((0.0, 0.5), (1.0, 0.5))],
        warns: false,
        essential: false,
        press: |state, window| state.minimize(window),
    },
    Button {
        name: "fullscreen",
        // four corners
        sign: &[
            ((0.0, 0.0), (0.35, 0.0)),
            ((0.0, 0.0), (0.0, 0.35)),
            ((1.0, 0.0), (0.65, 0.0)),
            ((1.0, 0.0), (1.0, 0.35)),
            ((0.0, 1.0), (0.35, 1.0)),
            ((0.0, 1.0), (0.0, 0.65)),
            ((1.0, 1.0), (0.65, 1.0)),
            ((1.0, 1.0), (1.0, 0.65)),
        ],
        warns: false,
        essential: false,
        press: |state, window| state.fullscreen(window, None),
    },
    Button {
        name: "snap-left",
        sign: &[SQUARE[0], SQUARE[1], SQUARE[2], SQUARE[3], ((0.45, 0.0), (0.45, 1.0)), ((0.22, 0.0), (0.22, 1.0))],
        warns: false,
        essential: false,
        press: |state, window| match windows::mode(window) {
            Mode::Snapped(Side::Left) => state.unsnap(window),
            _ => state.snap(window, Side::Left),
        },
    },
    Button {
        name: "snap-right",
        sign: &[SQUARE[0], SQUARE[1], SQUARE[2], SQUARE[3], ((0.55, 0.0), (0.55, 1.0)), ((0.78, 0.0), (0.78, 1.0))],
        warns: false,
        essential: false,
        press: |state, window| match windows::mode(window) {
            Mode::Snapped(Side::Right) => state.unsnap(window),
            _ => state.snap(window, Side::Right),
        },
    },
];

pub fn named(name: &str) -> Option<&'static Button> {
    BUTTONS.iter().find(|b| b.name == name)
}

/// The buttons of one side, left to right.
pub type Row = [Option<&'static Button>; ui_sizes::MOST_BUTTONS];

/// The buttons these names stand for; a name nothing provides, or given twice, is left out.
pub fn row<S: AsRef<str>>(names: &[S]) -> Row {
    let mut row: Row = [None; ui_sizes::MOST_BUTTONS];
    let mut at = 0;
    for button in names.iter().filter_map(|n| named(n.as_ref())) {
        if at < row.len() && !row[..at].contains(&Some(button)) {
            row[at] = Some(button);
            at += 1;
        }
    }
    row
}
