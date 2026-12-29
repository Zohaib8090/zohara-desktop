//! `[window_rules]`: how a program's new windows start. An entry is either a place (`"left"`) or a table with the
//! keys below. A bad entry is named in the log and left out; the rest of the file still applies.
//!
//! ```toml
//! [window_rules]
//! "org.kde.dolphin" = "maximised"
//! "foot" = { title = "scratch*", size = [800, 500], center = true }
//! "x*" = { start = "left", title = "*term*" }        # patterns: * any text, ? one character
//! "keys" = { app_id = "org.keepassxc.*", hide_from_capture = true, above = true, desktop = 2, screen = "DP-1" }
//! "notes" = { below = true }                          # stays behind the other windows; not together with above
//! "*" = { title = "*bank*", hide_from_capture = true }   # the name on the left is the program: "*" is any
//! "mpv" = { opacity = 0.9, corner_radius = 0, animation = false, idle_inhibit = "fullscreen", on_all_desktops = true }
//! "gimp" = { keep_aspect = true, no_border = true }   # resized in its proportions; no title bar, border or shadow from us
//! "clock" = { pip = true }                            # opens small in a corner, above the others, on all desktops
//! ```
//!
//! `shadow = false` leaves the shadow of a frame of ours out, `shadow = true` draws it also when the settings switch
//! shadows off. `blur = false` is accepted and changes nothing: this compositor draws none.

use crate::{config::Start, desktops::MOST};

/// A rule's text (program or title pattern) is no longer than a title may be.
const MOST_TEXT: usize = 255;
/// How much of a title or app id is matched: more than the rule's own text, so that what is at the end of a long title
/// is still found.
const MOST_MATCHED: usize = 4096;
/// The longest side a rule may ask for, and the furthest it may place a window from the screen's edge.
const MOST_SIDE: i64 = 16_384;

/// Keys a table may hold. Others are named in the log.
const KEYS: &[&str] = &[
    "app_id", "title", "start", "size", "position", "center", "desktop", "screen", "opacity", "blur", "shadow", "animation",
    "corner_radius", "above", "below", "on_all_desktops", "idle_inhibit", "hide_from_capture", "keep_aspect", "no_border", "pip",
];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rule {
    /// A pattern over the program's app id: exact text unless it has `*` or `?`.
    pub app_id: String,
    /// A pattern over the window's title; `None` matches any title.
    pub title: Option<String>,
    pub start: Option<Start>,
    /// Size in points, kept to the screen when applied.
    pub size: Option<(i32, i32)>,
    /// Place of the top left corner, from the top left of the usable screen area.
    pub position: Option<(i32, i32)>,
    pub center: bool,
    /// The desktop it opens on, counted from 0.
    pub desktop: Option<usize>,
    /// The connector of a screen, or its make, model and serial.
    pub screen: Option<String>,
    pub opacity: Option<f32>,
    /// `Some(false)`: no arriving, leaving or stretching pictures.
    pub animation: Option<bool>,
    pub corner_radius: Option<u8>,
    pub above: bool,
    /// Kept behind the other windows.
    pub below: bool,
    /// Whether a frame of ours throws a shadow; `None`: as the settings say.
    pub shadow: Option<bool>,
    pub on_all_desktops: bool,
    /// The screen stays on while this window is full screen.
    pub awake_fullscreen: bool,
    /// Kept out of screenshots and recordings.
    pub hide_from_capture: bool,
    /// Resized in its proportions, whichever keys are held.
    pub keep_aspect: bool,
    /// No title bar, border or shadow from the compositor: the program draws its own.
    pub no_border: bool,
    /// Opens small in a corner, above the others and on all desktops (`pip`).
    pub pip: bool,
}

impl Rule {
    /// Whether this rule is for a window with that app id and title.
    pub fn matches(&self, app_id: &str, title: &str) -> bool {
        glob(&self.app_id, app_id) && self.title.as_deref().is_none_or(|p| glob(p, title))
    }

    /// Smaller goes first: an exact app id before a pattern, and among those one that also names a title first.
    pub fn rank(&self) -> (bool, bool) {
        (self.app_id.contains(['*', '?']), self.title.is_none())
    }
}

/// Reads one `[window_rules]` entry. `key` is the app id pattern. Errors name the problem in words.
pub fn parse(key: &str, value: &toml::Value) -> Result<Rule, String> {
    if !text_ok(key) {
        return Err(format!("the app id \"{}\" is empty, too long or odd", short(key)));
    }
    if let Some(name) = value.as_str() {
        return Ok(Rule { app_id: key.into(), start: Some(start_named(name)?), ..Rule::default() });
    }
    let table = value.as_table().ok_or("a rule is a place such as \"left\" or a table of keys")?;
    if let Some(bad) = table.keys().find(|k| !KEYS.contains(&k.as_str())) {
        return Err(format!("\"{}\" is not a rule key", short(bad)));
    }
    let mut rule = Rule { app_id: key.into(), ..Rule::default() };
    if let Some(v) = table.get("app_id") {
        let id = v.as_str().filter(|s| text_ok(s)).ok_or("app_id is text of 1 to 255 characters")?;
        rule.app_id = id.into();
    }
    if let Some(v) = table.get("title") {
        let t = v.as_str().filter(|s| text_ok(s)).ok_or("title is text of 1 to 255 characters")?;
        rule.title = Some(t.into());
    }
    if let Some(v) = table.get("start") {
        rule.start = Some(start_named(v.as_str().unwrap_or_default())?);
    }
    if let Some(v) = table.get("size") {
        rule.size = Some(pair(v, "size", 1)?);
    }
    if let Some(v) = table.get("position") {
        rule.position = Some(pair(v, "position", -MOST_SIDE)?);
    }
    let yes = |name: &str| match table.get(name) {
        Some(v) => v.as_bool().ok_or_else(|| format!("{name} is true or false")).map(Some),
        None => Ok(None),
    };
    rule.center = yes("center")?.unwrap_or(false);
    rule.above = yes("above")?.unwrap_or(false);
    rule.below = yes("below")?.unwrap_or(false);
    rule.shadow = yes("shadow")?;
    rule.on_all_desktops = yes("on_all_desktops")?.unwrap_or(false);
    rule.hide_from_capture = yes("hide_from_capture")?.unwrap_or(false);
    rule.keep_aspect = yes("keep_aspect")?.unwrap_or(false);
    rule.no_border = yes("no_border")?.unwrap_or(false);
    rule.pip = yes("pip")?.unwrap_or(false);
    rule.animation = yes("animation")?;
    // nothing to change: none is drawn
    yes("blur")?;
    if let Some(v) = table.get("desktop") {
        let n = v.as_integer().filter(|n| (1..=MOST as i64).contains(n));
        rule.desktop = Some(n.ok_or_else(|| format!("desktop is 1 to {MOST}"))? as usize - 1);
    }
    if let Some(v) = table.get("screen") {
        let s = v.as_str().filter(|s| text_ok(s)).ok_or("screen is a connector such as \"DP-1\", or make model serial")?;
        rule.screen = Some(s.into());
    }
    if let Some(v) = table.get("opacity") {
        let n = v.as_float().or_else(|| v.as_integer().map(|n| n as f64)).filter(|n| (0.2..=1.0).contains(n));
        rule.opacity = Some(n.ok_or("opacity is 0.2 to 1")? as f32);
    }
    if let Some(v) = table.get("corner_radius") {
        let n = v.as_integer().filter(|n| (0..=24).contains(n));
        rule.corner_radius = Some(n.ok_or("corner_radius is 0 to 24")? as u8);
    }
    if let Some(v) = table.get("idle_inhibit") {
        rule.awake_fullscreen = v.as_str() == Some("fullscreen");
        if !rule.awake_fullscreen {
            return Err("idle_inhibit is \"fullscreen\"".into());
        }
    }
    if rule.above && rule.below {
        return Err("above and below are not used together".into());
    }
    // a small window is above the others
    if rule.pip && rule.below {
        return Err("pip and below are not used together".into());
    }
    if rule.center && rule.position.is_some() {
        return Err("center and position are not used together".into());
    }
    if rule.start.is_some() && (rule.size.is_some() || rule.position.is_some() || rule.center) {
        return Err("start is not used with size, position or center".into());
    }
    if table.keys().all(|k| k == "app_id" || k == "title") {
        return Err("the rule sets nothing".into());
    }
    Ok(rule)
}

/// Keeps a requested size to the area it goes on: never bigger than it, never smaller than a point.
pub fn fit_size(want: (i32, i32), area: (i32, i32)) -> (i32, i32) {
    (want.0.clamp(1, area.0.max(1)), want.1.clamp(1, area.1.max(1)))
}

/// Keeps a window of `size` wholly inside an area of `area` size, at `at` from its top left corner. `center` puts it
/// in the middle. One bigger than the area starts at its top left corner, so that its title bar can be reached.
pub fn place(at: (i32, i32), size: (i32, i32), area: (i32, i32), center: bool) -> (i32, i32) {
    let x = if center { ((area.0 - size.0) / 2).max(0) } else { at.0.clamp(0, (area.0 - size.0).max(0)) };
    let y = if center { ((area.1 - size.1) / 2).max(0) } else { at.1.clamp(0, (area.1 - size.1).max(0)) };
    (x, y)
}

fn start_named(name: &str) -> Result<Start, String> {
    match name {
        "maximised" => Ok(Start::Maximised),
        "left" => Ok(Start::Left),
        "right" => Ok(Start::Right),
        _ => Err(format!("start is \"maximised\", \"left\" or \"right\", not \"{}\"", short(name))),
    }
}

fn pair(v: &toml::Value, name: &str, low: i64) -> Result<(i32, i32), String> {
    let bad = || format!("{name} is two whole numbers, like [800, 500] ({low} to {MOST_SIDE})");
    let items = v.as_array().filter(|a| a.len() == 2).ok_or_else(bad)?;
    let mut out = [0i32; 2];
    for (slot, item) in out.iter_mut().zip(items) {
        let n = item.as_integer().filter(|n| (low..=MOST_SIDE).contains(n)).ok_or_else(bad)?;
        *slot = n as i32;
    }
    Ok((out[0], out[1]))
}

fn text_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= MOST_TEXT && !s.chars().any(char::is_control)
}

/// The text as far as the log needs it: bounded, with control characters shown as dots.
pub fn short(s: &str) -> String {
    s.chars().take(40).map(|c| if c.is_control() { '.' } else { c }).collect()
}

/// Whether `text` matches `pattern`, where `*` is any run of characters and `?` is one character. Nothing else is
/// special. Both are bounded (`MOST_TEXT`, `MOST_MATCHED`), so the work stays small.
pub fn glob(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().take(MOST_TEXT).collect();
    let t: Vec<char> = text.chars().take(MOST_MATCHED).collect();
    let (mut pi, mut ti) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) && p[pi] != '*' {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ti));
            pi += 1;
        } else if let Some((sp, st)) = star {
            pi = sp + 1;
            ti = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(text: &str) -> toml::Value {
        toml::from_str::<toml::Table>(&format!("v = {text}")).unwrap()["v"].clone()
    }

    #[test]
    fn glob_matches_stars_and_marks() {
        assert!(glob("org.kde.dolphin", "org.kde.dolphin"));
        assert!(!glob("org.kde.dolphin", "org.kde.dolphins"));
        assert!(glob("org.*", "org.kde.dolphin"));
        assert!(glob("*", ""));
        assert!(glob("*.term?nal", "x.terminal"));
        assert!(!glob("a?c", "ac"));
        assert!(glob("a**b", "ab"));
        assert!(glob("*scratch*", "my scratch pad"));
        assert!(!glob("*scratch", "scratch pad"));
        assert!(glob("", ""));
        assert!(!glob("", "x"));
    }

    #[test]
    fn string_form_is_a_start() {
        let r = parse("org.kde.dolphin", &table("\"maximised\"")).unwrap();
        assert_eq!(r.app_id, "org.kde.dolphin");
        assert_eq!(r.start, Some(Start::Maximised));
        assert!(r.matches("org.kde.dolphin", ""));
        assert!(!r.matches("org.kde.dolphin2", ""));
    }

    #[test]
    fn table_form_matches_by_title_too() {
        let r = parse("foot", &table("{ title = \"scratch*\", size = [800, 500], center = true }")).unwrap();
        assert_eq!(r.size, Some((800, 500)));
        assert!(r.center);
        assert!(r.matches("foot", "scratch one"));
        assert!(!r.matches("foot", "shell"));
    }

    #[test]
    fn bad_entries_are_named() {
        for text in [
            "\"floating\"",
            "{ exec = \"rm\" }",
            "{ opacity = 0.1 }",
            "{ opacity = 2 }",
            "{ corner_radius = 25 }",
            "{ desktop = 0 }",
            "{ desktop = 17 }",
            "{ idle_inhibit = \"always\" }",
            "{ hide_from_capture = \"yes\" }",
            "{ keep_aspect = 1 }",
            "{ no_border = \"true\" }",
            "{ screen = \"\" }",
            "{ above = true, below = true }",
            "{ pip = true, below = true }",
            "{ shadow = 1 }",
            "{ app_id = \"foot\" }",
            "{ size = [0, 10] }",
            "{ size = [800] }",
            "{ position = [1, \"a\"] }",
            "{ center = true, position = [1, 2] }",
            "{ start = \"left\", size = [800, 500] }",
            "{ title = \"\" }",
            "{ }",
            "3",
        ] {
            assert!(parse("foot", &table(text)).is_err(), "{text} should be refused");
        }
        assert!(parse("", &table("\"left\"")).is_err());
        assert_eq!(parse("foot", &table("{ size = [800, 500], position = [1, 2] }")).unwrap().position, Some((1, 2)));
    }

    #[test]
    fn every_key_is_read() {
        let r = parse(
            "x",
            &table("{ desktop = 2, screen = \"DP-1\", opacity = 0.5, blur = false, shadow = false, animation = false, corner_radius = 0, above = true, on_all_desktops = true, idle_inhibit = \"fullscreen\", hide_from_capture = true }"),
        )
        .unwrap();
        assert_eq!((r.desktop, r.screen.as_deref(), r.opacity), (Some(1), Some("DP-1"), Some(0.5)));
        assert_eq!((r.animation, r.corner_radius, r.shadow), (Some(false), Some(0), Some(false)));
        assert!(!r.below);
        assert!(parse("x", &table("{ below = true }")).unwrap().below);
        assert_eq!(parse("x", &table("{ below = true }")).unwrap().shadow, None, "as the settings say");
        assert!(r.above && r.on_all_desktops && r.awake_fullscreen && r.hide_from_capture);
        let r = parse("x", &table("{ keep_aspect = true, no_border = true }")).unwrap();
        assert!(r.keep_aspect && r.no_border);
        assert!(!parse("x", &table("{ title = \"a\", size = [1, 1] }")).unwrap().no_border, "off unless set");
        assert_eq!(parse("x", &table("{ opacity = 1 }")).unwrap().opacity, Some(1.0));
        assert!(parse("x", &table("{ pip = true }")).unwrap().pip);
        assert!(parse("x", &table("{ center = true }")).unwrap().center, "no size needed");
    }

    #[test]
    fn the_end_of_a_long_title_is_matched() {
        let title = format!("{} - Private", "x".repeat(600));
        assert!(glob("*Private", &title));
    }

    #[test]
    fn the_more_exact_rule_goes_first() {
        let any = parse("*", &table("\"left\"")).unwrap();
        let foot = parse("foot", &table("\"left\"")).unwrap();
        let titled = parse("z", &table("{ app_id = \"foot\", title = \"a\", above = true }")).unwrap();
        assert!(titled.rank() < foot.rank() && foot.rank() < any.rank());
    }

    #[test]
    fn size_and_place_stay_on_the_screen() {
        assert_eq!(fit_size((5000, 10), (1280, 800)), (1280, 10));
        assert_eq!(place((-50, 2000), (300, 200), (1280, 800), false), (0, 600));
        assert_eq!(place((0, 0), (300, 200), (1280, 800), true), (490, 300));
        assert_eq!(place((0, 0), (900, 900), (1280, 690), true), (190, 0), "the title bar stays on the screen");
    }
}
