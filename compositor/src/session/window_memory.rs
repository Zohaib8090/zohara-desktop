//! The size and place each program's window was last closed at, remembered per app id when `[windows] remember = true`.
//! The file is `zohara/windows.toml` under `XDG_STATE_HOME` (else `~/.local/state`). A damaged or hostile file is ignored;
//! it is written whole (a temporary file, then a rename) and holds at most [`PROGRAMS`] programs, the newest first.

use std::{ffi::OsString, fs, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};

use serde::{Deserialize, Serialize};
use smithay::utils::{Logical, Point, Rectangle, Size};

/// How many programs are remembered; the least recently closed goes first.
pub const PROGRAMS: usize = 64;
/// Longest app id that is remembered, in bytes.
const ID_LEN: usize = 255;
/// Largest side of a remembered window, in points.
const MOST_SIDE: i32 = 16384;
/// Largest distance of a remembered place from the origin, in points.
const MOST_PLACE: i32 = 32768;
/// Largest file that is read; a bigger one is ignored.
const FILE_LEN: u64 = 256 * 1024;

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct File {
    program: Vec<Program>,
}

/// The place and size one program's window was last closed at, with the time (seconds since 1970).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Program {
    app_id: String,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    used: u64,
}

impl Default for Program {
    fn default() -> Self {
        Program { app_id: String::new(), x: 0, y: 0, w: 0, h: 0, used: 0 }
    }
}

impl Program {
    pub fn rect(&self) -> Rectangle<i32, Logical> {
        Rectangle::new((self.x, self.y).into(), (self.w, self.h).into())
    }
}

/// An app id is remembered when it is short, not empty and has no control characters. Anything else is not kept.
pub fn id_ok(app_id: &str) -> bool {
    !app_id.is_empty() && app_id.len() <= ID_LEN && !app_id.chars().any(char::is_control)
}

fn valid(p: &Program) -> bool {
    id_ok(&p.app_id) && (1..=MOST_SIDE).contains(&p.w) && (1..=MOST_SIDE).contains(&p.h) && p.x.unsigned_abs() <= MOST_PLACE as u32 && p.y.unsigned_abs() <= MOST_PLACE as u32
}

/// The programs of a file's text, newest first. Anything damaged is left out, and everything of a file that is not TOML.
pub fn decode(text: &str) -> Vec<Program> {
    let Ok(file) = toml::from_str::<File>(text) else { return Vec::new() };
    let mut programs: Vec<Program> = Vec::new();
    for p in file.program {
        if valid(&p) && !programs.iter().any(|q| q.app_id == p.app_id) {
            programs.push(p);
        }
    }
    programs.sort_by(|a, b| b.used.cmp(&a.used));
    programs.truncate(PROGRAMS);
    programs
}

/// The file's text for `programs`.
pub fn encode(programs: &[Program]) -> Result<String, String> {
    toml::to_string(&File { program: programs.to_vec() }).map_err(|e| e.to_string())
}

/// The file's text with `app_id` given `rect` as its newest entry. Other programs are kept, up to [`PROGRAMS`].
pub fn remember_text(text: &str, app_id: &str, rect: Rectangle<i32, Logical>, now: u64) -> Result<String, String> {
    if !id_ok(app_id) {
        return Err("no app id to remember".into());
    }
    let entry = Program { app_id: app_id.into(), x: rect.loc.x, y: rect.loc.y, w: rect.size.w, h: rect.size.h, used: now };
    if !valid(&entry) {
        return Err("the window has no size to remember".into());
    }
    let mut programs = decode(text);
    programs.retain(|p| p.app_id != app_id);
    programs.insert(0, entry);
    programs.truncate(PROGRAMS);
    encode(&programs)
}

/// Where the file is: under `XDG_STATE_HOME`, or else under `~/.local/state`. Relative paths are not used.
pub fn path_from(state: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let absolute = |p: &OsString| Some(PathBuf::from(p)).filter(|p| p.is_absolute());
    let dir = state.as_ref().and_then(absolute).or_else(|| home.as_ref().and_then(absolute).map(|h| h.join(".local/state")))?;
    Some(dir.join("zohara/windows.toml"))
}

/// The file's path in this session, if there is a home directory.
pub fn path() -> Option<PathBuf> {
    path_from(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"))
}

/// Seconds since 1970, for the time a program was last closed.
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The place and size remembered for `app_id`, if the file holds one. A file that cannot be read counts as none.
pub fn remembered(app_id: &str, file: &Path) -> Option<Program> {
    let text = read_bounded(file)?;
    decode(&text).into_iter().find(|p| p.app_id == app_id)
}

/// Keeps `rect` for `app_id`. The file is put in place whole.
pub fn remember(file: &Path, app_id: &str, rect: Rectangle<i32, Logical>, now: u64) -> Result<(), String> {
    let text = read_bounded(file).unwrap_or_default();
    let new = remember_text(&text, app_id, rect, now)?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let temporary = file.with_extension("toml.new");
    fs::write(&temporary, new).map_err(|e| e.to_string())?;
    fs::rename(&temporary, file).map_err(|e| e.to_string())
}

/// The file's text, when it is a plain file of a sensible size.
fn read_bounded(file: &Path) -> Option<String> {
    let meta = fs::metadata(file).ok()?;
    if !meta.is_file() || meta.len() > FILE_LEN {
        return None;
    }
    fs::read_to_string(file).ok()
}

/// The size a remembered window gets inside `area` (the part of its screen it may use): no bigger than the area.
pub fn fit_size(area: Rectangle<i32, Logical>, size: Size<i32, Logical>) -> Size<i32, Logical> {
    (size.w.min(area.size.w).max(1), size.h.min(area.size.h).max(1)).into()
}

/// The place a window of `size` goes to: kept wholly inside `area`, and, when `taken` (the places of the other windows
/// of the same program) has it exactly, moved by `step` down and right, a few times at most, so that it is not put
/// exactly over the first.
pub fn spread(area: Rectangle<i32, Logical>, at: Point<i32, Logical>, size: Size<i32, Logical>, taken: &[Point<i32, Logical>], step: i32) -> Point<i32, Logical> {
    let clamp = |p: Point<i32, Logical>| -> Point<i32, Logical> {
        let x = p.x.min(area.loc.x + area.size.w - size.w).max(area.loc.x);
        let y = p.y.min(area.loc.y + area.size.h - size.h).max(area.loc.y);
        (x, y).into()
    };
    let mut at = clamp(at);
    for _ in 0..8 {
        if !taken.contains(&at) {
            break;
        }
        let moved = clamp((at.x + step, at.y + step).into());
        if moved == at {
            break;
        }
        at = moved;
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn a_remembered_program_comes_back_with_its_size_and_place() {
        let text = remember_text("", "org.example.app", rect(120, 80, 640, 420), 5).unwrap();
        let back = decode(&text);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].rect(), rect(120, 80, 640, 420));
        assert_eq!(back[0].app_id, "org.example.app");
    }

    #[test]
    fn the_newest_entry_for_a_program_replaces_the_old_one_and_others_are_kept() {
        let text = remember_text("", "a", rect(1, 1, 100, 100), 1).unwrap();
        let text = remember_text(&text, "b", rect(2, 2, 100, 100), 2).unwrap();
        let text = remember_text(&text, "a", rect(3, 3, 200, 200), 3).unwrap();
        let back = decode(&text);
        assert_eq!(back.iter().map(|p| p.app_id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(back[0].rect(), rect(3, 3, 200, 200));
    }

    #[test]
    fn only_the_newest_programs_are_kept() {
        let mut text = String::new();
        for i in 0..(PROGRAMS + 5) {
            text = remember_text(&text, &format!("app{i}"), rect(0, 0, 10, 10), i as u64).unwrap();
        }
        let back = decode(&text);
        assert_eq!(back.len(), PROGRAMS);
        assert_eq!(back[0].app_id, format!("app{}", PROGRAMS + 4));
    }

    #[test]
    fn damaged_or_hostile_entries_are_ignored() {
        let text = "[[program]]\napp_id = \"\"\nx = 0\ny = 0\nw = 10\nh = 10\nused = 1\n\n\
            [[program]]\napp_id = \"zero\"\nx = 0\ny = 0\nw = 0\nh = 10\nused = 2\n\n\
            [[program]]\napp_id = \"far\"\nx = 900000\ny = 0\nw = 10\nh = 10\nused = 3\n\n\
            [[program]]\napp_id = \"bad\\nname\"\nx = 0\ny = 0\nw = 10\nh = 10\nused = 4\n\n\
            [[program]]\napp_id = \"good\"\nx = 5\ny = 6\nw = 7\nh = 8\nused = 5\n";
        let back = decode(text);
        assert_eq!(back.iter().map(|p| p.app_id.as_str()).collect::<Vec<_>>(), ["good"]);
        assert!(decode("this is not toml [[").is_empty());
        let least = "[[program]]\napp_id = \"a\"\nx = -2147483648\ny = -2147483648\nw = 10\nh = 10\nused = 1\n";
        assert!(decode(least).is_empty(), "the smallest number there is");
        assert!(remember_text("", &"x".repeat(ID_LEN + 1), rect(0, 0, 10, 10), 1).is_err());
        assert!(remember_text("", "a", rect(0, 0, 0, 10), 1).is_err());
    }

    #[test]
    fn the_path_is_under_the_state_home_or_the_home() {
        assert_eq!(path_from(Some("/s".into()), Some("/h".into())), Some(PathBuf::from("/s/zohara/windows.toml")));
        assert_eq!(path_from(None, Some("/h".into())), Some(PathBuf::from("/h/.local/state/zohara/windows.toml")));
        assert_eq!(path_from(Some("rel".into()), None), None);
    }

    #[test]
    fn a_remembered_size_is_never_bigger_than_its_screen() {
        let area = rect(0, 32, 1280, 768);
        assert_eq!(fit_size(area, (2000, 300).into()), (1280, 300).into());
        assert_eq!(fit_size(area, (640, 5000).into()), (640, 768).into());
    }

    #[test]
    fn a_remembered_place_is_kept_on_its_screen() {
        let area = rect(0, 32, 1280, 768);
        assert_eq!(spread(area, (-50, -10).into(), (400, 300).into(), &[], 32), (0, 32).into());
        assert_eq!(spread(area, (1200, 700).into(), (400, 300).into(), &[], 32), (880, 500).into());
    }

    #[test]
    fn a_second_window_of_a_program_is_not_put_exactly_over_the_first() {
        let area = rect(0, 32, 1280, 768);
        let first: Point<i32, Logical> = (200, 150).into();
        let second = spread(area, first, (400, 300).into(), &[first], 32);
        assert_eq!(second, (232, 182).into());
        // nothing to avoid: the place stays
        assert_eq!(spread(area, first, (400, 300).into(), &[], 32), first);
    }
}
