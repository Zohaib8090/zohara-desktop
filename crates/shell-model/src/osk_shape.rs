//! How the on-screen keyboard is laid out (step 2): across the whole bottom of the screen (wide), a small one in the
//! bottom-right corner (floating), or two halves with a gap in the middle for the thumbs (split). The Shape key on it
//! goes round them; the choice is kept in the state folder. Pure logic: the placement of the keys and the width.

use crate::osk::{self, Cell, Key};

/// Units of empty space in the middle of a split keyboard (a standard key is `osk::UNIT` units).
pub const GAP: u32 = osk::UNIT * 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Wide,
    Floating,
    Split,
}

impl Shape {
    /// The word kept in the state file. Anything else is no shape.
    pub fn parse(word: &str) -> Option<Self> {
        match word.trim() {
            "wide" => Some(Self::Wide),
            "floating" => Some(Self::Floating),
            "split" => Some(Self::Split),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Wide => "wide",
            Self::Floating => "floating",
            Self::Split => "split",
        }
    }

    /// The name on the Shape key: the shape in use.
    pub fn label(self) -> &'static str {
        match self {
            Self::Wide => "Wide",
            Self::Floating => "Float",
            Self::Split => "Split",
        }
    }

    /// The next shape, going round.
    pub fn next(self) -> Self {
        match self {
            Self::Wide => Self::Floating,
            Self::Floating => Self::Split,
            Self::Split => Self::Wide,
        }
    }

    /// Units of empty space between the halves: only a split keyboard has any.
    pub fn gap(self) -> u32 {
        match self {
            Self::Split => GAP,
            Self::Wide | Self::Floating => 0,
        }
    }

    /// The width of a floating keyboard on a screen `screen` pixels wide: two fifths of it, between 480 and 640 pixels,
    /// and never wider than the screen. A wide or split keyboard takes the whole width.
    pub fn width(self, screen: i32) -> Option<i32> {
        match self {
            Self::Floating => Some((screen * 2 / 5).clamp(480, 640).min(screen.max(1))),
            Self::Wide | Self::Split => None,
        }
    }
}

/// Room kept above a floating keyboard that is dragged up, for a bar at the top or bottom of the screen.
const ABOVE: i32 = 64;
/// The furthest a kept place may be from the corner, in pixels.
const FURTHEST: i32 = 20_000;

/// Where a floating keyboard stands: its distance from the right and the bottom edge, kept on a screen of `screen`
/// pixels for a keyboard of `size`.
pub fn clamp_place(place: (i32, i32), screen: (i32, i32), size: (i32, i32)) -> (i32, i32) {
    let most = ((screen.0 - size.0).max(0), (screen.1 - size.1 - ABOVE).max(0));
    (place.0.clamp(0, most.0), place.1.clamp(0, most.1))
}

/// The place kept in the state file: two numbers. Anything else is no place.
pub fn parse_place(text: &str) -> Option<(i32, i32)> {
    let mut words = text.split_whitespace().map(|w| w.parse::<i32>().ok().filter(|n| (0..=FURTHEST).contains(n)));
    match (words.next(), words.next(), words.next()) {
        (Some(Some(right)), Some(Some(bottom)), None) => Some((right, bottom)),
        _ => None,
    }
}

/// Where each cell of a row goes on a split keyboard: `columns` units for the keys, with `gap` empty units put in the
/// middle. A cell whose centre is left of the middle goes to the left half, the others to the right one, and each half is
/// filled by its own keys, so no key is cut. With `gap` 0 this is `osk::place`.
pub fn place_split(row: &[Cell], columns: u32, gap: u32) -> Vec<(Key, u32, u32)> {
    let placed = osk::place(row, columns);
    if gap == 0 {
        return placed;
    }
    let middle = columns / 2;
    let left = placed.iter().take_while(|(_, start, span)| start * 2 + span < middle * 2).count();
    let (left, right) = row.split_at(left.min(row.len()));
    let mut split = osk::place(left, middle);
    split.extend(osk::place(right, columns - middle).into_iter().map(|(key, start, span)| (key, start + middle + gap, span)));
    split
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_keyboard_stays_on_the_screen_and_its_place_is_read_back() {
        assert_eq!(clamp_place((100, 50), (1280, 800), (512, 340)), (100, 50));
        assert_eq!(clamp_place((-20, -5), (1280, 800), (512, 340)), (0, 0));
        assert_eq!(clamp_place((5000, 5000), (1280, 800), (512, 340)), (768, 396));
        assert_eq!(clamp_place((10, 10), (300, 200), (480, 340)), (0, 0));
        assert_eq!(parse_place("100 50\n"), Some((100, 50)));
        for bad in ["", "1", "1 2 3", "-1 2", "a b", "99999999999 1", "30000 1"] {
            assert_eq!(parse_place(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_words_are_read_and_go_round() {
        assert_eq!(Shape::parse("split"), Some(Shape::Split));
        assert_eq!(Shape::parse("floating\n"), Some(Shape::Floating));
        assert_eq!(Shape::parse("round"), None);
        assert_eq!(Shape::Wide.next(), Shape::Floating);
        assert_eq!(Shape::Floating.next(), Shape::Split);
        assert_eq!(Shape::Split.next(), Shape::Wide);
        assert_eq!(Shape::default(), Shape::Wide);
        for shape in [Shape::Wide, Shape::Floating, Shape::Split] {
            assert_eq!(Shape::parse(shape.word()), Some(shape));
        }
    }

    #[test]
    fn only_a_split_keyboard_has_a_gap_and_only_a_floating_one_a_width() {
        assert_eq!(Shape::Wide.gap(), 0);
        assert_eq!(Shape::Floating.gap(), 0);
        assert_eq!(Shape::Split.gap(), GAP);
        assert_eq!(Shape::Wide.width(1280), None);
        assert_eq!(Shape::Split.width(1280), None);
        assert_eq!(Shape::Floating.width(1280), Some(512));
        assert_eq!(Shape::Floating.width(3840), Some(640));
        assert_eq!(Shape::Floating.width(800), Some(480));
        assert_eq!(Shape::Floating.width(300), Some(300), "never wider than the screen");
    }

    #[test]
    fn a_split_row_keeps_its_keys_and_leaves_the_middle_empty() {
        for page in [osk::Page::Letters, osk::Page::Symbols] {
            let columns = osk::columns(page);
            for row in osk::rows(page) {
                let placed = place_split(&row, columns, GAP);
                let mut used = vec![false; (columns + GAP) as usize];
                for (_, start, span) in &placed {
                    assert!(*span >= 1);
                    assert!(start + span <= columns + GAP);
                    for u in *start..start + span {
                        assert!(!used[u as usize], "two keys share a unit");
                        used[u as usize] = true;
                    }
                }
                for u in columns / 2..columns / 2 + GAP {
                    assert!(!used[u as usize], "the gap is empty");
                }
            }
        }
    }

    #[test]
    fn no_key_of_a_split_keyboard_is_cut_narrow() {
        for page in [osk::Page::Letters, osk::Page::Symbols] {
            let columns = osk::columns(page);
            for row in osk::rows(page) {
                for (key, _, span) in place_split(&row, columns, GAP) {
                    assert!(key == Key::Gap || span >= osk::UNIT - 1, "{key:?} is {span} wide");
                }
            }
        }
    }

    #[test]
    fn with_no_gap_a_row_is_placed_as_before() {
        let row = [Cell { key: Key::Char(16), width: osk::UNIT }, Cell { key: Key::Char(17), width: osk::UNIT }];
        assert_eq!(place_split(&row, 8, 0), osk::place(&row, 8));
    }
}
