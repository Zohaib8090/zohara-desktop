//! What the compositor says about its settings file (`zohara-settings-notice` in the runtime directory, written by the
//! compositor's `session/settings_notice.rs`: the words match), made into a notification a person can act on.

/// The most entries named one by one.
const MOST_NAMED: usize = 3;
/// The most of one reason, in characters.
const MOST_WORDS: usize = 200;

/// Trouble with a settings file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trouble {
    /// Nothing of the file is used. Else some entries were left out and the rest is.
    pub refused: bool,
    pub path: String,
    pub why: String,
}

/// The file's text. None when all is well, or when it is not such a text.
pub fn parse(text: &str) -> Option<Trouble> {
    let (kind, rest) = text.split_once('\n')?;
    let (path, why) = rest.split_once('\n')?;
    let refused = match kind {
        "refused" => true,
        "partly" => false,
        _ => return None,
    };
    let why = why.trim();
    (path.starts_with('/') && !why.is_empty()).then(|| Trouble { refused, path: path.to_owned(), why: why.to_owned() })
}

fn cut(text: &str, most: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(most).collect();
    out.push('…');
    out
}

/// One sentence from what the reader of the file said. A fault of the writing comes as
/// `TOML parse error at line 3, column 5`, the line itself with a mark under it, then what was expected.
pub fn sentence(why: &str) -> String {
    // the preset's reader puts its own words before the same report
    let why = why.strip_prefix("TOML parse error: ").unwrap_or(why);
    let lines: Vec<&str> = why.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let Some(place) = lines.first().and_then(|l| l.strip_prefix("TOML parse error at line ")) else {
        return cut(&lines.join(" "), MOST_WORDS);
    };
    let line = place.split(',').next().unwrap_or(place);
    // the excerpt has a bar in front of it
    let reason: Vec<&str> = lines.iter().skip(1).filter(|l| !l.starts_with('|') && !l.split_once('|').is_some_and(|(n, _)| n.trim().parse::<u32>().is_ok())).copied().collect();
    let reason = reason.join(" ");
    // every name there is would fill the card
    let reason = reason.split(", expected one of").next().unwrap_or_default();
    if reason.is_empty() { format!("Line {line} cannot be read.") } else { format!("Line {line}: {}", cut(reason, MOST_WORDS)) }
}

impl Trouble {
    fn file(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    /// The notification's first line and its text.
    pub fn words(&self) -> (String, String) {
        if self.refused {
            let body = format!("{}\nThe settings from before stay in use.", sentence(&self.why));
            return (format!("{} has a mistake in it", self.file()), body);
        }
        let entries: Vec<&str> = self.why.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let mut body: Vec<String> = entries.iter().take(MOST_NAMED).map(|e| cut(e, MOST_WORDS)).collect();
        if entries.len() > MOST_NAMED {
            body.push(format!("And {} more.", entries.len() - MOST_NAMED));
        }
        (format!("A part of {} is not used", self.file()), body.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYNTAX: &str = "refused\n/home/a/.config/zohara/compositor.toml\nTOML parse error at line 3, column 9\n  |\n3 | scale = \n  |         ^\ninvalid string\nexpected `\"`, `'`\n";

    #[test]
    fn a_mistake_names_its_line() {
        let t = parse(SYNTAX).unwrap();
        assert!(t.refused);
        let (title, body) = t.words();
        assert_eq!(title, "compositor.toml has a mistake in it");
        assert_eq!(body, "Line 3: invalid string expected `\"`, `'`\nThe settings from before stay in use.");
    }

    #[test]
    fn an_unknown_name_does_not_list_every_known_one() {
        let why = "TOML parse error at line 2, column 1\n  |\n2 | scle = 1\n  | ^^^^\nunknown field `scle`, expected one of `a`, `b`";
        assert_eq!(sentence(why), "Line 2: unknown field `scle`");
        assert_eq!(sentence("TOML parse error at line 7, column 1"), "Line 7 cannot be read.");
        assert_eq!(sentence("TOML parse error: TOML parse error at line 7, column 1"), "Line 7 cannot be read.");
        assert_eq!(sentence("display.scale must be 1 to 3 in steps of 0.25"), "display.scale must be 1 to 3 in steps of 0.25");
        assert_eq!(sentence(&"x".repeat(500)).chars().count(), MOST_WORDS + 1);
    }

    #[test]
    fn entries_left_out_are_counted() {
        let t = parse("partly\n/a/compositor.toml\none\ntwo\nthree\nfour\nfive\n").unwrap();
        let (title, body) = t.words();
        assert_eq!(title, "A part of compositor.toml is not used");
        assert_eq!(body, "one\ntwo\nthree\nAnd 2 more.");
    }

    #[test]
    fn nothing_and_nonsense_are_no_trouble() {
        for text in ["", "\n", "refused\n", "refused\n/a\n", "refused\nrel\nwhy\n", "fine\n/a\nwhy\n"] {
            assert_eq!(parse(text), None, "{text:?}");
        }
    }
}
