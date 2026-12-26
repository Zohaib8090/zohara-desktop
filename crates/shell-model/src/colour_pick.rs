//! The colour picker's text: a colour as hex or rgb, the notice that says what was copied, and the line the compositor
//! sends for a picked colour. No GTK, no Wayland: the compositor reads the screen (`session/colour_picker.rs`), and its
//! line is checked here before anything is shown or copied.

/// The first word of the sample line the compositor sends.
pub const WORD: &str = "colour";
/// The line is short: a word, three numbers and a word.
const LONGEST_LINE: usize = 32;

/// One colour of the screen, as the compositor read it (without night light or colour filters).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// How the colour is copied: `#RRGGBB` or `rgb(r, g, b)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Hex,
    Rgb,
}

impl Form {
    /// The word in the settings file (`[colour_pick] form`).
    pub fn from_word(word: &str) -> Option<Self> {
        Some(match word {
            "hex" => Self::Hex,
            "rgb" => Self::Rgb,
            _ => return None,
        })
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Hex => "hex",
            Self::Rgb => "rgb",
        }
    }
}

impl Rgb {
    /// `#RRGGBB` in capitals.
    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// `rgb(r, g, b)` with plain decimal numbers.
    pub fn rgb(self) -> String {
        format!("rgb({}, {}, {})", self.r, self.g, self.b)
    }

    pub fn text(self, form: Form) -> String {
        match form {
            Form::Hex => self.hex(),
            Form::Rgb => self.rgb(),
        }
    }
}

/// The notice after a click: the text that went on the clipboard.
pub fn notice(form: Form, colour: Rgb) -> String {
    format!("Copied {}", colour.text(form))
}

/// The line the compositor sends for a picked colour: `colour R G B FORM`, each number from 0 to 255 and the form `hex`
/// or `rgb`. Anything else is refused: a program of the person can write to the shell's socket, so the line is never
/// trusted for more than its numbers (and the shell takes it from the compositor alone).
pub fn from_line(line: &str) -> Option<(Rgb, Form)> {
    if line.len() > LONGEST_LINE {
        return None;
    }
    let mut words = line.split_whitespace();
    if words.next()? != WORD {
        return None;
    }
    let r = words.next()?.parse::<u8>().ok()?;
    let g = words.next()?.parse::<u8>().ok()?;
    let b = words.next()?.parse::<u8>().ok()?;
    let form = Form::from_word(words.next()?)?;
    if words.next().is_some() {
        return None;
    }
    Some((Rgb { r, g, b }, form))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: Rgb = Rgb { r: 0, g: 0, b: 0 };
    const MIXED: Rgb = Rgb { r: 26, g: 43, b: 60 };
    const WHITE: Rgb = Rgb { r: 255, g: 255, b: 255 };

    #[test]
    fn hex_has_two_capital_digits_each() {
        assert_eq!(BLACK.hex(), "#000000");
        assert_eq!(WHITE.hex(), "#FFFFFF");
        assert_eq!(MIXED.hex(), "#1A2B3C");
        assert_eq!(Rgb { r: 5, g: 0, b: 171 }.hex(), "#0500AB");
    }

    #[test]
    fn rgb_uses_plain_decimal_numbers() {
        assert_eq!(MIXED.rgb(), "rgb(26, 43, 60)");
        assert_eq!(BLACK.rgb(), "rgb(0, 0, 0)");
        assert_eq!(WHITE.text(Form::Rgb), "rgb(255, 255, 255)");
        assert_eq!(MIXED.text(Form::Hex), "#1A2B3C");
    }

    #[test]
    fn the_form_word_survives_and_unknown_words_are_refused() {
        for form in [Form::Hex, Form::Rgb] {
            assert_eq!(Form::from_word(form.word()), Some(form));
        }
        assert_eq!(Form::from_word("HEX"), None);
        assert_eq!(Form::from_word(""), None);
    }

    #[test]
    fn the_notice_says_what_was_copied() {
        assert_eq!(notice(Form::Hex, MIXED), "Copied #1A2B3C");
        assert_eq!(notice(Form::Rgb, MIXED), "Copied rgb(26, 43, 60)");
    }

    #[test]
    fn the_compositors_line_reads_three_numbers_and_a_form() {
        assert_eq!(from_line("colour 26 43 60 hex"), Some((MIXED, Form::Hex)));
        assert_eq!(from_line("colour 0 0 0 rgb"), Some((BLACK, Form::Rgb)));
        assert_eq!(from_line("colour 255 255 255 hex"), Some((WHITE, Form::Hex)));
        assert_eq!(from_line("  colour   26 43 60  rgb "), Some((MIXED, Form::Rgb)));
    }

    #[test]
    fn a_line_with_a_bad_number_or_form_is_refused() {
        for bad in ["colour 256 0 0 hex", "colour -1 0 0 hex", "colour 1 2 hex", "colour 1 2 3", "colour 1 2 3 hsl",
            "colour 1 2 3 hex 4", "colour a b c hex", "colour", "", "colours 1 2 3 hex", "screenshot 1 2 3 hex",
            "colour 1 2 3 hex colour 1 2 3 hex colour"] {
            assert_eq!(from_line(bad), None, "{bad:?}");
        }
    }
}
