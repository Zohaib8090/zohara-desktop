//! The shell's way to the compositor. Requests are one line each, a datagram to `$XDG_RUNTIME_DIR/zohara-control-$WAYLAND_DISPLAY`;
//! the compositor writes the night light state to `$XDG_RUNTIME_DIR/zohara-night-light-$WAYLAND_DISPLAY` and whether the screen is
//! locked to `zohara-locked-$WAYLAND_DISPLAY` (`on` or `off`), and the keyboard layouts to `zohara-layout-$WAYLAND_DISPLAY`
//! (three lines: the number of layouts, the two-letter mark, the full name), and the text size to `zohara-text-size-$WAYLAND_DISPLAY`
//! (the factor, then `set` or `default`). The words here match the compositor's `session/control.rs`.

use std::{
    fs,
    os::unix::net::UnixDatagram,
    path::{Path, PathBuf},
};

use shell_model::marks::{MOST_ATTENTION, MOST_NAME, shown_title};

/// `NAME-DISPLAY` in the runtime directory `dir`, for the compositor this shell runs in.
fn named(dir: &Path, name: &str, display: &str) -> Option<PathBuf> {
    let display = Path::new(display).file_name()?.to_str()?;
    Some(dir.join(format!("{name}-{display}")))
}

fn runtime_file(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")?;
    named(Path::new(&dir), name, &std::env::var("WAYLAND_DISPLAY").ok()?)
}

/// Whether the night light is on, as the compositor last wrote it. None when there is no compositor to say so.
pub fn night_light() -> Option<bool> {
    parse_on_off(&std::fs::read_to_string(runtime_file("zohara-night-light")?).ok()?)
}

/// Whether the screens are held on from quick settings, as the compositor last wrote it. None when there is no
/// compositor to say so.
pub fn stay_awake() -> Option<bool> {
    parse_on_off(&std::fs::read_to_string(runtime_file("zohara-stay-awake")?).ok()?)
}

/// Asks the compositor to keep the screens on while this shell runs, or to stop. False when it cannot be told.
pub fn set_stay_awake(on: bool) -> bool {
    send(if on { "stay-awake on" } else { "stay-awake off" })
}

/// The keyboard layout in use, as the compositor last wrote it. None when there is no compositor to say so.
pub fn keyboard_layout() -> Option<KeyboardLayout> {
    parse_layout(&std::fs::read_to_string(runtime_file("zohara-layout")?).ok()?)
}

/// Whether the screen is locked, as the compositor last wrote it. False where no compositor says so.
pub fn locked() -> bool {
    runtime_file("zohara-locked")
        .and_then(|file| std::fs::read_to_string(file).ok())
        .and_then(|text| parse_on_off(&text))
        == Some(true)
}

/// The file's text: `on` or `off`.
pub fn parse_on_off(text: &str) -> Option<bool> {
    match text.trim() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

/// Asks the compositor to set the night light (`Some`), or to toggle it (`None`). False when it cannot be told.
pub fn set_night_light(on: Option<bool>) -> bool {
    let word = match on {
        Some(true) => "on",
        Some(false) => "off",
        None => "toggle",
    };
    send(&format!("night-light {word}"))
}

/// Where the compositor lists the windows that asked for attention, to be watched for changes.
pub fn attention_file() -> Option<std::path::PathBuf> {
    runtime_file("zohara-attention")
}

/// The windows that asked for attention and have not been shown, as the compositor lists them: program id and title.
pub fn attention() -> Vec<(String, String)> {
    attention_file()
        .and_then(|path| fs::read_to_string(path).ok())
        .map(|text| parse_attention(&text))
        .unwrap_or_default()
}

/// The compositor's list: a line each, the program id, a tab, the title. Lines without a tab, or without a program id,
/// are left out; the list is cut at `MOST_ATTENTION`.
pub fn parse_attention(text: &str) -> Vec<(String, String)> {
    text.lines()
        .take(MOST_ATTENTION)
        .filter_map(|line| {
            let (app, title) = line.split_once('\t')?;
            let app = bounded(app, MOST_NAME);
            (!app.is_empty()).then(|| (app, shown_title(title)))
        })
        .collect()
}

/// Asks the compositor to take the next keyboard layout, as Super+Space does. False when it cannot be told.
pub fn next_keyboard_layout() -> bool {
    send("layout next")
}

/// Asks the compositor to start the area pick of Super+Shift+S: the screenshot button. False when it cannot be told.
pub fn screenshot_area() -> bool {
    send("screenshot-area")
}

/// Asks the compositor for a picture of the screen after this many seconds (0, 3 or 10). It takes this from the shell it
/// started and from nothing else. False when it cannot be told.
pub fn screenshot_after(seconds: u8) -> bool {
    send(&format!("screenshot {seconds}"))
}

/// Asks the compositor to minimise every window, or to bring them back (what Super+D does). False when it cannot be told.
pub fn show_desktop() -> bool {
    send("show-desktop toggle")
}

/// Peeks at the window with this capture identifier (the others are seen through), or stops with `None`: the taskbar's
/// thumbnails. False when it cannot be told.
pub fn peek(identifier: Option<&str>) -> bool {
    send(&shell_model::thumbs::peek_line(identifier))
}

/// The size of all text, as the compositor last wrote it (`zohara-text-size`). `set` is whether a person chose it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextSize {
    pub factor: f64,
    pub set: bool,
}

/// The text size in use, as the compositor last wrote it. None when there is no compositor to say so.
pub fn text_size() -> Option<TextSize> {
    parse_text_size(&std::fs::read_to_string(runtime_file("zohara-text-size")?).ok()?)
}

/// The state file's text: the size (a factor, then the word `set` or `default`), a line each.
pub fn parse_text_size(text: &str) -> Option<TextSize> {
    let mut lines = text.lines();
    let factor: f64 = lines.next()?.trim().parse().ok()?;
    let set = match lines.next()?.trim() {
        "set" => true,
        "default" => false,
        _ => return None,
    };
    // the compositor's own range: anything outside it is not a size
    ((0.8..=2.0).contains(&factor)).then_some(TextSize { factor, set })
}

/// Asks the compositor to use this size of all text (a factor from 0.8 to 2). False when it cannot be told.
pub fn set_text_size(factor: f64) -> bool {
    send(&format!("text-scale {factor:.2}"))
}

/// The keyboard layouts in use: how many there are, the mark for the one in use (two letters) and its full name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyboardLayout {
    pub count: usize,
    pub mark: String,
    pub name: String,
}

/// The layout file's text: the number of layouts, the mark and the name, one a line. Whatever is longer than the
/// bar can show is cut, and control characters are dropped: the name is text a program does not choose for us.
pub fn parse_layout(text: &str) -> Option<KeyboardLayout> {
    let mut lines = text.lines();
    let count: usize = lines.next()?.trim().parse().ok()?;
    let mark = bounded(lines.next()?, MARK_CHARS);
    let name = bounded(lines.next()?, NAME_CHARS);
    (count > 0 && !mark.is_empty() && !name.is_empty()).then_some(KeyboardLayout { count, mark, name })
}

const MARK_CHARS: usize = 4;
const NAME_CHARS: usize = 64;

fn bounded(text: &str, most: usize) -> String {
    text.trim().chars().filter(|c| !c.is_control()).take(most).collect()
}

fn send(line: &str) -> bool {
    let (Some(path), Ok(socket)) = (runtime_file("zohara-control"), UnixDatagram::unbound()) else {
        return false;
    };
    socket.send_to(line.as_bytes(), path).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_are_those_of_this_compositor() {
        let dir = Path::new("/run/user/1000");
        let want = Some(PathBuf::from("/run/user/1000/zohara-control-wayland-1"));
        assert_eq!(named(dir, "zohara-control", "wayland-1"), want);
        assert_eq!(named(dir, "zohara-control", "/run/user/1000/wayland-1"), want);
        assert_eq!(named(dir, "zohara-control", ""), None);
    }

    #[test]
    fn the_layout_file_is_read() {
        assert_eq!(
            parse_layout("2\nEN\nEnglish (US)\n"),
            Some(KeyboardLayout { count: 2, mark: "EN".into(), name: "English (US)".into() })
        );
        assert_eq!(parse_layout("0\nEN\nEnglish (US)\n"), None, "no layout is no answer");
        assert_eq!(parse_layout("two\nEN\nEnglish\n"), None);
        assert_eq!(parse_layout("2\nEN\n"), None, "a missing name is refused");
        assert_eq!(parse_layout(""), None);
    }

    #[test]
    fn a_long_or_odd_layout_name_is_cut() {
        let long = format!("2\nUR\n{}\n", "x".repeat(200));
        assert_eq!(parse_layout(&long).unwrap().name.chars().count(), NAME_CHARS);
        let marked = parse_layout("2\nE\u{1b}NGLISH\nUrdu\u{7}\n").unwrap();
        assert_eq!(marked.mark, "ENGL", "at most four characters, no control characters");
        assert_eq!(marked.name, "Urdu");
    }

    #[test]
    fn the_text_size_file_is_read_within_the_range() {
        assert_eq!(parse_text_size("1.25\nset\n"), Some(TextSize { factor: 1.25, set: true }));
        assert_eq!(parse_text_size("1.00\ndefault\n"), Some(TextSize { factor: 1.0, set: false }));
        assert_eq!(parse_text_size("3.0\nset\n"), None, "above the largest");
        assert_eq!(parse_text_size("nan\nset\n"), None);
        assert_eq!(parse_text_size("1.25\nperhaps\n"), None);
        assert_eq!(parse_text_size("1.25\n"), None, "the word is missing");
        assert_eq!(parse_text_size(""), None);
    }

    #[test]
    fn the_night_light_file_is_read() {
        assert_eq!(parse_on_off("on\n"), Some(true));
        assert_eq!(parse_on_off("off"), Some(false));
        assert_eq!(parse_on_off(""), None);
        assert_eq!(parse_on_off("maybe"), None);
    }

    #[test]
    fn the_attention_list_is_read_by_program_and_title() {
        let text = "firefox\tMail\norg.example.Odd\tA title\n\tno program\nno tab here\nfirefox\t Spaced \n";
        assert_eq!(
            parse_attention(text),
            vec![
                ("firefox".to_owned(), "Mail".to_owned()),
                ("org.example.Odd".to_owned(), "A title".to_owned()),
                ("firefox".to_owned(), " Spaced ".to_owned()),
            ]
        );
    }

    #[test]
    fn the_attention_list_is_cut_and_its_text_is_bounded() {
        let many: String = (0..MOST_ATTENTION + 5).map(|n| format!("app{n}\tt\n")).collect();
        assert_eq!(parse_attention(&many).len(), MOST_ATTENTION);
        let long = format!("a\t{}\n", "x".repeat(MOST_NAME * 2));
        assert_eq!(parse_attention(&long)[0].1.chars().count(), MOST_NAME);
    }
}
