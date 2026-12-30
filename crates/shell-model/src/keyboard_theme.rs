//! A theme for the on-screen keyboard of Zohara's own desktop: a file of colours, shapes and a kind of letter. It is only data, so nothing of an
//! extension runs for it.
//!
//! This file is the same in two repositories, `zohara-extensions` (`crates/protocol/src/keyboard_theme.rs`, for `zohara-extensions check`) and
//! `zohara-desktop` (`crates/shell-model/src/keyboard_theme.rs`, for the keyboard itself). Change both. The keyboard does not trust that anything was
//! checked before: a file that fails here is not used, and the keyboard keeps its normal look.

use serde::Deserialize;

/// No theme is anywhere near this long.
pub const MOST_BYTES: u64 = 64 * 1024;
/// Letters have to stand out from their key at least this much (WCAG 2 AA for text).
pub const READABLE: f64 = 4.5;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct KeyboardTheme {
    pub format: u32,
    #[serde(default)]
    pub keys: Keys,
    #[serde(default)]
    pub letters: Letters,
    #[serde(default)]
    pub board: Board,
    /// While the desktop is dark, and while it is light. Both have to be there.
    pub dark: Colours,
    pub light: Colours,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields, default)]
pub struct Keys {
    /// How round: one number for all, or four (top left, top right, bottom right, bottom left).
    pub corners: Corners,
    /// The space between two keys. The keyboard stays as high: with less space the keys are larger.
    pub gap: i32,
    pub edge: Edge,
    pub edge_width: i32,
    pub press: Press,
}

impl Default for Keys {
    fn default() -> Self {
        Self { corners: Corners::All(8), gap: 6, edge: Edge::None, edge_width: 2, press: Press::Colour }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Corners {
    All(i32),
    Each([i32; 4]),
}

impl Corners {
    pub fn each(self) -> [i32; 4] {
        match self {
            Self::All(n) => [n; 4],
            Self::Each(four) => four,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Edge {
    None,
    /// A line around the key.
    Line,
    /// The key is thick: its front side shows below it.
    Raised,
    /// A shadow under it.
    Shadow,
}

/// What a pressed key does besides taking the `pressed` colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Press {
    Colour,
    Sink,
    Grow,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields, default)]
pub struct Letters {
    pub font: Font,
    pub weight: i32,
    /// In pixels, on a keyboard as wide as the screen.
    pub size: i32,
    pub place: Place,
}

impl Default for Letters {
    fn default() -> Self {
        Self { font: Font::Sans, weight: 400, size: 18, place: Place::Middle }
    }
}

/// The kind of letter; which one it is, the system decides. A name could be of a font that is not there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Font {
    Sans,
    Serif,
    Mono,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Place {
    Middle,
    /// At the top left, as on many real keys.
    Corner,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields, default)]
pub struct Board {
    /// What is drawn behind the keys, in the colour `pattern`.
    pub pattern: Pattern,
    /// The size of one piece of it, in pixels.
    pub step: i32,
}

impl Default for Board {
    fn default() -> Self {
        Self { pattern: Pattern::None, step: 24 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Pattern {
    None,
    Grid,
    Dots,
    Stripes,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Colours {
    pub board: Colour,
    pub pattern: Option<Colour>,
    /// The keys that type: one colour for all, or three, from the top row down.
    pub key: Rows,
    pub letter: Colour,
    /// Shift, Esc, the arrows and the others that are not letters.
    pub special: Colour,
    pub special_letter: Colour,
    /// Enter; as the other special keys when it is not given.
    pub enter: Option<Colour>,
    pub enter_letter: Option<Colour>,
    pub pressed: Colour,
    pub pressed_letter: Colour,
    /// Shift, Ctrl and the like while they wait for the next key.
    pub held: Colour,
    pub held_letter: Colour,
    /// The line, the front side or the shadow of a key (`keys.edge`).
    pub edge: Option<Colour>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Rows {
    All(Colour),
    Each([Colour; 3]),
}

impl Rows {
    pub fn each(self) -> [Colour; 3] {
        match self {
            Self::All(one) => [one; 3],
            Self::Each(three) => three,
        }
    }
}

impl Colours {
    /// Enter and its letters.
    pub fn enter(&self) -> (Colour, Colour) {
        (self.enter.unwrap_or(self.special), self.enter_letter.unwrap_or(self.special_letter))
    }

    fn check(&self, keys: &Keys, board: &Board) -> Result<(), String> {
        if self.enter.is_some() != self.enter_letter.is_some() {
            return Err("enter and enter-letter go together".into());
        }
        if keys.edge != Edge::None && self.edge.is_none() {
            return Err("the keys have an edge, so there has to be a colour edge".into());
        }
        if board.pattern != Pattern::None && self.pattern.is_none() {
            return Err("the board has a pattern, so there has to be a colour pattern".into());
        }
        let enter = self.enter();
        let rows = self.key.each().map(|key| ("letter", self.letter, "key", key));
        let others = [
            ("special-letter", self.special_letter, "special", self.special),
            ("enter-letter", enter.1, "enter", enter.0),
            ("pressed-letter", self.pressed_letter, "pressed", self.pressed),
            ("held-letter", self.held_letter, "held", self.held),
        ];
        for (letter_name, letter, key_name, key) in rows.into_iter().chain(others) {
            let has = letter.contrast(key);
            if has < READABLE {
                // rounded down: 4.49 is not 4.5
                let has = (has * 10.0).floor() / 10.0;
                return Err(format!(
                    "{letter_name} is hard to read on {key_name}: the contrast is {has} and has to be {READABLE}"
                ));
            }
        }
        if self.key.each().iter().chain([&self.special, &enter.0]).any(|key| key.like(self.pressed)) {
            return Err("pressed looks like a key that is not pressed".into());
        }
        if self.held.like(self.special) {
            return Err("held looks like special, so nobody sees that Shift is on".into());
        }
        Ok(())
    }
}

/// `#rrggbb`. There is no see-through: what is behind the keyboard must not decide whether it can be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Colour(pub [u8; 3]);

impl TryFrom<String> for Colour {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let digits = text.strip_prefix('#').filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()));
        let number = digits.and_then(|d| u32::from_str_radix(d, 16).ok());
        let [_, r, g, b] = number.ok_or_else(|| format!("{text:?} is not a colour like #1a2b3c"))?.to_be_bytes();
        Ok(Self([r, g, b]))
    }
}

impl std::fmt::Display for Colour {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let [r, g, b] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")
    }
}

impl Colour {
    fn luminance(self) -> f64 {
        let [r, g, b] = self.0.map(|part| {
            let part = f64::from(part) / 255.0;
            if part <= 0.04045 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// From 1 (the same) to 21 (black and white), as WCAG 2 counts it.
    pub fn contrast(self, other: Self) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Whether a person would take one for the other.
    fn like(self, other: Self) -> bool {
        self.0.iter().zip(other.0).map(|(a, b)| u32::from(a.abs_diff(b))).sum::<u32>() < 40
    }
}

impl KeyboardTheme {
    pub fn parse(json: &str) -> Result<Self, String> {
        if json.len() as u64 > MOST_BYTES {
            return Err("the theme is too long".into());
        }
        let theme: Self = serde_json::from_str(json).map_err(|e| e.to_string())?;
        theme.check()?;
        Ok(theme)
    }

    fn check(&self) -> Result<(), String> {
        if self.format != 1 {
            return Err(format!("format {} is newer than this system knows", self.format));
        }
        let within = |name: &str, value: i32, least: i32, most: i32| {
            if (least..=most).contains(&value) {
                Ok(())
            } else {
                Err(format!("{name} is {value}; it can be {least} to {most}"))
            }
        };
        for corner in self.keys.corners.each() {
            within("corners", corner, 0, 29)?;
        }
        // a key is 58 pixels less the gap high: a finger needs 44
        within("gap", self.keys.gap, 0, 14)?;
        within("edge-width", self.keys.edge_width, 1, 6)?;
        within("weight", self.letters.weight, 300, 900)?;
        within("size", self.letters.size, 16, 26)?;
        within("step", self.board.step, 6, 64)?;
        self.dark.check(&self.keys, &self.board).map_err(|e| format!("dark: {e}"))?;
        self.light.check(&self.keys, &self.board).map_err(|e| format!("light: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r##"{"format":1,
        "keys":{"corners":[18,4,18,4],"gap":8,"edge":"line","edge-width":2,"press":"grow"},
        "letters":{"font":"serif","weight":700,"size":20,"place":"corner"},
        "board":{"pattern":"dots","step":16},
        "dark":{"board":"#101010","pattern":"#333333","key":["#202020","#252525","#202020"],"letter":"#ffffff",
            "special":"#303030","special-letter":"#eeeeee","enter":"#004400","enter-letter":"#ffffff","pressed":"#ffffff",
            "pressed-letter":"#000000","held":"#ffcc00","held-letter":"#000000","edge":"#888888"},
        "light":{"board":"#dddddd","pattern":"#cccccc","key":"#ffffff","letter":"#000000","special":"#eeeeee","special-letter":"#111111",
            "pressed":"#333333","pressed-letter":"#ffffff","held":"#003399","held-letter":"#ffffff","edge":"#888888"}}"##;

    #[test]
    fn a_good_one() {
        let theme = KeyboardTheme::parse(GOOD).unwrap();
        assert_eq!(theme.keys.corners.each(), [18, 4, 18, 4]);
        assert_eq!(theme.dark.key.each()[1].to_string(), "#252525");
        assert_eq!(theme.light.key.each()[2], Colour([255; 3]));
        assert_eq!(theme.light.enter(), (theme.light.special, theme.light.special_letter));
    }

    #[test]
    fn what_is_not_said_is_as_the_normal_keyboard() {
        let mut short: serde_json::Value = serde_json::from_str(GOOD).unwrap();
        for part in ["keys", "letters", "board"] {
            short.as_object_mut().unwrap().remove(part);
        }
        let theme = KeyboardTheme::parse(&short.to_string()).unwrap();
        assert_eq!((theme.keys, theme.letters, theme.board), (Keys::default(), Letters::default(), Board::default()));
    }

    #[test]
    fn bad_ones() {
        for (from, to) in [
            ("\"format\":1", "\"format\":2"),
            ("\"gap\":8", "\"gap\":15"),
            ("\"gap\":8", "\"gap\":-1"),
            ("\"gap\":8", "\"gap\":1.5"),
            ("[18,4,18,4]", "[18,4,18]"),
            ("[18,4,18,4]", "99999999999"),
            ("\"size\":20", "\"size\":200"),
            ("\"weight\":700", "\"weight\":0"),
            ("\"step\":16", "\"step\":0"),
            ("\"serif\"", "\"serif; } * { color: red\""),
            ("\"pattern\":\"dots\"", "\"pattern\":\"https://example.org/a.png\""),
            ("\"board\":\"#101010\"", "\"board\":\"red\""),
            ("\"board\":\"#101010\"", "\"board\":\"#10101080\""),
            ("\"board\":\"#101010\"", "\"board\":\"#+01010\""),
            ("\"board\":\"#101010\"", "\"board\":\"#101010\",\"css\":\"*{}\""),
            // unreadable, in each mode and on one row only
            ("\"letter\":\"#ffffff\"", "\"letter\":\"#666666\""),
            ("\"key\":\"#ffffff\"", "\"key\":\"#444444\""),
            ("[\"#202020\",\"#252525\"", "[\"#202020\",\"#d0d0d0\""),
            ("\"held-letter\":\"#000000\"", "\"held-letter\":\"#ffffff\""),
            // Shift on has to look like it
            ("\"held\":\"#003399\",\"held-letter\":\"#ffffff\"", "\"held\":\"#eeeeee\",\"held-letter\":\"#000000\""),
            (
                "\"pressed\":\"#333333\",\"pressed-letter\":\"#ffffff\"",
                "\"pressed\":\"#fafafa\",\"pressed-letter\":\"#000000\"",
            ),
            ("\"enter-letter\":\"#ffffff\",", ""),
            (",\"edge\":\"#888888\"},", "},"),
            ("\"pattern\":\"#cccccc\",", ""),
        ] {
            assert!(GOOD.contains(from), "{from}");
            assert!(KeyboardTheme::parse(&GOOD.replacen(from, to, 1)).is_err(), "{to}");
        }
        for damaged in ["", "{", "[]", "null", "{}", &" ".repeat(70_000)] {
            assert!(KeyboardTheme::parse(damaged).is_err());
        }
    }

    #[test]
    fn contrast_is_counted_as_wcag_does() {
        let (black, white, grey) = (Colour([0; 3]), Colour([255; 3]), Colour([0x77; 3]));
        assert!((black.contrast(white) - 21.0).abs() < 0.001);
        assert!((white.contrast(grey) - 4.478).abs() < 0.001);
        assert!((grey.contrast(grey) - 1.0).abs() < 0.001);
    }
}
