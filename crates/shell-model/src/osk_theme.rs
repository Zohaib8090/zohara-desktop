//! What a keyboard theme (`keyboard_theme`) means for the on-screen keyboard: the sizes of its keys and its CSS. The theme is numbers, colours and
//! fixed words that were checked, so no text of a theme's author gets into the CSS.
//!
//! The keyboard is `HEIGHT` pixels high with every theme: the windows above it, and the compositor's idea of it, do not change. A smaller gap makes larger
//! keys, never a lower keyboard.

use crate::keyboard_theme::{Colours, Edge, Font, KeyboardTheme, Pattern, Place, Press};
use crate::osk;
use crate::preset::ThemeMode;

/// The height of a key and the gap below it.
const ROW: i32 = 58;
const ROWS: i32 = osk::ROW_COUNT as i32;
/// The space the keyboard takes from the windows, in pixels.
pub const HEIGHT: i32 = ROWS * ROW + 10;
/// Words (Shift, Hide) are this much smaller than letters, and all of it is smaller on the floating keyboard.
const WORDS: f64 = 0.72;
const FLOATING: f64 = 14.0 / 18.0;
/// The largest a word can be there: "Float" has to fit on a narrow key in every font.
const FLOATING_WORD: f64 = 10.0;

/// Sizes in pixels that GTK is told about apart from the CSS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sizes {
    pub key: i32,
    pub gap: i32,
    /// Above the first row and below the last.
    pub top: i32,
    pub bottom: i32,
    /// Labels at the top left of the keys, not in the middle.
    pub corner: bool,
}

impl Sizes {
    fn with(gap: i32, corner: bool) -> Self {
        // the last row has no gap below it: that one is shared between the top and the bottom
        let around = 10 + gap;
        Self { key: ROW - gap, gap, top: around / 2, bottom: around - around / 2, corner }
    }

    /// The normal look's.
    pub fn normal() -> Self {
        Self::with(6, false)
    }

    pub fn of(theme: &KeyboardTheme) -> Self {
        Self::with(theme.keys.gap, theme.letters.place == Place::Corner)
    }
}

/// The CSS of a theme. Every rule is for a keyboard with the class `zohara-osk-themed`, so the normal look stays what is left without it.
pub fn css(theme: &KeyboardTheme, mode: ThemeMode) -> String {
    let c = match mode {
        ThemeMode::Dark => &theme.dark,
        ThemeMode::Light => &theme.light,
    };
    let (keys, letters) = (&theme.keys, &theme.letters);
    let window = "window.zohara-keyboard.zohara-osk-themed";
    let key = format!("{window} label.zohara-osk-key");
    let font = match letters.font {
        Font::Sans => "sans-serif",
        Font::Serif => "serif",
        Font::Mono => "monospace",
    };
    let size = f64::from(letters.size);
    let round = |n: f64| n.round() as i32;
    let corners = keys.corners.each().map(|n| format!("{n}px")).join(" ");
    let edge = c.edge.unwrap_or(c.special);
    let (width, held_width) = (keys.edge_width, keys.edge_width.max(4));
    let shadow = match keys.edge {
        Edge::None => "none".to_owned(),
        Edge::Line => format!("inset 0 0 0 {width}px {edge}"),
        Edge::Raised => format!("inset 0 -{width}px 0 0 {edge}"),
        Edge::Shadow => format!("0 {width}px {}px 0 {edge}", width * 2),
    };
    // a thick key that is down shows less of its front side
    let pressed_shadow = match (keys.edge, keys.press) {
        (Edge::Raised, Press::Sink) => format!("inset 0 -1px 0 0 {edge}"),
        (Edge::Shadow, Press::Sink) => "none".to_owned(),
        _ => shadow.clone(),
    };
    let moved = match keys.press {
        Press::Colour => "none",
        Press::Sink => "translateY(3px)",
        Press::Grow => "scale(1.12)",
    };
    let padding = |up: i32, side: i32| {
        let below = if keys.edge == Edge::Raised { width } else { 0 };
        match letters.place {
            Place::Corner => format!("{up}px {side}px 0 {side}px"),
            Place::Middle => format!("0 0 {below}px 0"),
        }
    };
    let (enter, enter_letter) = c.enter();
    let mut css = format!(
        "{window} {{ background-color: {board}; {pattern} }}\n\
         {key} {{ min-height: 0; padding: {padding}; font-family: {font}; font-weight: {weight}; font-size: {size}px; color: {letter}; \
         background: {first}; border: none; border-radius: {corners}; box-shadow: {shadow}; transition: background 90ms, transform 90ms; }}\n",
        board = c.board,
        pattern = pattern(theme, c),
        padding = padding(5, 9),
        weight = letters.weight,
        letter = c.letter,
        first = c.key.each()[0],
    );
    for (row, colour) in c.key.each().iter().enumerate() {
        css += &format!("{key}.zohara-osk-row{row} {{ background: {colour}; }}\n");
    }
    // later rules win over earlier ones of the same weight, so each of these has two classes too
    let mut state = |class: &str, back, letter, more: &str| {
        css += &format!("{key}.zohara-osk-{class} {{ background: {back}; color: {letter}; {more} }}\n");
    };
    state("special", c.special, c.special_letter, "");
    state("enter", enter, enter_letter, "");
    state("on", c.held, c.held_letter, "");
    state("locked", c.held, c.held_letter, &format!("border: none; box-shadow: inset 0 -{held_width}px 0 0 {};", c.held_letter));
    state("pressed", c.pressed, c.pressed_letter, &format!("box-shadow: {pressed_shadow}; transform: {moved};"));
    css += &format!(
        "{key}.zohara-osk-word {{ font-size: {}px; }}\n\
         {window}.zohara-osk-small label.zohara-osk-key {{ font-size: {}px; padding: {}; }}\n\
         {window}.zohara-osk-small label.zohara-osk-key.zohara-osk-word {{ font-size: {}px; padding: {}; }}\n\
         {window} label.zohara-osk-handle {{ color: {}; background: {}; }}\n",
        round(size * WORDS),
        round(size * FLOATING),
        padding(4, 5),
        round((size * WORDS * FLOATING).min(FLOATING_WORD)),
        padding(4, 2),
        c.special_letter,
        c.special,
    );
    css
}

fn pattern(theme: &KeyboardTheme, c: &Colours) -> String {
    let step = theme.board.step;
    let Some(colour) = c.pattern else { return "background-image: none;".to_owned() };
    match theme.board.pattern {
        Pattern::None => "background-image: none;".to_owned(),
        Pattern::Grid => format!(
            "background-image: linear-gradient(to right, {colour} 1px, transparent 1px), linear-gradient(to bottom, {colour} 1px, transparent 1px); \
             background-size: {step}px {step}px;"
        ),
        Pattern::Dots => format!(
            "background-image: radial-gradient(circle at center, {colour} 2px, transparent 3px); background-size: {step}px {step}px;"
        ),
        Pattern::Stripes => format!(
            "background-image: linear-gradient(to bottom, {colour} 50%, transparent 50%); background-size: 100% {}px;",
            step * 2
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme(keys: &str) -> KeyboardTheme {
        let colours = r##"{"board":"#000000","pattern":"#111111","key":["#010101","#020202","#030303"],"letter":"#ffffff","special":"#202020",
            "special-letter":"#ffffff","pressed":"#ffffff","pressed-letter":"#000000","held":"#ffd400","held-letter":"#000000","edge":"#777777"}"##;
        KeyboardTheme::parse(&format!(
            r#"{{"format":1,"keys":{keys},"board":{{"pattern":"grid"}},"dark":{colours},"light":{}}}"#,
            colours.replace("#000000\",\"pattern", "#eeeeee\",\"pattern")
        ))
        .unwrap()
    }

    #[test]
    fn the_keyboard_is_as_high_with_every_gap() {
        for gap in 0..=14 {
            let s = Sizes::with(gap, false);
            assert_eq!(ROWS * s.key + (ROWS - 1) * s.gap + s.top + s.bottom, HEIGHT, "gap {gap}");
            assert!(s.key >= 44, "a finger needs that");
        }
        assert_eq!(Sizes::normal(), Sizes { key: 52, gap: 6, top: 8, bottom: 8, corner: false });
        assert_eq!(HEIGHT, 300);
    }

    #[test]
    fn dark_and_light_have_their_own_colours_and_each_row_its_own() {
        let theme = theme("{}");
        let (dark, light) = (css(&theme, ThemeMode::Dark), css(&theme, ThemeMode::Light));
        assert!(dark.contains("background-color: #000000") && light.contains("background-color: #eeeeee"));
        for (row, colour) in ["#010101", "#020202", "#030303"].iter().enumerate() {
            assert!(dark.contains(&format!(".zohara-osk-row{row} {{ background: {colour}; }}")), "{dark}");
        }
    }

    #[test]
    fn pressed_comes_after_every_other_state() {
        let css = css(&theme(r#"{"edge":"raised","press":"sink"}"#), ThemeMode::Dark);
        let at = |class: &str| css.find(&format!("label.zohara-osk-key.zohara-osk-{class} ")).unwrap_or_else(|| panic!("{class}"));
        let order = ["row0", "row2", "special", "enter", "on", "locked", "pressed"].map(at);
        assert!(order.is_sorted(), "{css}");
        assert!(css.contains("translateY(3px)"));
    }

    #[test]
    fn no_rule_reaches_anything_but_a_themed_keyboard() {
        for edge in ["none", "line", "raised", "shadow"] {
            for press in ["colour", "sink", "grow"] {
                let css = css(&theme(&format!(r#"{{"edge":"{edge}","press":"{press}","corners":[1,2,3,4]}}"#)), ThemeMode::Light);
                assert!(css.lines().all(|l| l.starts_with("window.zohara-keyboard.zohara-osk-themed")), "{css}");
                assert_eq!(css.matches('{').count(), css.matches('}').count());
            }
        }
    }
}
