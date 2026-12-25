//! What the compositor asks when a program wants to show the screen (a call, a recording), and the shell's answer. The ask
//! comes over the shell's socket from the compositor alone, as a screenshot's report does (`screenshot.rs`); the texts in
//! it are the programs' own, and are cut short again here. The compositor's side is `session/share.rs`: the words match.

use crate::thumbs::valid_identifier;

/// The layer-shell name of the picker: the compositor leaves it out of pictures (`compositor/src/session/shots.rs`: the
/// same there).
pub const NAMESPACE: &str = "zohara-share";

const WORD: &str = "share";
const LONGEST_TEXT: usize = 100;
const LONGEST_NAME: usize = 64;

/// The Share button waits this long after the picker shows: a click or Enter meant for another window must not share.
pub const WAIT_MS: u64 = 600;

/// What can be shared: a screen by its name, a window by its capture identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Screen(String),
    Window(String),
}

/// One tile of the picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tile {
    pub source: Source,
    /// A window's title, or a screen's name.
    pub title: String,
    /// A window's program, or what the screen is ("Dell U2720Q 3840 x 2160").
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// Show the picker with these, and answer with this number.
    Pick { serial: u64, screens: Vec<Tile>, windows: Vec<Tile> },
    /// Nobody waits for the answer to this one any more.
    Close(u64),
}

fn text(raw: &str) -> String {
    raw.trim().chars().map(|c| if c.is_control() { ' ' } else { c }).take(LONGEST_TEXT).collect()
}

/// A connector's name as it can go back in an answer: one plain word.
fn plain_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= LONGEST_NAME && name.chars().all(|c| c.is_ascii_graphic())
}

impl Asked {
    /// From a line of the shell's socket, words with a zero byte between them: `share ask N`, then `screen NAME LABEL` and
    /// `window IDENTIFIER PROGRAM TITLE` for each; or `share close N`. `None` for anything else.
    pub fn from_line(line: &str) -> Option<Self> {
        let mut words = line.split('\0');
        if words.next()? != WORD {
            return None;
        }
        let ask = match words.next()? {
            "ask" => true,
            "close" => false,
            _ => return None,
        };
        let serial = words.next()?.parse().ok()?;
        if !ask {
            return words.next().is_none().then_some(Self::Close(serial));
        }
        let (mut screens, mut windows) = (Vec::new(), Vec::new());
        while let Some(kind) = words.next() {
            match kind {
                "screen" => {
                    let (name, label) = (words.next()?, words.next()?);
                    if plain_name(name) {
                        screens.push(Tile { source: Source::Screen(name.to_owned()), title: name.to_owned(), detail: text(label) });
                    }
                }
                "window" => {
                    let (ident, app, title) = (words.next()?, text(words.next()?), text(words.next()?));
                    if valid_identifier(ident) {
                        // a window without a title is called by its program
                        let title = if title.is_empty() { app.clone() } else { title };
                        windows.push(Tile { source: Source::Window(ident.to_owned()), title, detail: app });
                    }
                }
                _ => return None,
            }
        }
        Some(Self::Pick { serial, screens, windows })
    }
}

/// The answer to picker `serial`: what was chosen, or none.
pub fn answer_line(serial: u64, chosen: Option<&Source>) -> String {
    match chosen {
        Some(Source::Screen(name)) => format!("share-answer {serial} screen {name}"),
        Some(Source::Window(ident)) => format!("share-answer {serial} window {ident}"),
        None => format!("share-answer {serial} none"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ask_is_read_with_its_screens_and_windows() {
        let line = "share\0ask\x007\0screen\0eDP-1\0Laptop 1920 x 1080\0window\0ab12\0foot\0my\nshell\0window\0cd34\0mpv\0";
        let tile = |source, title: &str, detail: &str| Tile { source, title: title.into(), detail: detail.into() };
        let want = Asked::Pick {
            serial: 7,
            screens: vec![tile(Source::Screen("eDP-1".into()), "eDP-1", "Laptop 1920 x 1080")],
            windows: vec![tile(Source::Window("ab12".into()), "my shell", "foot"), tile(Source::Window("cd34".into()), "mpv", "mpv")],
        };
        assert_eq!(Asked::from_line(line), Some(want));
        assert_eq!(Asked::from_line("share\0close\x007"), Some(Asked::Close(7)));
    }

    #[test]
    fn what_is_not_an_ask_is_refused() {
        for bad in ["share", "share\0ask", "share\0ask\0x", "share\0open\x001", "share\0close\x001\x002", "share\0ask\x001\0screen\0a", "share\0ask\x001\0region\0a\0b", "toggle share"] {
            assert_eq!(Asked::from_line(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_source_that_cannot_go_in_an_answer_is_left_out_and_long_texts_are_cut() {
        let line = format!("share\0ask\x001\0screen\0a b\0x\0window\0../x\0p\0t\0window\0ok\0p\0{}", "y".repeat(500));
        let Some(Asked::Pick { screens, windows, .. }) = Asked::from_line(&line) else { panic!() };
        assert!(screens.is_empty());
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].title.len(), LONGEST_TEXT);
    }

    #[test]
    fn the_answer_is_one_line() {
        assert_eq!(answer_line(7, Some(&Source::Screen("eDP-1".into()))), "share-answer 7 screen eDP-1");
        assert_eq!(answer_line(7, Some(&Source::Window("ab12".into()))), "share-answer 7 window ab12");
        assert_eq!(answer_line(7, None), "share-answer 7 none");
    }
}
