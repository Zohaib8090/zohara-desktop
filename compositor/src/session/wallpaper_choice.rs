//! Which picture goes on which screen, and how it lies there: from the settings file (`[appearance]` for every screen,
//! `[wallpapers."HDMI-A-1"]` for one), or chosen by hand in the shell's wallpaper window (`zohara-shell --wallpaper`).
//!
//! What was chosen by hand is kept in `zohara/wallpaper.toml` under `XDG_STATE_HOME` (else `~/.local/state`), as the text
//! size is: it holds while the settings file says the same about wallpapers, and a changed settings file wins. The
//! settings file is never written. A damaged or hostile file is ignored.

use std::{collections::BTreeMap, ffi::OsString, fs, path::{Path, PathBuf}};

use serde::{Deserialize, Serialize};

use crate::wallpaper_fit::{Fit, colour};

/// Largest file that is read; a bigger one is ignored.
const FILE_LEN: u64 = 128 * 1024;
/// More screens than anyone has.
pub const MOST_SCREENS: usize = 16;
/// The longest path taken, in bytes.
const MOST_PATH: usize = 4096;

/// What is said for a screen; what is left out comes from the next place that says it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Choice {
    /// A PNG or JPEG file, a `file:` address, or a Plasma wallpaper folder. Empty is as if it were left out.
    pub picture: Option<String>,
    pub fit: Option<Fit>,
    /// `#rrggbb`: the colour where the picture does not reach.
    pub colour: Option<String>,
}

impl Choice {
    /// Says what is wrong with it, if something is.
    pub fn checked(&self, of: &str) -> Result<(), String> {
        if self.colour.as_deref().is_some_and(|c| colour(c).is_none()) {
            return Err(format!("{of}colour must be like \"#102030\""));
        }
        Ok(())
    }

    fn picture(&self) -> Option<&str> {
        self.picture.as_deref().map(str::trim).filter(|p| !p.is_empty())
    }

    /// Takes over what `newer` says.
    fn take(&mut self, newer: Choice) {
        self.picture = newer.picture.or(self.picture.take());
        self.fit = newer.fit.or(self.fit);
        self.colour = newer.colour.or(self.colour.take());
    }
}

/// Wallpapers for every screen and for single ones, by connector or `Make Model Serial`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    pub every: Choice,
    pub screens: BTreeMap<String, Choice>,
}

impl Choices {
    fn of(&self, names: &[String]) -> Option<&Choice> {
        names.iter().find_map(|n| self.screens.get(n))
    }

    fn names_picture(&self, picture: &str) -> bool {
        std::iter::once(&self.every).chain(self.screens.values()).any(|c| c.picture() == Some(picture))
    }
}

/// What is chosen by hand once `picture` turns out to be unreadable. `before` is what was chosen until the request just
/// made, if one was; it is used up only when `hand` names the picture, since another unreadable one (the settings file's)
/// may come first. None: `hand` does not name the picture, so nothing changes. Else the new choice, and whether it is
/// to be kept for the next start: a picture just asked for is taken back and the choice before it stays. One chosen
/// earlier is only left out (its file may be back at the next start), so that the next picture in line is shown.
pub fn without(hand: Option<&Choices>, before: &mut Option<Option<Choices>>, picture: &str) -> Option<(Option<Choices>, bool)> {
    let hand = hand.filter(|h| h.names_picture(picture))?;
    match before.take() {
        Some(before) if !before.as_ref().is_some_and(|b| b.names_picture(picture)) => Some((before, true)),
        _ => {
            let mut left = hand.clone();
            for choice in std::iter::once(&mut left.every).chain(left.screens.values_mut()) {
                if choice.picture() == Some(picture) {
                    choice.picture = None;
                }
            }
            Some((Some(left), false))
        }
    }
}

/// What one screen shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
    pub picture: String,
    pub fit: Fit,
    pub colour: [u8; 3],
}

/// What a screen with these names shows. By hand comes before the settings, one screen before every screen, and `usual`
/// (the login script's picture) last. None: no picture at all.
pub fn wanted(names: &[String], hand: Option<&Choices>, settings: &Choices, usual: Option<&str>) -> Option<Wanted> {
    let order: Vec<&Choice> = [hand.and_then(|h| h.of(names)), hand.map(|h| &h.every), settings.of(names), Some(&settings.every)]
        .into_iter()
        .flatten()
        .collect();
    let picture = order.iter().find_map(|c| c.picture()).or(usual.map(str::trim).filter(|u| !u.is_empty()))?;
    Some(Wanted {
        picture: picture.to_owned(),
        fit: order.iter().find_map(|c| c.fit).unwrap_or_default(),
        colour: order.iter().find_map(|c| c.colour.as_deref().and_then(colour)).unwrap_or_default(),
    })
}

/// What the wallpaper window asks for, over the control socket.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// `wallpaper reset`: what was chosen by hand is dropped, and the settings file is followed again.
    Reset,
    /// `wallpaper SCREEN FIT PATH`: SCREEN is a connector, or `*` for every screen; FIT may be `-` and PATH empty to
    /// leave that as it is.
    Set { screen: Option<String>, fit: Option<Fit>, picture: Option<String> },
}

impl Ask {
    /// The words after `wallpaper `.
    pub fn parse(rest: &str) -> Option<Self> {
        let rest = rest.strip_suffix('\n').unwrap_or(rest);
        if rest.trim() == "reset" {
            return Some(Self::Reset);
        }
        let mut parts = rest.splitn(3, ' ');
        let (screen, fit, path) = (parts.next()?, parts.next()?, parts.next().unwrap_or_default());
        let plain = |s: &str| !s.is_empty() && s.len() <= 64 && !s.chars().any(char::is_control);
        if !plain(screen) {
            return None;
        }
        let fit = match fit {
            "-" => None,
            word => Some(Fit::from_word(word)?),
        };
        let picture = match path {
            "" => None,
            p if p.len() <= MOST_PATH && !p.chars().any(char::is_control) && (p.starts_with('/') || p.starts_with("file:///")) => Some(p.to_owned()),
            _ => return None,
        };
        if fit.is_none() && picture.is_none() {
            return None;
        }
        Some(Self::Set { screen: (screen != "*").then(|| screen.to_owned()), fit, picture })
    }
}

/// What was chosen by hand after `ask`. A choice for every screen takes the place of the ones for single screens.
pub fn after(hand: Option<Choices>, settings: &Choices, ask: Ask) -> Option<Choices> {
    let Ask::Set { screen, fit, picture } = ask else { return None };
    let mut hand = hand.unwrap_or_default();
    let newer = Choice { picture, fit, colour: None };
    match screen {
        None => {
            // also over the settings' single screens: the person said every screen
            for name in settings.screens.keys() {
                hand.screens.entry(name.clone()).or_default();
            }
            for one in hand.screens.values_mut() {
                one.take(newer.clone());
            }
            hand.every.take(newer);
        }
        Some(name) => {
            if hand.screens.len() < MOST_SCREENS || hand.screens.contains_key(&name) {
                hand.screens.entry(name).or_default().take(newer);
            }
        }
    }
    Some(hand)
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct File {
    chosen: Choices,
    /// What the settings file said of wallpapers when this was chosen.
    from: Choices,
}

/// The file's text for `chosen`, made with these settings.
pub fn encode(chosen: &Choices, settings: &Choices) -> Result<String, String> {
    toml::to_string(&File { chosen: chosen.clone(), from: settings.clone() }).map_err(|e| e.to_string())
}

/// What was chosen by hand, if the text holds it for these settings.
pub fn decode(text: &str, settings: &Choices) -> Option<Choices> {
    let file: File = toml::from_str(text).ok()?;
    let usable = file.chosen.screens.len() <= 2 * MOST_SCREENS && file.chosen.screens.values().chain([&file.chosen.every]).all(|c| c.checked("").is_ok());
    (usable && file.from == *settings).then_some(file.chosen)
}

/// Where the file is: under `XDG_STATE_HOME`, or else under `~/.local/state`. Relative paths are not used.
fn path_from(state: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let absolute = |p: &OsString| Some(PathBuf::from(p)).filter(|p| p.is_absolute());
    let dir = state.as_ref().and_then(absolute).or_else(|| home.as_ref().and_then(absolute).map(|h| h.join(".local/state")))?;
    Some(dir.join("zohara/wallpaper.toml"))
}

pub fn path() -> Option<PathBuf> {
    path_from(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"))
}

/// What was chosen by hand for these settings, if the file at `file` holds it.
pub fn recall(file: &Path, settings: &Choices) -> Option<Choices> {
    let usable = fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() <= FILE_LEN);
    if !usable {
        return None;
    }
    decode(&fs::read_to_string(file).ok()?, settings)
}

/// Keeps the choice for the next start, or takes the file away when there is none. The file is put in place whole.
pub fn remember(file: &Path, chosen: Option<&Choices>, settings: &Choices) -> Result<(), String> {
    let Some(chosen) = chosen else {
        let _ = fs::remove_file(file);
        return Ok(());
    };
    let text = encode(chosen, settings)?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let temporary = file.with_extension("toml.new");
    fs::write(&temporary, text).map_err(|e| e.to_string())?;
    fs::rename(&temporary, file).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(path: &str) -> Choice {
        Choice { picture: Some(path.into()), ..Choice::default() }
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|n| (*n).to_owned()).collect()
    }

    fn settings() -> Choices {
        Choices {
            every: Choice { picture: Some("/all.png".into()), fit: Some(Fit::Fit), colour: Some("#010203".into()) },
            screens: BTreeMap::from([("DP-1".to_owned(), picture("/one.png")), ("Dell X 7".to_owned(), Choice { fit: Some(Fit::Tile), ..Choice::default() })]),
        }
    }

    #[test]
    fn a_screens_own_words_come_first_and_the_rest_is_filled_in() {
        let s = settings();
        let one = wanted(&names(&["DP-1"]), None, &s, None).unwrap();
        assert_eq!(one, Wanted { picture: "/one.png".into(), fit: Fit::Fit, colour: [1, 2, 3] });
        let by_model = wanted(&names(&["HDMI-A-1", "Dell X 7"]), None, &s, None).unwrap();
        assert_eq!((by_model.picture.as_str(), by_model.fit), ("/all.png", Fit::Tile));
        assert_eq!(wanted(&names(&["eDP-1"]), None, &s, None).unwrap().picture, "/all.png");
    }

    #[test]
    fn the_login_scripts_picture_is_last_and_none_is_none() {
        let none = Choices::default();
        let usual = wanted(&names(&["DP-1"]), None, &none, Some(" /plasma.png ")).unwrap();
        assert_eq!(usual, Wanted { picture: "/plasma.png".into(), fit: Fit::Fill, colour: [0, 0, 0] });
        assert_eq!(wanted(&names(&["DP-1"]), None, &none, Some(" ")), None);
        let empty = Choices { every: picture("  "), ..Choices::default() };
        assert_eq!(wanted(&names(&["DP-1"]), None, &empty, Some("/plasma.png")).unwrap().picture, "/plasma.png", "an empty one is none");
    }

    #[test]
    fn a_picture_that_cannot_be_read_is_taken_back_or_left_out() {
        let chosen = |every: &str| Choices { every: picture(every), ..Choices::default() };
        let (good, bad) = (chosen("/good.png"), chosen("/bad.png"));
        // just asked for: what was chosen before stays, also when that was nothing
        assert_eq!(without(Some(&bad), &mut Some(Some(good.clone())), "/bad.png"), Some((Some(good.clone()), true)));
        assert_eq!(without(Some(&bad), &mut Some(None), "/bad.png"), Some((None, true)));
        // chosen earlier (the file is gone at the next start): left out, and the file of choices stays as it is
        let mut old = bad.clone();
        old.every.fit = Some(Fit::Tile);
        old.screens.insert("A".into(), picture("/bad.png"));
        old.screens.insert("B".into(), picture("/good.png"));
        let (left, keep) = without(Some(&old), &mut None, "/bad.png").expect("it names the picture");
        let left = left.expect("the rest stays");
        assert!(!keep && !left.names_picture("/bad.png"));
        assert_eq!((left.every.fit, left.screens["B"].picture()), (Some(Fit::Tile), Some("/good.png")));
        // the settings file's picture is not ours to take back, and leaves what was chosen before for the one that is
        let mut before = Some(Some(good.clone()));
        assert_eq!(without(Some(&bad), &mut before, "/settings.png"), None);
        assert_eq!(without(Some(&bad), &mut before, "/bad.png"), Some((Some(good.clone()), true)));
        assert_eq!(without(None, &mut None, "/bad.png"), None);
    }

    #[test]
    fn requests_are_read() {
        let set = |screen: Option<&str>, fit, picture: Option<&str>| Some(Ask::Set { screen: screen.map(str::to_owned), fit, picture: picture.map(str::to_owned) });
        assert_eq!(Ask::parse("reset\n"), Some(Ask::Reset));
        assert_eq!(Ask::parse("* fill /home/a/My Pictures/sea side.jpg"), set(None, Some(Fit::Fill), Some("/home/a/My Pictures/sea side.jpg")));
        assert_eq!(Ask::parse("HDMI-A-1 - file:///a%20b.png\n"), set(Some("HDMI-A-1"), None, Some("file:///a%20b.png")));
        assert_eq!(Ask::parse("DP-1 center "), set(Some("DP-1"), Some(Fit::Center), None));
        assert_eq!(Ask::parse("DP-1 center"), set(Some("DP-1"), Some(Fit::Center), None));
        for bad in ["", "*", "* -", "* - ", "* sideways /a.png", "* fill a.png", "* fill /a\u{7}.png", " fill /a.png"] {
            assert_eq!(Ask::parse(bad), None, "{bad:?}");
        }
        assert_eq!(Ask::parse(&format!("* fill /{}", "x".repeat(MOST_PATH))), None);
    }

    #[test]
    fn a_choice_by_hand_wins_for_one_screen_and_for_every_one() {
        let s = settings();
        let hand = after(None, &s, Ask::parse("eDP-1 - /mine.png").unwrap());
        let see = |hand: &Option<Choices>, screen: &str| wanted(&names(&[screen]), hand.as_ref(), &s, None).unwrap();
        assert_eq!((see(&hand, "eDP-1").picture.as_str(), see(&hand, "DP-1").picture.as_str()), ("/mine.png", "/one.png"));
        assert_eq!(see(&hand, "eDP-1").fit, Fit::Fit, "the settings' placement stays");
        // every screen: also the ones with a picture of their own
        let hand = after(hand, &s, Ask::parse("* stretch /new.png").unwrap());
        for screen in ["eDP-1", "DP-1", "HDMI-A-1"] {
            assert_eq!((see(&hand, screen).picture.as_str(), see(&hand, screen).fit), ("/new.png", Fit::Stretch), "{screen}");
        }
        assert_eq!(after(hand, &s, Ask::Reset), None);
    }

    #[test]
    fn it_comes_back_for_the_same_settings_only() {
        let s = settings();
        let hand = after(None, &s, Ask::parse("DP-1 tile /mine.png").unwrap()).unwrap();
        let text = encode(&hand, &s).unwrap();
        assert_eq!(decode(&text, &s), Some(hand));
        assert_eq!(decode(&text, &Choices::default()), None, "a changed settings file wins");
        assert_eq!(decode("not toml [[[", &s), None);
        assert_eq!(decode("[chosen.every]\ncolour = \"red\"\n", &Choices::default()), None);
    }

    #[test]
    fn the_file_is_written_whole_and_taken_away() {
        let dir = std::env::temp_dir().join(format!("zohara-wallpaper-{}", std::process::id()));
        let file = dir.join("deep/wallpaper.toml");
        let hand = Choices { every: picture("/a.png"), ..Choices::default() };
        remember(&file, Some(&hand), &settings()).unwrap();
        assert_eq!(recall(&file, &settings()), Some(hand));
        remember(&file, None, &settings()).unwrap();
        assert!(!file.exists() && recall(&file, &settings()).is_none());
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(path_from(Some("rel".into()), Some("/home/a".into())), Some(PathBuf::from("/home/a/.local/state/zohara/wallpaper.toml")));
    }
}
