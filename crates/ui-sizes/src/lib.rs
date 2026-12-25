//! The size of every part of the interface, each on its own. This is the one place that says which parts can be
//! sized, how far, and what an unset size means. The preset carries these tables; the shell reads them for its bars and
//! menu, the compositor for the pointer and the windows.
//!
//! Sizes are in points: the interface scale multiplies all of them together. The wallpaper is not here, because it
//! never changes size. A size left out keeps what the part does by itself.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The smallest and largest value a size may have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub min: u16,
    pub max: u16,
}

pub const ICON: Range = Range { min: 12, max: 96 };
pub const TEXT: Range = Range { min: 6, max: 48 };
pub const SPACING: Range = Range { min: 0, max: 48 };
pub const PADDING: Range = Range { min: 0, max: 32 };
pub const RADIUS: Range = Range { min: 0, max: 64 };
pub const MENU_HEIGHT: Range = Range {
    min: 320,
    max: 1400,
};
pub const MENU_COLUMNS: Range = Range { min: 2, max: 10 };
pub const CURSOR: Range = Range { min: 12, max: 128 };
pub const TITLE_HEIGHT: Range = Range { min: 16, max: 64 };
pub const BUTTON: Range = Range { min: 8, max: 48 };
pub const BUTTON_SPACING: Range = Range { min: 0, max: 32 };
pub const BORDER: Range = Range { min: 0, max: 16 };
pub const WINDOW_WIDTH: Range = Range {
    min: 200,
    max: 3840,
};
pub const WINDOW_HEIGHT: Range = Range {
    min: 120,
    max: 2160,
};
pub const GAP: Range = Range { min: 0, max: 64 };
pub const NOTIFICATION_WIDTH: Range = Range { min: 240, max: 640 };
pub const WINDOW_MENU_WIDTH: Range = Range { min: 140, max: 480 };
pub const WINDOW_MENU_ROW: Range = Range { min: 20, max: 64 };
/// A bar's thickness and its distance from the edge (`size` and `margin` of the bar itself).
pub const BAR_SIZE: Range = Range { min: 24, max: 128 };
pub const BAR_MARGIN: Range = Range { min: 0, max: 128 };
/// The start menu's width (the preset's `launcher.width`).
pub const MENU_WIDTH: Range = Range {
    min: 320,
    max: 1600,
};

/// One size as a person is offered it: its name in the preset, what to call it, and how far it goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub range: Range,
}

const fn field(key: &'static str, label: &'static str, range: Range) -> Field {
    Field { key, label, range }
}

/// The sizes of one `[ui.<table>]` table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Group {
    pub table: &'static str,
    pub title: &'static str,
    pub fields: &'static [Field],
}

pub const BAR_SIZE_FIELD: Field = field("size", "Thickness", BAR_SIZE);
pub const BAR_MARGIN_FIELD: Field = field("margin", "Distance from the edge", BAR_MARGIN);
pub const MENU_WIDTH_FIELD: Field = field("width", "Width", MENU_WIDTH);

/// What `[bar.sizes]` holds.
pub const BAR_FIELDS: &[Field] = &[
    field("icon", "Icons", ICON),
    field("text", "Text", TEXT),
    field("spacing", "Room between parts", SPACING),
    field("padding", "Room inside the edges", PADDING),
    field("radius", "Corner roundness when floating", RADIUS),
];

/// What `[bar.sizes.part.<name>]` holds.
pub const PART_FIELDS: &[Field] = &[
    field("icon", "Icons", ICON),
    field("text", "Text", TEXT),
    field("padding", "Room inside", PADDING),
];

/// Every `[ui.*]` table, in the order it is offered. (The button lists are names, not sizes.)
pub const UI_GROUPS: &[Group] = &[
    Group {
        table: "menu",
        title: "Start menu",
        fields: &[
            field("height", "Height", MENU_HEIGHT),
            field("icon", "Icons", ICON),
            field("text", "Text", TEXT),
            field("columns", "Programs in a line", MENU_COLUMNS),
            field("spacing", "Spacing", SPACING),
            field("radius", "Corner roundness", RADIUS),
        ],
    },
    Group {
        table: "cursor",
        title: "Pointer",
        fields: &[field("size", "Size", CURSOR)],
    },
    Group {
        table: "titlebar",
        title: "Title bar",
        fields: &[
            field("height", "Height", TITLE_HEIGHT),
            field("text", "Text", TEXT),
        ],
    },
    Group {
        table: "buttons",
        title: "Window buttons",
        fields: &[
            field("size", "Size", BUTTON),
            field("spacing", "Spacing", BUTTON_SPACING),
        ],
    },
    Group {
        table: "border",
        title: "Window border",
        fields: &[field("width", "Width", BORDER)],
    },
    Group {
        table: "window",
        title: "New and snapped windows",
        fields: &[
            field("width", "Width of a new window", WINDOW_WIDTH),
            field("height", "Height of a new window", WINDOW_HEIGHT),
            field("gap", "Gap around snapped windows", GAP),
        ],
    },
    Group {
        table: "window_menu",
        title: "Window menu",
        fields: &[
            field("width", "Width", WINDOW_MENU_WIDTH),
            field("row", "Height of an entry", WINDOW_MENU_ROW),
            field("text", "Text", TEXT),
            field("radius", "Corner roundness", RADIUS),
        ],
    },
    Group {
        table: "notifications",
        title: "Notifications",
        fields: &[
            field("width", "Width", NOTIFICATION_WIDTH),
            field("icon", "Icons", ICON),
            field("text", "Text", TEXT),
            field("spacing", "Spacing", SPACING),
            field("padding", "Room inside", PADDING),
            field("radius", "Corner roundness", RADIUS),
        ],
    },
];

/// A size that is set and outside its range: which one, and what would be accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutOfRange {
    pub field: String,
    pub value: u16,
    pub range: Range,
}

impl std::fmt::Display for OutOfRange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} {} is out of range [{}, {}]",
            self.field, self.value, self.range.min, self.range.max
        )
    }
}

impl std::error::Error for OutOfRange {}

fn check(table: &str, name: &str, value: Option<u16>, range: Range) -> Result<(), OutOfRange> {
    match value {
        Some(v) if v < range.min || v > range.max => Err(OutOfRange {
            field: format!("{table}.{name}"),
            value: v,
            range,
        }),
        _ => Ok(()),
    }
}

/// One kind of part on one bar (the clock, the window buttons, the start button ...).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartSizes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<u16>,
}

impl PartSizes {
    fn validate(&self, table: &str) -> Result<(), OutOfRange> {
        check(table, "icon", self.icon, ICON)?;
        check(table, "text", self.text, TEXT)?;
        check(table, "padding", self.padding, PADDING)
    }
}

/// One bar: bottom, top, left or right. Its thickness and its distance from the edge are the bar's own `size` and
/// `margin`; these are what is inside it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BarSizes {
    /// Icons of every part on this bar, unless the part has its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<u16>,
    /// Text of every part on this bar, unless the part has its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<u16>,
    /// Room between one part and the next.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<u16>,
    /// Room between the bar's edge and its parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<u16>,
    /// Roundness of this bar's corners when it floats; the look's radius when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<u16>,
    /// Sizes for one kind of part, by its name in the preset (`clock`, `tasks`, `launcher-button` ...).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub part: BTreeMap<String, PartSizes>,
}

impl BarSizes {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The sizes one kind of part has on this bar: its own where set, else the bar's.
    pub fn of(&self, part: &str) -> PartSizes {
        let own = self.part.get(part).copied().unwrap_or_default();
        PartSizes {
            icon: own.icon.or(self.icon),
            text: own.text.or(self.text),
            padding: own.padding,
        }
    }

    /// `table` names the bar in messages; `parts` are the part names a preset may use.
    pub fn validate(&self, table: &str, parts: &[&str]) -> Result<(), OutOfRange> {
        check(table, "icon", self.icon, ICON)?;
        check(table, "text", self.text, TEXT)?;
        check(table, "spacing", self.spacing, SPACING)?;
        check(table, "padding", self.padding, PADDING)?;
        check(table, "radius", self.radius, RADIUS)?;
        for (name, sizes) in &self.part {
            if !parts.contains(&name.as_str()) {
                // a misspelled name would otherwise do nothing and say nothing
                return Err(OutOfRange {
                    field: format!("{table}.part.{name} (no such part)"),
                    value: 0,
                    range: Range { min: 0, max: 0 },
                });
            }
            sizes.validate(&format!("{table}.part.{name}"))?;
        }
        Ok(())
    }
}

/// The start menu. Its width is the preset's `launcher.width`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MenuSizes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<u16>,
    /// Apps on one line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<u16>,
}

/// The pointer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CursorSizes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u16>,
}

/// The title bar of a window the compositor frames.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TitlebarSizes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<u16>,
}

/// The buttons of a window's title bar, as a group of their own: which there are, in which order, on which side, and
/// how large.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ButtonSizes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<u16>,
    /// The buttons at the left end of the title bar, left to right, by name (`close`, `maximise`, `minimise`,
    /// `fullscreen`, `snap-left`, `snap-right` ...). A name nothing provides shows no button, so a preset made for
    /// newer or extended systems still loads. When neither side is given, `windows.buttons` decides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<Vec<String>>,
    /// The buttons at the right end, left to right.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<Vec<String>>,
}

/// How many buttons one side may list.
pub const MOST_BUTTONS: usize = 8;

/// A button's name: short, small letters and dashes. Nothing in it is ever run.
fn button_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
}

/// The line around a window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BorderSizes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u16>,
}

/// Windows: how big a new one starts, and the room left around snapped ones.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowSizes {
    /// What a new window is asked to be. A program may answer with another size; dialogs are not asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u16>,
    /// Between a snapped window and the screen's edges, and between the two halves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<u16>,
}

/// Notifications: the popups and the list of them. The colours are the look's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotificationSizes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<u16>,
    /// Room between one notification and the next, and between its parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<u16>,
    /// Inside a notification's edges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<u16>,
}

/// The menu of a window's title bar (compositor).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowMenuSizes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u16>,
    /// The height of one entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<u16>,
}

/// Every part that is not a bar.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiSizes {
    #[serde(default)]
    pub menu: MenuSizes,
    #[serde(default)]
    pub cursor: CursorSizes,
    #[serde(default)]
    pub titlebar: TitlebarSizes,
    #[serde(default)]
    pub buttons: ButtonSizes,
    #[serde(default)]
    pub border: BorderSizes,
    #[serde(default)]
    pub window: WindowSizes,
    #[serde(default)]
    pub notifications: NotificationSizes,
    #[serde(default)]
    pub window_menu: WindowMenuSizes,
}

impl UiSizes {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn validate(&self) -> Result<(), OutOfRange> {
        check("ui.menu", "height", self.menu.height, MENU_HEIGHT)?;
        check("ui.menu", "icon", self.menu.icon, ICON)?;
        check("ui.menu", "text", self.menu.text, TEXT)?;
        check("ui.menu", "columns", self.menu.columns, MENU_COLUMNS)?;
        check("ui.menu", "spacing", self.menu.spacing, SPACING)?;
        check("ui.menu", "radius", self.menu.radius, RADIUS)?;
        check("ui.titlebar", "height", self.titlebar.height, TITLE_HEIGHT)?;
        check("ui.titlebar", "text", self.titlebar.text, TEXT)?;
        check("ui.buttons", "size", self.buttons.size, BUTTON)?;
        check(
            "ui.buttons",
            "spacing",
            self.buttons.spacing,
            BUTTON_SPACING,
        )?;
        for (side, list) in [("left", &self.buttons.left), ("right", &self.buttons.right)] {
            let Some(list) = list else { continue };
            if list.len() > MOST_BUTTONS || !list.iter().all(|n| button_name(n)) {
                return Err(OutOfRange {
                    field: format!(
                        "ui.buttons.{side} (at most {MOST_BUTTONS} names of small letters and dashes)"
                    ),
                    value: u16::try_from(list.len()).unwrap_or(u16::MAX),
                    range: Range {
                        min: 0,
                        max: MOST_BUTTONS as u16,
                    },
                });
            }
        }
        check("ui.border", "width", self.border.width, BORDER)?;
        check("ui.window", "width", self.window.width, WINDOW_WIDTH)?;
        check("ui.window", "height", self.window.height, WINDOW_HEIGHT)?;
        check("ui.window", "gap", self.window.gap, GAP)?;
        let n = &self.notifications;
        check("ui.notifications", "width", n.width, NOTIFICATION_WIDTH)?;
        check("ui.notifications", "icon", n.icon, ICON)?;
        check("ui.notifications", "text", n.text, TEXT)?;
        check("ui.notifications", "spacing", n.spacing, SPACING)?;
        check("ui.notifications", "padding", n.padding, PADDING)?;
        check("ui.notifications", "radius", n.radius, RADIUS)?;
        let m = &self.window_menu;
        check("ui.window_menu", "width", m.width, WINDOW_MENU_WIDTH)?;
        check("ui.window_menu", "row", m.row, WINDOW_MENU_ROW)?;
        check("ui.window_menu", "text", m.text, TEXT)?;
        check("ui.window_menu", "radius", m.radius, RADIUS)?;
        check("ui.cursor", "size", self.cursor.size, CURSOR)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_takes_its_own_size_then_the_bars() {
        let mut bar = BarSizes {
            icon: Some(24),
            text: Some(11),
            ..Default::default()
        };
        bar.part.insert(
            "clock".into(),
            PartSizes {
                text: Some(14),
                ..Default::default()
            },
        );
        assert_eq!(
            bar.of("clock"),
            PartSizes {
                icon: Some(24),
                text: Some(14),
                padding: None
            }
        );
        assert_eq!(
            bar.of("tasks"),
            PartSizes {
                icon: Some(24),
                text: Some(11),
                padding: None
            }
        );
        assert_eq!(BarSizes::default().of("clock"), PartSizes::default());
    }

    #[test]
    fn button_lists_are_names_only_and_not_too_long() {
        let with = |names: &[&str]| UiSizes {
            buttons: ButtonSizes {
                left: Some(names.iter().map(|n| n.to_string()).collect()),
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(
            with(&["close", "snap-left", "something-newer"])
                .validate()
                .is_ok()
        );
        assert!(with(&["rm -rf /"]).validate().is_err());
        assert!(with(&[""]).validate().is_err());
        assert!(
            with(&["close"; 9])
                .validate()
                .unwrap_err()
                .field
                .contains("ui.buttons.left")
        );
    }

    #[test]
    fn each_notification_size_has_limits_of_its_own() {
        type Set = fn(&mut NotificationSizes, u16);
        let cases: [(&str, Set, Range); 6] = [
            ("width", |n, v| n.width = Some(v), NOTIFICATION_WIDTH),
            ("icon", |n, v| n.icon = Some(v), ICON),
            ("text", |n, v| n.text = Some(v), TEXT),
            ("spacing", |n, v| n.spacing = Some(v), SPACING),
            ("padding", |n, v| n.padding = Some(v), PADDING),
            ("radius", |n, v| n.radius = Some(v), RADIUS),
        ];
        for (name, set, range) in cases {
            let with = |value| {
                let mut ui = UiSizes::default();
                set(&mut ui.notifications, value);
                ui.validate()
            };
            assert!(with(range.min).is_ok() && with(range.max).is_ok());
            assert_eq!(
                with(range.max + 1).unwrap_err().field,
                format!("ui.notifications.{name}")
            );
        }
    }

    #[test]
    fn sizes_outside_their_range_and_unknown_parts_are_named() {
        let bar = BarSizes {
            icon: Some(400),
            ..Default::default()
        };
        assert_eq!(
            bar.validate("bar \"main\".sizes", &["clock"])
                .unwrap_err()
                .to_string(),
            "bar \"main\".sizes.icon 400 is out of range [12, 96]"
        );
        let mut bar = BarSizes::default();
        bar.part.insert("clok".into(), PartSizes::default());
        assert!(
            bar.validate("sizes", &["clock"])
                .unwrap_err()
                .field
                .contains("clok")
        );
        let ui = UiSizes {
            cursor: CursorSizes { size: Some(8) },
            ..Default::default()
        };
        assert_eq!(ui.validate().unwrap_err().field, "ui.cursor.size");
        assert!(UiSizes::default().validate().is_ok());
        let ui = UiSizes {
            window: WindowSizes {
                gap: Some(65),
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(ui.validate().unwrap_err().field, "ui.window.gap");
        let ui = UiSizes {
            window_menu: WindowMenuSizes {
                row: Some(65),
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(ui.validate().unwrap_err().field, "ui.window_menu.row");
    }
}

#[cfg(test)]
mod catalogue_tests {
    use super::*;

    /// Every table filled in, written without `..` so that a new size does not compile until it is listed here.
    fn everything() -> UiSizes {
        let v = Some(1);
        UiSizes {
            menu: MenuSizes {
                height: v,
                icon: v,
                text: v,
                columns: v,
                spacing: v,
                radius: v,
            },
            cursor: CursorSizes { size: v },
            titlebar: TitlebarSizes { height: v, text: v },
            buttons: ButtonSizes {
                size: v,
                spacing: v,
                left: None,
                right: None,
            },
            border: BorderSizes { width: v },
            window: WindowSizes {
                width: v,
                height: v,
                gap: v,
            },
            notifications: NotificationSizes {
                width: v,
                icon: v,
                text: v,
                spacing: v,
                padding: v,
                radius: v,
            },
            window_menu: WindowMenuSizes {
                width: v,
                row: v,
                text: v,
                radius: v,
            },
        }
    }

    fn keys<T: Serialize>(value: &T) -> Vec<String> {
        let table = toml::Value::try_from(value).unwrap();
        let mut keys: Vec<String> = table.as_table().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    }

    fn listed(fields: &[Field]) -> Vec<String> {
        let mut keys: Vec<String> = fields.iter().map(|f| f.key.to_string()).collect();
        keys.sort();
        keys
    }

    #[test]
    fn every_size_is_in_the_list_that_is_offered() {
        let all = toml::Value::try_from(everything()).unwrap();
        let all = all.as_table().unwrap();
        assert_eq!(all.len(), UI_GROUPS.len());
        for group in UI_GROUPS {
            assert_eq!(
                keys(&all[group.table]),
                listed(group.fields),
                "{}",
                group.table
            );
        }
        let part = PartSizes {
            icon: Some(1),
            text: Some(1),
            padding: Some(1),
        };
        assert_eq!(keys(&part), listed(PART_FIELDS));
        let bar = BarSizes {
            icon: Some(1),
            text: Some(1),
            spacing: Some(1),
            padding: Some(1),
            radius: Some(1),
            part: BTreeMap::new(),
        };
        assert_eq!(keys(&bar), listed(BAR_FIELDS));
    }

    #[test]
    fn the_listed_ranges_are_the_ones_that_are_checked() {
        for group in UI_GROUPS {
            for f in group.fields {
                for (value, ok) in [
                    (Some(f.range.min), true),
                    (Some(f.range.max), true),
                    (Some(f.range.max + 1), false),
                    (f.range.min.checked_sub(1), f.range.min == 0),
                ] {
                    let Some(value) = value else { continue };
                    let text = format!("[{}]\n{} = {value}\n", group.table, f.key);
                    let ui: UiSizes = toml::from_str(&text).unwrap();
                    assert_eq!(
                        ui.validate().is_ok(),
                        ok,
                        "{}.{} = {value}",
                        group.table,
                        f.key
                    );
                }
            }
        }
    }
}
