//! Making text from other programs safe to show: no control characters, no characters that turn the writing
//! direction around, and never longer than a limit.

pub const APP: usize = 64;
pub const SUMMARY: usize = 200;
pub const BODY: usize = 1000;
pub const BODY_LINES: usize = 12;
pub const LABEL: usize = 32;
pub const KEY: usize = 64;
pub const ICON_NAME: usize = 128;
/// A reply typed into a card.
pub const REPLY: usize = 500;

pub(crate) fn turns_direction(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn cut(mut chars: impl Iterator<Item = char>, max: usize) -> String {
    let mut out: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        out.pop();
        out.push('…');
    }
    out
}

/// One line of at most `max` characters.
pub fn line(text: &str, max: usize) -> String {
    let chars = text
        .trim()
        .chars()
        .filter(|&c| !turns_direction(c))
        .map(|c| {
            if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
                ' '
            } else {
                c
            }
        });
    cut(chars, max)
}

/// Some lines: at most `BODY_LINES`, and at most `max` characters in all.
pub fn block(text: &str, max: usize) -> String {
    let mut lines = 1;
    let chars = text.trim().chars().filter_map(|c| {
        if turns_direction(c) {
            return None;
        }
        Some(match c {
            '\n' | '\u{2028}' | '\u{2029}' => {
                lines += 1;
                if lines > BODY_LINES { ' ' } else { '\n' }
            }
            c if c.is_control() => ' ',
            c => c,
        })
    });
    cut(chars, max)
}

/// A name from the icon theme. A path or an address is not one: no file a program names is opened.
pub fn icon_name(text: &str) -> Option<String> {
    let ok = !text.is_empty()
        && text.len() <= ICON_NAME
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    ok.then(|| text.to_owned())
}

/// An action's key goes back to the program as it came, so it is not cut: an odd one is left out.
pub fn action_key(text: &str) -> Option<&str> {
    (!text.is_empty() && text.len() <= KEY && !text.chars().any(char::is_control)).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_is_cut_and_says_so() {
        assert_eq!(line(&"a".repeat(10_000), 5), "aaaa…");
        assert_eq!(line("abcde", 5), "abcde");
        assert_eq!(block(&"é".repeat(5000), BODY).chars().count(), BODY);
    }

    #[test]
    fn control_and_direction_characters_go() {
        assert_eq!(line("a\nb\tc\u{1b}d\u{202e}e\0", 50), "a b c de ");
        assert_eq!(block("one\r\ntwo\u{2067}", 50), "one \ntwo");
    }

    #[test]
    fn a_block_keeps_its_characters_and_its_lines_are_limited() {
        assert_eq!(
            block("<b>x</b> <a href=\"file:///\">y</a>", 90),
            "<b>x</b> <a href=\"file:///\">y</a>"
        );
        assert_eq!(
            block(&"x\n".repeat(100), 500).matches('\n').count(),
            BODY_LINES - 1
        );
    }

    #[test]
    fn only_theme_names_are_icons_and_odd_keys_are_dropped() {
        assert_eq!(icon_name("mail-unread"), Some("mail-unread".to_owned()));
        for bad in ["", "/etc/passwd", "file:///x.png", "a b", &"a".repeat(200)] {
            assert_eq!(icon_name(bad), None, "{bad}");
        }
        assert_eq!(action_key("open"), Some("open"));
        assert_eq!(action_key(&"k".repeat(65)), None);
        assert_eq!(action_key("a\nb"), None);
    }
}
