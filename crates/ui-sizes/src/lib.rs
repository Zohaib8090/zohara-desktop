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

/// The minimise, maximise and close buttons, as a group of their own. Their side is the preset's `windows.buttons`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ButtonSizes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<u16>,
}

/// The line around a window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BorderSizes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u16>,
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
        check("ui.border", "width", self.border.width, BORDER)?;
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
    }
}
