//! The body's markup, as the specification allows it: bold, italic and links. A body is read into runs of plain text
//! with a style each, and the markup shown is written anew from those runs with everything escaped: nothing the program
//! wrote reaches the screen as markup. Other HTML tags are dropped (their text stays), and what is not a tag is text.
//! A link is kept only for `http` and `https`; it is opened by a click and by nothing else.

use crate::clean;

/// No more of a body than this is looked at.
const MOST_READ: usize = 16 * 1024;
/// The longest a tag may be to be read as one.
const MOST_TAG: usize = 2200;
const MOST_LINK: usize = 2048;
/// The most changes of style in a body; the rest is plain. Each run keeps its own copy of its link.
const MOST_RUNS: usize = 64;

/// Tags that are dropped or acted on. Any other `<word>` is left as text: `Vec<String>` and `<user@host>` are not HTML.
const TAGS: &[&str] = &[
    "a",
    "abbr",
    "b",
    "big",
    "blockquote",
    "body",
    "br",
    "center",
    "code",
    "div",
    "em",
    "font",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "hr",
    "html",
    "i",
    "img",
    "kbd",
    "li",
    "link",
    "mark",
    "meta",
    "ol",
    "p",
    "pre",
    "q",
    "s",
    "script",
    "small",
    "span",
    "strike",
    "strong",
    "style",
    "sub",
    "sup",
    "table",
    "td",
    "th",
    "tr",
    "tt",
    "u",
    "ul",
];

/// Some text in one style.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub link: Option<String>,
}

/// An address that may be opened: `http` or `https`, with nothing in it that hides what it is.
pub fn web_link(url: &str) -> Option<&str> {
    let start = ["https://", "http://"].into_iter().find(|s| {
        url.as_bytes()
            .get(..s.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(s.as_bytes()))
    })?;
    let ok = url.len() > start.len()
        && url.len() <= MOST_LINK
        && !url[start.len()..].starts_with('/')
        && !url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || clean::turns_direction(c));
    ok.then_some(url)
}

/// `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;` and `&#N;` at the start of `text`: the character and the bytes it took.
fn entity(text: &str) -> Option<(char, usize)> {
    let end = text.bytes().take(12).position(|b| b == b';')?;
    let c = match text.get(1..end)? {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        name => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)?
        }
    };
    Some((c, end + 1))
}

fn decoded(mut text: &str) -> String {
    let mut out = String::new();
    while let Some(c) = text.chars().next() {
        let (c, taken) = (c == '&')
            .then(|| entity(text))
            .flatten()
            .unwrap_or((c, c.len_utf8()));
        out.push(c);
        text = &text[taken..];
    }
    out
}

struct Tag<'a> {
    closing: bool,
    name: String,
    attributes: &'a str,
    /// Bytes from `<` to `>`.
    length: usize,
}

/// The tag at the start of `text`, when it is one we know.
fn tag(text: &str) -> Option<Tag<'_>> {
    let mut end = None;
    let mut quote = None;
    for (at, c) in text.char_indices().skip(1) {
        if at > MOST_TAG {
            break;
        }
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => {
                end = Some(at);
                break;
            }
            (None, '<') => break,
            _ => {}
        }
    }
    let end = end?;
    let inner = &text[1..end];
    let (closing, inner) = inner
        .strip_prefix('/')
        .map_or((false, inner), |rest| (true, rest));
    let stop = inner
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(inner.len());
    let (name, attributes) = inner.split_at(stop);
    if !attributes.is_empty() && !attributes.starts_with(|c: char| c.is_whitespace() || c == '/') {
        return None;
    }
    let name = name.to_ascii_lowercase();
    TAGS.contains(&name.as_str()).then_some(Tag {
        closing,
        name,
        attributes,
        length: end + 1,
    })
}

/// The value of the attribute `wanted`, entities read.
fn attribute(mut rest: &str, wanted: &str) -> Option<String> {
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        let stop = rest
            .find(|c: char| c.is_whitespace() || c == '=' || c == '/')
            .unwrap_or(rest.len());
        if stop == 0 {
            return None;
        }
        let (name, after) = rest.split_at(stop);
        rest = after.trim_start();
        let Some(after) = rest.strip_prefix('=') else {
            continue;
        };
        let after = after.trim_start();
        let (value, left) = match after.chars().next() {
            Some(q @ ('"' | '\'')) => after[1..].split_once(q)?,
            _ => after.split_at(after.find(char::is_whitespace).unwrap_or(after.len())),
        };
        if name.eq_ignore_ascii_case(wanted) {
            return Some(decoded(value));
        }
        rest = left;
    }
}

/// Collects the characters into runs, cleaned as `clean::block` cleans them.
struct Builder {
    runs: Vec<Run>,
    length: usize,
    max: usize,
    lines: usize,
    cut: bool,
    style: Run,
}

impl Builder {
    fn push(&mut self, c: char) {
        if clean::turns_direction(c) || self.cut {
            return;
        }
        let c = match c {
            '\n' | '\u{2028}' | '\u{2029}' => {
                if self.lines >= clean::BODY_LINES {
                    ' '
                } else {
                    self.lines += 1;
                    '\n'
                }
            }
            c if c.is_control() => ' ',
            c => c,
        };
        // nothing but space at the start
        if self.length == 0 && c.is_whitespace() {
            return;
        }
        if self.length == self.max {
            self.cut = true;
            if let Some(last) = self.runs.last_mut() {
                last.text.pop();
                last.text.push('…');
            }
            return;
        }
        self.length += 1;
        let plain = Run::default();
        let style = if self.runs.len() < MOST_RUNS { &self.style } else { &plain };
        match self.runs.last_mut() {
            Some(last) if (last.bold, last.italic, &last.link) == (style.bold, style.italic, &style.link) => {
                last.text.push(c);
            }
            _ => self.runs.push(Run {
                text: c.into(),
                ..style.clone()
            }),
        }
    }

    fn finish(mut self) -> Vec<Run> {
        while let Some(last) = self.runs.last_mut() {
            last.text.truncate(last.text.trim_end().len());
            if !last.text.is_empty() {
                break;
            }
            self.runs.pop();
        }
        self.runs
    }
}

/// Reads a body into at most `max` characters of styled text.
pub fn body(text: &str, max: usize) -> Vec<Run> {
    let mut end = text.len().min(MOST_READ);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut text = &text[..end];
    let mut out = Builder {
        runs: Vec::new(),
        length: 0,
        max,
        lines: 1,
        cut: false,
        style: Run::default(),
    };
    let (mut bold, mut italic) = (0u32, 0u32);
    while let Some(c) = text.chars().next() {
        let mut taken = c.len_utf8();
        if c == '<'
            && let Some(tag) = tag(text)
        {
            taken = tag.length;
            let step = |count: u32| {
                if tag.closing {
                    count.saturating_sub(1)
                } else {
                    count.saturating_add(1)
                }
            };
            match tag.name.as_str() {
                "b" => bold = step(bold),
                "i" => italic = step(italic),
                "a" => {
                    out.style.link = (!tag.closing)
                        .then(|| attribute(tag.attributes, "href"))
                        .flatten()
                        .and_then(|url| web_link(&url).map(str::to_owned));
                }
                "br" => out.push('\n'),
                "img" => {
                    for c in attribute(tag.attributes, "alt").unwrap_or_default().chars() {
                        out.push(c);
                    }
                }
                _ => {}
            }
            (out.style.bold, out.style.italic) = (bold > 0, italic > 0);
        } else if c == '&'
            && let Some((c, length)) = entity(text)
        {
            taken = length;
            out.push(c);
        } else {
            out.push(c);
        }
        text = &text[taken..];
    }
    out.finish()
}

/// The text without its styles.
pub fn plain(runs: &[Run]) -> String {
    runs.iter().map(|r| r.text.as_str()).collect()
}

/// The markup a label shows. With `one_line` the line breaks are spaces (a label limits the lines of each paragraph,
/// so a collapsed body is one). A link's tooltip is its address: its words may say something else.
pub fn markup(runs: &[Run], one_line: bool) -> String {
    let mut out = String::new();
    let mut open: Option<&str> = None;
    for run in runs {
        if run.link.as_deref() != open {
            if open.is_some() {
                out.push_str("</a>");
            }
            open = run.link.as_deref();
            if let Some(url) = open {
                let url = glib::markup_escape_text(url);
                out.push_str(&format!("<a href=\"{url}\" title=\"{url}\">"));
            }
        }
        let text = if one_line {
            run.text.replace('\n', " ")
        } else {
            run.text.clone()
        };
        if run.bold {
            out.push_str("<b>");
        }
        if run.italic {
            out.push_str("<i>");
        }
        out.push_str(&glib::markup_escape_text(&text));
        if run.italic {
            out.push_str("</i>");
        }
        if run.bold {
            out.push_str("</b>");
        }
    }
    if open.is_some() {
        out.push_str("</a>");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str) -> String {
        markup(&body(text, clean::BODY), false)
    }

    #[test]
    fn many_changes_of_style_in_a_long_link_are_bounded() {
        let link = format!("<a href=\"https://example.org/{}\">{}</a>", "a".repeat(2000), "x<b>y</b>".repeat(600));
        let runs = body(&link, clean::BODY);
        assert!(runs.len() <= MOST_RUNS + 1, "{}", runs.len());
        let kept: usize = runs.iter().map(|r| r.text.chars().count()).sum();
        assert_eq!(kept, clean::BODY, "the words stay");
    }

    #[test]
    fn bold_italic_and_web_links_are_kept() {
        assert_eq!(
            shown("a <b>bold <i>both</i></b> end"),
            "a <b>bold </b><b><i>both</i></b> end"
        );
        assert_eq!(
            shown("<a href=\"https://example.org/?a=1&amp;b=2\">see</a> it"),
            "<a href=\"https://example.org/?a=1&amp;b=2\" title=\"https://example.org/?a=1&amp;b=2\">see</a> it"
        );
        assert_eq!(
            shown("<A HREF='HTTP://x.org'><b>X</b> y</A>"),
            "<a href=\"HTTP://x.org\" title=\"HTTP://x.org\"><b>X</b> y</a>"
        );
    }

    #[test]
    fn other_links_keep_only_their_words() {
        for url in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "smb://host/x",
            "data:text/html,x",
            " https://x.org",
            "https://",
            "https:///etc",
            "https://a b",
            "https://x.org/\u{202e}",
            "//x.org",
            "éééééééé",
        ] {
            assert_eq!(shown(&format!("<a href=\"{url}\">w</a>")), "w", "{url}");
        }
        assert_eq!(shown("<a data-href=\"https://x.org\">w</a>"), "w");
        assert_eq!(shown("<a title='href=https://x.org'>w</a>"), "w");
        assert_eq!(
            shown("<a href=\"https://x.org\"/a>w"),
            "<a href=\"https://x.org\" title=\"https://x.org\">w</a>"
        );
    }

    #[test]
    fn an_address_outside_ascii_is_a_link_too() {
        assert_eq!(web_link("http://ü.example/é"), Some("http://ü.example/é"));
        assert_eq!(web_link("http:/é"), None);
    }

    #[test]
    fn other_markup_goes_and_what_is_not_markup_is_escaped() {
        assert_eq!(
            shown("<span size=\"99999\">big</span><u>u</u><br>next"),
            "bigu\nnext"
        );
        assert_eq!(
            shown("<img src=\"file:///x\" alt=\"a picture\">"),
            "a picture"
        );
        assert_eq!(
            shown("Vec<String> <john@host> 1 < 2 & 3"),
            "Vec&lt;String&gt; &lt;john@host&gt; 1 &lt; 2 &amp; 3"
        );
        // written as an entity, a tag is only its characters
        assert_eq!(shown("&lt;b&gt;no&lt;/b&gt;"), "&lt;b&gt;no&lt;/b&gt;");
        assert_eq!(shown("<b>never closed"), "<b>never closed</b>");
        assert_eq!(shown("</b></i></a>stray"), "stray");
        assert_eq!(shown("<b"), "&lt;b");
    }

    #[test]
    fn the_text_is_cleaned_and_cut_as_plain_text_is() {
        assert_eq!(
            plain(&body("  one\r\ntwo&#x202e;\u{2067}&#0; ", 50)),
            "one \ntwo"
        );
        assert_eq!(
            plain(&body(&"x\n".repeat(100), 500)).matches('\n').count(),
            clean::BODY_LINES - 1
        );
        let long = plain(&body(&format!("<b>{}</b>", "é".repeat(5000)), clean::BODY));
        assert_eq!(long.chars().count(), clean::BODY);
        assert!(long.ends_with('…'));
        assert_eq!(plain(&body(&"<".repeat(50_000), 5)), "<<<<…");
        assert_eq!(markup(&body("a\nb", 9), true), "a b");
    }
}
