//! Addresses the Start menu can open from what is typed: the person's own short words (quicklinks) and the search of
//! the web offered when nothing on the computer matches. Only web addresses are ever made here, so that a preset taken
//! from someone else cannot make the menu run anything.

/// An address longer than this is not opened.
const LONGEST: usize = 2000;
/// Words read from the list; the rest of a longer list is left alone.
const MOST: usize = 40;

/// A quicklink that what is typed asks for.
#[derive(Debug, PartialEq, Eq)]
pub struct Quicklink {
    pub word: String,
    /// What was typed after the word.
    pub rest: String,
    pub url: String,
}

fn web(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://")) && url.len() <= LONGEST && !url.contains(char::is_whitespace)
}

/// `text` as it may stand inside an address.
pub fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The first of `links` (`word=address`) whose word is the first word typed. `{q}` in the address stands for the rest;
/// an address with `{q}` needs a rest, and one without it is opened by the word alone.
pub fn quicklink(links: &[String], typed: &str) -> Option<Quicklink> {
    let typed = typed.trim();
    let (first, rest) = typed.split_once(char::is_whitespace).unwrap_or((typed, ""));
    let rest = rest.trim();
    links.iter().take(MOST).find_map(|link| {
        let (word, address) = link.split_once('=')?;
        let (word, address) = (word.trim(), address.trim());
        if word.is_empty() || !word.eq_ignore_ascii_case(first) || address.contains("{q}") == rest.is_empty() {
            return None;
        }
        let url = address.replace("{q}", &encode(rest));
        web(&url).then(|| Quicklink { word: word.to_owned(), rest: rest.to_owned(), url })
    })
}

/// The name a person reads and the address of a search of `typed` with `engine`; `None` for "off" or an unknown name.
pub fn search(engine: &str, typed: &str) -> Option<(&'static str, String)> {
    let (name, start) = match engine {
        "duckduckgo" => ("DuckDuckGo", "https://duckduckgo.com/?q="),
        "google" => ("Google", "https://www.google.com/search?q="),
        "bing" => ("Bing", "https://www.bing.com/search?q="),
        "brave" => ("Brave", "https://search.brave.com/search?q="),
        "startpage" => ("Startpage", "https://www.startpage.com/do/search?q="),
        _ => return None,
    };
    let typed = typed.trim();
    let url = format!("{start}{}", encode(typed));
    (!typed.is_empty() && url.len() <= LONGEST).then_some((name, url))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_of_ones_own_opens_its_address() {
        let links = [
            "broken".to_owned(),
            "yt=https://www.youtube.com/results?search_query={q}".to_owned(),
            "mail = https://mail.example.org/".to_owned(),
            "sh=file:///etc/passwd".to_owned(),
            "js=javascript:alert(1)".to_owned(),
        ];
        let found = quicklink(&links, "YT two cats & a dog").unwrap();
        assert_eq!(found.url, "https://www.youtube.com/results?search_query=two+cats+%26+a+dog");
        assert_eq!((found.word.as_str(), found.rest.as_str()), ("yt", "two cats & a dog"));
        assert_eq!(quicklink(&links, "mail").unwrap().url, "https://mail.example.org/");
        // an address that takes words needs them, one that takes none is not asked for with them
        assert_eq!(quicklink(&links, "yt"), None);
        assert_eq!(quicklink(&links, "mail box"), None);
        // only web addresses
        assert_eq!(quicklink(&links, "sh"), None);
        assert_eq!(quicklink(&links, "js"), None);
        assert_eq!(quicklink(&links, "other"), None);
    }

    #[test]
    fn the_web_is_searched_with_the_chosen_engine_only() {
        let (name, url) = search("duckduckgo", " héllo world ").unwrap();
        assert_eq!((name, url.as_str()), ("DuckDuckGo", "https://duckduckgo.com/?q=h%C3%A9llo+world"));
        assert_eq!(search("off", "cats"), None);
        assert_eq!(search("nonsense", "cats"), None);
        assert_eq!(search("google", "  "), None);
    }
}
