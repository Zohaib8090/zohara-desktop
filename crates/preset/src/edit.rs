//! Changing one size in the person's preset file and leaving the rest of it as it was written: comments, order, and
//! every setting that is not the one changed. Nothing is written that `parse` would refuse.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use toml_edit::{Array, DocumentMut, Item, Table, TableLike, Value};
use ui_sizes::{
    BAR_FIELDS, BAR_MARGIN_FIELD, BAR_SIZE_FIELD, Field, MENU_WIDTH_FIELD, PART_FIELDS, UI_GROUPS,
};

use crate::{PART_NAMES, Preset, ValidationError, parse};

/// One size in a preset file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// `launcher.width`
    MenuWidth,
    /// `size` or `margin` of a bar.
    BarOwn { bar: String, field: Field },
    /// `[bar.sizes]`
    Bar { bar: String, field: Field },
    /// `[bar.sizes.part.<part>]`
    Part {
        bar: String,
        part: String,
        field: Field,
    },
    /// `[ui.<table>]`
    Ui { table: &'static str, field: Field },
}

impl Target {
    pub fn field(&self) -> Field {
        match self {
            Self::MenuWidth => MENU_WIDTH_FIELD,
            Self::BarOwn { field, .. }
            | Self::Bar { field, .. }
            | Self::Part { field, .. }
            | Self::Ui { field, .. } => *field,
        }
    }

    /// Whether the size may be left unset. A bar's thickness and margin and the menu's width are always there.
    pub fn optional(&self) -> bool {
        !matches!(self, Self::MenuWidth | Self::BarOwn { .. })
    }

    /// Where it is, for messages.
    pub fn name(&self) -> String {
        match self {
            Self::MenuWidth => "launcher.width".into(),
            Self::BarOwn { bar, field } => format!("bar[{bar}].{}", field.key),
            Self::Bar { bar, field } => format!("bar[{bar}].sizes.{}", field.key),
            Self::Part { bar, part, field } => {
                format!("bar[{bar}].sizes.part.{part}.{}", field.key)
            }
            Self::Ui { table, field } => format!("ui.{table}.{}", field.key),
        }
    }

    fn bar(&self) -> Option<&str> {
        match self {
            Self::BarOwn { bar, .. } | Self::Bar { bar, .. } | Self::Part { bar, .. } => Some(bar),
            _ => None,
        }
    }

    /// The tables to go through, from the bar (or the top of the file) down to the one that holds the key.
    fn path(&self) -> Vec<&str> {
        match self {
            Self::MenuWidth => vec!["launcher"],
            Self::BarOwn { .. } => vec![],
            Self::Bar { .. } => vec!["sizes"],
            Self::Part { part, .. } => vec!["sizes", "part", part],
            Self::Ui { table, .. } => vec!["ui", table],
        }
    }
}

/// A group of sizes that belong together, and what to call each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    pub rows: Vec<Target>,
}

fn words(name: &str) -> String {
    let mut text = name.replace(['-', '_'], " ");
    if let Some(first) = text.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    text
}

/// Every size there is to change in this preset: each bar and each kind of part on it, the start menu, then the rest.
pub fn layout(preset: &Preset) -> Vec<Section> {
    let mut sections = Vec::new();
    for bar in &preset.bar {
        let id = bar.id.clone();
        let mut rows: Vec<Target> = [BAR_SIZE_FIELD, BAR_MARGIN_FIELD]
            .into_iter()
            .map(|field| Target::BarOwn {
                bar: id.clone(),
                field,
            })
            .collect();
        rows.extend(BAR_FIELDS.iter().map(|&field| Target::Bar {
            bar: id.clone(),
            field,
        }));
        sections.push(Section {
            title: format!("Bar: {}", words(&id)),
            rows,
        });
        let mut kinds: Vec<&str> = Vec::new();
        let on_bar = bar.part.iter().map(|p| p.kind());
        for kind in on_bar.chain(bar.sizes.part.keys().map(String::as_str)) {
            // spacers and separators have nothing to size but stay offered if the file already sizes them
            let blank =
                matches!(kind, "spacer" | "separator") && !bar.sizes.part.contains_key(kind);
            if !blank && !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
        for kind in kinds {
            sections.push(Section {
                title: format!("{} on {}", words(kind), words(&id).to_lowercase()),
                rows: PART_FIELDS
                    .iter()
                    .map(|&field| Target::Part {
                        bar: id.clone(),
                        part: kind.to_string(),
                        field,
                    })
                    .collect(),
            });
        }
    }
    for group in UI_GROUPS {
        let mut rows: Vec<Target> = Vec::new();
        if group.table == "menu" {
            rows.push(Target::MenuWidth);
        }
        rows.extend(group.fields.iter().map(|&field| Target::Ui {
            table: group.table,
            field,
        }));
        sections.push(Section {
            title: group.title.to_string(),
            rows,
        });
    }
    sections
}

/// A preset as file text.
pub fn to_text(preset: &Preset) -> String {
    toml::to_string_pretty(preset).unwrap_or_default()
}

fn refuse(message: impl Into<String>) -> ValidationError {
    ValidationError(message.into())
}

fn document(text: &str) -> Result<DocumentMut, ValidationError> {
    // a file that is not accepted as it is gets no changes at all
    parse(text)?;
    text.parse::<DocumentMut>()
        .map_err(|e| refuse(format!("TOML parse error: {e}")))
}

fn bar_table<'a>(doc: &'a mut DocumentMut, id: &str) -> Option<&'a mut dyn TableLike> {
    let is = |t: &dyn TableLike| t.get("id").and_then(Item::as_str) == Some(id);
    match doc.get_mut("bar")? {
        Item::ArrayOfTables(bars) => bars
            .iter_mut()
            .find(|t| is(*t))
            .map(|t| t as &mut dyn TableLike),
        Item::Value(Value::Array(bars)) => bars
            .iter_mut()
            .filter_map(Value::as_inline_table_mut)
            .find(|t| is(*t))
            .map(|t| t as &mut dyn TableLike),
        _ => None,
    }
}

fn put(
    table: &mut dyn TableLike,
    path: &[&str],
    key: &str,
    number: u16,
) -> Result<(), ValidationError> {
    let Some((&next, rest)) = path.split_first() else {
        let mut value = Value::from(i64::from(number));
        match table.get_mut(key) {
            Some(Item::Value(old)) => {
                // the comment behind the number stays
                *value.decor_mut() = old.decor().clone();
                *old = value;
            }
            _ => {
                table.insert(key, Item::Value(value));
            }
        }
        return Ok(());
    };
    if !table.contains_key(next) {
        let mut new = Table::new();
        new.set_implicit(!rest.is_empty());
        table.insert(next, Item::Table(new));
    }
    let child = table
        .get_mut(next)
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| refuse(format!("{next} is not a table")))?;
    put(child, rest, key, number)
}

/// Takes the key out, and the tables that are left empty by it unless someone wrote a comment on them.
fn take(table: &mut dyn TableLike, path: &[&str], key: &str) {
    let Some((&next, rest)) = path.split_first() else {
        table.remove(key);
        return;
    };
    let Some(item) = table.get_mut(next) else {
        return;
    };
    let Some(child) = item.as_table_like_mut() else {
        return;
    };
    take(child, rest, key);
    let empty = child.is_empty();
    let commented = item.as_table().is_some_and(|t| {
        t.decor()
            .prefix()
            .and_then(|p| p.as_str())
            .is_some_and(|p| p.contains('#'))
    });
    if empty && !commented && next != "launcher" {
        table.remove(next);
    }
}

fn change(
    doc: &mut DocumentMut,
    target: &Target,
    value: Option<u16>,
) -> Result<(), ValidationError> {
    let field = target.field();
    match value {
        Some(v) if v < field.range.min || v > field.range.max => {
            return Err(refuse(format!(
                "{} {v} is out of range [{}, {}]",
                target.name(),
                field.range.min,
                field.range.max
            )));
        }
        None if !target.optional() => {
            return Err(refuse(format!("{} cannot be left unset", target.name())));
        }
        _ => {}
    }
    if let Target::Part { part, .. } = target
        && !PART_NAMES.contains(&part.as_str())
    {
        return Err(refuse(format!("no such part: {part}")));
    }
    let table: &mut dyn TableLike = match target.bar() {
        Some(id) => bar_table(doc, id).ok_or_else(|| refuse(format!("there is no bar {id:?}")))?,
        None => doc.as_table_mut(),
    };
    match value {
        Some(v) => put(table, &target.path(), field.key, v),
        None => {
            take(table, &target.path(), field.key);
            Ok(())
        }
    }
}

fn finished(doc: &DocumentMut) -> Result<String, ValidationError> {
    let text = doc.to_string();
    parse(&text)?;
    Ok(text)
}

/// The number set for a size, if any.
pub fn value(text: &str, target: &Target) -> Option<u16> {
    let mut doc = text.parse::<DocumentMut>().ok()?;
    let mut table: &mut dyn TableLike = match target.bar() {
        Some(id) => bar_table(&mut doc, id)?,
        None => doc.as_table_mut(),
    };
    for step in target.path() {
        table = table.get_mut(step)?.as_table_like_mut()?;
    }
    let number = table.get(target.field().key)?.as_integer()?;
    u16::try_from(number).ok()
}

/// The file with one size set, or unset (`None`).
pub fn set(text: &str, target: &Target, value: Option<u16>) -> Result<String, ValidationError> {
    let mut doc = document(text)?;
    change(&mut doc, target, value)?;
    finished(&doc)
}

/// The file with every size that may be unset left unset.
pub fn reset_all(text: &str) -> Result<String, ValidationError> {
    let mut doc = document(text)?;
    for section in layout(&parse(text)?) {
        for target in section.rows.iter().filter(|t| t.optional()) {
            change(&mut doc, target, None)?;
        }
    }
    finished(&doc)
}

/// The tables of an array of tables, written either way: `[[bar]]` or `bar = [{ ... }]`.
fn tables<'a>(item: Option<&'a mut Item>) -> Vec<&'a mut dyn TableLike> {
    match item {
        Some(Item::ArrayOfTables(all)) => all.iter_mut().map(|t| t as &mut dyn TableLike).collect(),
        Some(Item::Value(Value::Array(all))) => all
            .iter_mut()
            .filter_map(Value::as_inline_table_mut)
            .map(|t| t as &mut dyn TableLike)
            .collect(),
        _ => Vec::new(),
    }
}

/// The file with a program pinned to the taskbar, at the end of its list, or unpinned: in the task list of every bar,
/// so that all of them show the same. `same` says whether two names are the same program ("firefox" and
/// "org.mozilla.firefox").
pub fn pin(
    text: &str,
    app: &str,
    pinned: bool,
    same: &dyn Fn(&str, &str) -> bool,
) -> Result<String, ValidationError> {
    let mut doc = document(text)?;
    let mut lists = 0;
    for bar in tables(doc.get_mut("bar")) {
        for part in tables(bar.get_mut("part")) {
            if part.get("type").and_then(Item::as_str) != Some("tasks") {
                continue;
            }
            lists += 1;
            if !part.contains_key("pinned") {
                if !pinned {
                    continue;
                }
                part.insert("pinned", Item::Value(Value::Array(Array::new())));
            }
            let list = part
                .get_mut("pinned")
                .and_then(Item::as_array_mut)
                .ok_or_else(|| refuse("pinned is not a list"))?;
            let is = |v: &Value| v.as_str().is_some_and(|name| same(name, app));
            if !pinned {
                list.retain(|v| !is(v));
            } else if !list.iter().any(is) {
                list.push(app);
            }
        }
    }
    if lists == 0 {
        return Err(refuse("no bar has a task list"));
    }
    finished(&doc)
}

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Puts `text` in place of the file in one step. A link is followed, so that it stays a link.
fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::other("path has no parent"))?;
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(
        ".desktop.toml.zohara-sizes.{}.{}",
        std::process::id(),
        TMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        if let Ok(old) = fs::metadata(&path) {
            file.set_permissions(old.permissions())?;
        }
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&tmp, &path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    } else if let Ok(dir) = fs::File::open(parent) {
        let _ = dir.sync_all();
    }
    result
}

const MOST_UNDO: usize = 100;

/// The person's preset file as the settings window works on it: read afresh before every change.
pub struct SizesFile {
    path: PathBuf,
    /// What stands for the file while there is none.
    base: String,
    /// The text before and after each change made here.
    history: Vec<(String, String)>,
}

impl SizesFile {
    pub fn new(path: impl Into<PathBuf>, base: String) -> Self {
        Self {
            path: path.into(),
            base,
            history: Vec::new(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn text(&self) -> Result<String, String> {
        match fs::read_to_string(&self.path) {
            Ok(text) => Ok(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(self.base.clone()),
            Err(e) => Err(format!("{} cannot be read: {e}", self.path.display())),
        }
    }

    /// The file's text and what it says, or why it cannot be used.
    pub fn load(&self) -> Result<(String, Preset), String> {
        let text = self.text()?;
        let preset = parse(&text).map_err(|e| e.0)?;
        Ok((text, preset))
    }

    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    /// Changes the file with `edit`; says whether anything changed.
    pub fn change(
        &mut self,
        edit: impl FnOnce(&str) -> Result<String, ValidationError>,
    ) -> Result<bool, String> {
        let before = self.text()?;
        let after = edit(&before).map_err(|e| e.0)?;
        if after == before {
            return Ok(false);
        }
        parse(&after).map_err(|e| e.0)?;
        write_atomic(&self.path, &after).map_err(|e| format!("not saved: {e}"))?;
        if self.history.len() == MOST_UNDO {
            self.history.remove(0);
        }
        self.history.push((before, after));
        Ok(true)
    }

    /// Takes the last change made here back, unless something else has written the file since.
    pub fn undo(&mut self) -> Result<(), String> {
        let Some((before, after)) = self.history.last() else {
            return Err("there is nothing to undo".into());
        };
        if self.text()? != *after {
            self.history.clear();
            return Err(
                "the file was changed by another program since; it is left as it is".into(),
            );
        }
        write_atomic(&self.path, before).map_err(|e| format!("not saved: {e}"))?;
        self.history.pop();
        Ok(())
    }

    /// For a file that cannot be used: keeps a copy of it under a new name and writes the standard setup.
    pub fn keep_copy_and_start_again(&mut self) -> Result<PathBuf, String> {
        if self.load().is_ok() {
            return Err("the file is fine; nothing to replace".into());
        }
        let old = fs::read(&self.path).map_err(|e| format!("no copy could be made: {e}"))?;
        let mut number = 1;
        let copy = loop {
            let mut name = self.path.clone().into_os_string();
            name.push(if number == 1 {
                ".broken".to_string()
            } else {
                format!(".broken-{number}")
            });
            let copy = PathBuf::from(name);
            // never over an earlier copy
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&copy)
            {
                Ok(mut file) => {
                    file.write_all(&old)
                        .and_then(|()| file.sync_all())
                        .map_err(|e| format!("no copy could be made: {e}"))?;
                    break copy;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && number < 1000 => {
                    number += 1;
                }
                Err(e) => return Err(format!("no copy could be made: {e}")),
            }
        };
        write_atomic(&self.path, &self.base).map_err(|e| format!("not saved: {e}"))?;
        self.history.clear();
        Ok(copy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r##"# my desktop
schema = 1

[meta]
id = "mine"
name = "Mine"
author = "Me"
description = "d"

[look]
mode = "dark"
accent = "#4c8dff" # my blue
icons = "Fluent-dark"
motion = 1.0
[look.font]
family = "Inter"
size = 10
[look.glass]
opacity = 0.58
blur = true
radius = 14

[windows]
buttons = "right"
button_style = "round"
corner_radius = 10
open_animation = "scale"
minimize_animation = "squash"
tiling = "off"
gap = 8

[[bar]]
id = "main"
screen = "primary"
edge = "bottom"
size = 48 # thickness
length = "fill"
align = "center"
floating = false
margin = 0
visibility = "always"
[[bar.part]]
type = "clock"
[[bar.part]]
type = "spacer"

[[bar]]
id = "side"
screen = "primary"
edge = "left"
size = 56
length = "fill"
align = "center"
floating = false
margin = 0
visibility = "always"
[[bar.part]]
type = "tasks"

[launcher]
style = "grid"
width = 520
recommended = true

[ui.buttons]
left = ["close"]
right = ["maximise", "something-newer"]

[gpu.apps]
firefox = "intel"
"##;

    fn all(text: &str) -> Vec<Target> {
        layout(&parse(text).unwrap())
            .into_iter()
            .flat_map(|s| s.rows)
            .collect()
    }

    fn named(text: &str, name: &str) -> Target {
        all(text)
            .into_iter()
            .find(|t| t.name() == name)
            .unwrap_or_else(|| panic!("no {name}"))
    }

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zohara-sizes-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn one_size_changes_and_everything_else_stays_as_written() {
        let target = named(FILE, "bar[main].size");
        let after = set(FILE, &target, Some(64)).unwrap();
        assert_eq!(
            after,
            FILE.replace("size = 48 # thickness", "size = 64 # thickness")
        );
        assert_eq!(value(&after, &target), Some(64));
    }

    #[test]
    fn every_size_can_be_set_and_unset_again() {
        for target in all(FILE) {
            let range = target.field().range;
            for v in [range.min, range.max] {
                let after = set(FILE, &target, Some(v)).unwrap_or_else(|e| panic!("{e}"));
                assert_eq!(value(&after, &target), Some(v), "{}", target.name());
                let preset = parse(&after).unwrap();
                assert_eq!(preset.gpu.apps["firefox"], "intel");
                assert_eq!(preset.ui.buttons.right.as_ref().unwrap().len(), 2);
                assert!(after.contains("# my desktop") && after.contains("# my blue"));
                if target.optional() {
                    let back = set(&after, &target, None).unwrap();
                    assert_eq!(value(&back, &target), None, "{}", target.name());
                    assert_eq!(
                        parse(&back).unwrap(),
                        parse(FILE).unwrap(),
                        "{}",
                        target.name()
                    );
                }
            }
        }
    }

    #[test]
    fn a_size_goes_to_the_bar_it_belongs_to() {
        let after = set(
            FILE,
            &named(FILE, "bar[main].sizes.part.clock.text"),
            Some(20),
        )
        .unwrap();
        let after = set(&after, &named(FILE, "bar[side].sizes.icon"), Some(30)).unwrap();
        let preset = parse(&after).unwrap();
        assert_eq!(preset.bar[0].sizes.of("clock").text, Some(20));
        assert_eq!(preset.bar[0].sizes.icon, None);
        assert_eq!(preset.bar[1].sizes.icon, Some(30));
        assert!(preset.bar[1].sizes.part.is_empty());
    }

    #[test]
    fn what_is_out_of_range_or_cannot_be_unset_is_refused() {
        for target in all(FILE) {
            let range = target.field().range;
            let err = set(FILE, &target, Some(range.max + 1)).unwrap_err();
            assert!(err.0.contains("out of range"), "{err}");
            if range.min > 0 {
                assert!(set(FILE, &target, Some(range.min - 1)).is_err());
            }
            if !target.optional() {
                assert!(set(FILE, &target, None).is_err());
            }
        }
        let field = BAR_FIELDS[0];
        let nowhere = Target::Bar {
            bar: "gone".into(),
            field,
        };
        assert!(set(FILE, &nowhere, Some(20)).is_err());
    }

    #[test]
    fn the_rows_follow_the_file() {
        let names: Vec<String> = all(FILE).iter().map(Target::name).collect();
        for wanted in [
            "bar[main].sizes.part.clock.text",
            "bar[side].sizes.part.tasks.icon",
            "launcher.width",
            "ui.notifications.radius",
        ] {
            assert!(names.iter().any(|n| n == wanted), "{wanted}");
        }
        assert!(!names.iter().any(|n| n.contains("part.spacer")));
        for group in UI_GROUPS {
            for f in group.fields {
                assert!(names.contains(&format!("ui.{}.{}", group.table, f.key)));
            }
        }
    }

    #[test]
    fn reset_all_unsets_the_sizes_and_nothing_else() {
        let mut after = FILE.to_string();
        for target in all(FILE) {
            after = set(&after, &target, Some(target.field().range.max)).unwrap();
        }
        let preset = parse(&reset_all(&after).unwrap()).unwrap();
        assert!(preset.bar.iter().all(|b| b.sizes.is_empty()));
        assert_eq!(preset.ui.buttons.size, None);
        assert_eq!(preset.ui.buttons.left, Some(vec!["close".to_string()]));
        assert_eq!(preset.ui.menu, Default::default());
        assert_eq!(
            preset.bar[0].size, 128,
            "a thickness is not a size that can be unset"
        );
        assert_eq!(preset.gpu.apps.len(), 1);
    }

    /// The pinned programs of each task list.
    fn pins(text: &str) -> Vec<Vec<String>> {
        parse(text)
            .unwrap()
            .bar
            .into_iter()
            .flat_map(|b| b.part)
            .filter_map(|p| match p {
                shell_model::preset::PartSpec::Tasks { pinned, .. } => Some(pinned),
                _ => None,
            })
            .collect()
    }

    /// Two names with the same last part are one program.
    fn same(a: &str, b: &str) -> bool {
        a.rsplit('.').next() == b.rsplit('.').next()
    }

    #[test]
    fn a_pin_is_added_to_the_task_lists_and_the_rest_stays_as_written() {
        let one = pin(FILE, "org.mozilla.firefox", true, &same).unwrap();
        assert!(pins(&one).iter().all(|p| p == &["org.mozilla.firefox"]) && !pins(&one).is_empty());
        assert!(one.contains("# my desktop") && one.contains("# my blue"));
        // the same program by another name is not pinned twice
        assert_eq!(pin(&one, "firefox", true, &same).unwrap(), one);
        let two = pin(&one, "files", true, &same).unwrap();
        assert!(pins(&two).iter().all(|p| p == &["org.mozilla.firefox", "files"]));
        let back = pin(&two, "firefox", false, &same).unwrap();
        assert!(pins(&back).iter().all(|p| p == &["files"]));
    }

    #[test]
    fn unpinning_what_is_not_pinned_changes_nothing() {
        assert_eq!(pin(FILE, "firefox", false, &same).unwrap(), FILE);
    }

    #[test]
    fn a_pin_that_the_preset_would_refuse_is_refused() {
        assert!(pin(FILE, "a\u{7}b", true, &same).is_err());
        let mut text = FILE.to_owned();
        for i in 0..64 {
            text = pin(&text, &format!("p{i}"), true, &same).unwrap();
        }
        assert!(pin(&text, "one-more", true, &same).is_err());
    }

    #[test]
    fn inline_tables_are_edited_too() {
        let text = FILE.replace(
            "[ui.buttons]\nleft = [\"close\"]\nright = [\"maximise\", \"something-newer\"]\n",
            "",
        );
        let text = format!("ui = {{ cursor = {{ size = 24 }} }}\n{text}");
        let after = set(&text, &named(&text, "ui.cursor.size"), Some(40)).unwrap();
        let after = set(&after, &named(&text, "ui.menu.height"), Some(600)).unwrap();
        let preset = parse(&after).unwrap();
        assert_eq!(preset.ui.cursor.size, Some(40));
        assert_eq!(preset.ui.menu.height, Some(600));
    }

    #[test]
    fn a_change_is_written_and_undo_takes_it_back() {
        let path = dir("undo").join("desktop.toml");
        fs::write(&path, FILE).unwrap();
        let mut file = SizesFile::new(&path, String::new());
        let target = named(FILE, "ui.cursor.size");
        assert!(file.change(|t| set(t, &target, Some(40))).unwrap());
        assert!(!file.change(|t| set(t, &target, Some(40))).unwrap());
        assert_eq!(
            value(&fs::read_to_string(&path).unwrap(), &target),
            Some(40)
        );
        file.undo().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), FILE);
        assert!(!file.can_undo());
        // no temporary file is left behind
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        // and undo does not throw away what someone else wrote meanwhile
        file.change(|t| set(t, &target, Some(40))).unwrap();
        let other = fs::read_to_string(&path)
            .unwrap()
            .replace("my blue", "their blue");
        fs::write(&path, &other).unwrap();
        assert!(file.undo().is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), other);
    }

    #[test]
    fn with_no_file_the_standard_setup_is_written_on_the_first_change() {
        let path = dir("none").join("cfg/desktop.toml");
        let mut file = SizesFile::new(&path, FILE.to_string());
        assert!(file.load().is_ok());
        assert!(!path.exists());
        let target = named(FILE, "ui.border.width");
        file.change(|t| set(t, &target, Some(3))).unwrap();
        assert_eq!(value(&fs::read_to_string(&path).unwrap(), &target), Some(3));
    }

    #[test]
    fn a_broken_file_is_not_written_over_without_a_copy() {
        let path = dir("broken").join("desktop.toml");
        let broken = "schema = 1\n[meta\n";
        fs::write(&path, broken).unwrap();
        let mut file = SizesFile::new(&path, FILE.to_string());
        assert!(file.load().is_err());
        let target = named(FILE, "ui.border.width");
        assert!(file.change(|t| set(t, &target, Some(3))).is_err());
        assert!(file.change(reset_all).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), broken);
        let copy = file.keep_copy_and_start_again().unwrap();
        assert_eq!(fs::read_to_string(&copy).unwrap(), broken);
        assert_eq!(fs::read_to_string(&path).unwrap(), FILE);
        fs::write(&path, "nonsense =").unwrap();
        let second = file.keep_copy_and_start_again().unwrap();
        assert_ne!(copy, second);
        assert_eq!(fs::read_to_string(&copy).unwrap(), broken);
        assert!(file.keep_copy_and_start_again().is_err());
    }

    #[test]
    fn a_linked_file_stays_a_link() {
        let dir = dir("link");
        fs::write(dir.join("real.toml"), FILE).unwrap();
        let path = dir.join("desktop.toml");
        std::os::unix::fs::symlink(dir.join("real.toml"), &path).unwrap();
        let mut file = SizesFile::new(&path, String::new());
        let target = named(FILE, "ui.border.width");
        file.change(|t| set(t, &target, Some(3))).unwrap();
        assert!(
            fs::symlink_metadata(&path)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            value(&fs::read_to_string(dir.join("real.toml")).unwrap(), &target),
            Some(3)
        );
    }
}
