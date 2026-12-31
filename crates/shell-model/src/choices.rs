//! How the parts of the shell behave where a person can choose: `[taskbar]`, `[clock]` and `[osd]` of `desktop.toml`. The
//! parts read them when they act (`shell_parts::choices`), so a change applies while everything runs.

use serde::{Deserialize, Serialize};

/// The middle button on a taskbar button.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MiddleClick {
    /// Another window of the program.
    #[default]
    NewWindow,
    /// Closes the window. On a button that stands for several windows it does nothing: which one is not said.
    Close,
    Nothing,
}

/// A click on the button of the window in use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ActiveClick {
    #[default]
    Minimise,
    /// The window stays as it is.
    Keep,
}

/// The wheel over the bar. Over the sound picture it is always the volume.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BarWheel {
    /// Over the task buttons: the next or the previous window.
    #[default]
    Windows,
    /// Anywhere on the bar: louder or quieter.
    Volume,
    Nothing,
}

/// The words on a taskbar button.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TaskLabels {
    #[default]
    Title,
    Program,
    None,
}

/// The mark under a taskbar button that says its program has a window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Indicator {
    /// A short bar, longer for the window in use.
    #[default]
    Pill,
    /// A dot, larger for the window in use.
    Dot,
    /// A line as long as the button, thicker for the window in use.
    Line,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct TaskbarConfig {
    pub middle_click: MiddleClick,
    pub active_click: ActiveClick,
    pub wheel: BarWheel,
    pub labels: TaskLabels,
    pub indicator: Indicator,
    /// The program's picture on its button. A bar at the side and a button without words always have it. Written only
    /// when off.
    #[serde(skip_serializing_if = "is_true")]
    pub icons: bool,
    /// The start button and the programs stand in the middle of the bar. Written only when on.
    #[serde(skip_serializing_if = "is_false")]
    pub centred: bool,
    /// The button that shows every desktop (the overview). Written only when off.
    #[serde(skip_serializing_if = "is_true")]
    pub task_view: bool,
    /// The buttons with the desktops' numbers. Written only when off.
    #[serde(skip_serializing_if = "is_true")]
    pub desktop_numbers: bool,
    /// A hiding bar: how long the pointer rests at the edge before the bar comes, and how long the bar stays after it left.
    pub show_after_ms: u16,
    pub hide_after_ms: u16,
}

fn is_true(on: &bool) -> bool {
    *on
}

fn is_false(on: &bool) -> bool {
    !*on
}

impl Default for TaskbarConfig {
    fn default() -> Self {
        Self {
            middle_click: MiddleClick::default(),
            active_click: ActiveClick::default(),
            wheel: BarWheel::default(),
            labels: TaskLabels::default(),
            indicator: Indicator::default(),
            icons: true,
            centred: false,
            task_view: true,
            desktop_numbers: true,
            show_after_ms: 0,
            hide_after_ms: 250,
        }
    }
}

/// The clock of a bar at the top or bottom, in `strftime` words (`%H:%M`). Empty: the clock's own. A bar at the side has
/// room for hours and minutes only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ClockConfig {
    pub format: String,
    /// A second line under it.
    pub second_line: String,
}

/// Where the card of a volume or light key stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OsdPlace {
    #[default]
    Bottom,
    Top,
    Center,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct OsdConfig {
    pub place: OsdPlace,
    pub shown_ms: u16,
}

impl Default for OsdConfig {
    fn default() -> Self {
        Self { place: OsdPlace::default(), shown_ms: 1500 }
    }
}

/// Where notifications pop up. By itself: the corner beside the first bar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NoticeCorner {
    #[default]
    Auto,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl NoticeCorner {
    /// Whether it is on the left, and whether it is at the bottom; `beside_bar_bottom` answers for the corner by itself.
    pub fn sides(self, beside_bar_bottom: bool) -> (bool, bool) {
        match self {
            Self::Auto => (false, beside_bar_bottom),
            Self::TopLeft => (true, false),
            Self::TopRight => (false, false),
            Self::BottomLeft => (true, true),
            Self::BottomRight => (false, true),
        }
    }
}

const MOST_DELAY_MS: u16 = 3000;
const MOST_FORMAT: usize = 64;

impl TaskbarConfig {
    pub fn check(&self) -> Result<(), String> {
        for (key, ms) in [("show_after_ms", self.show_after_ms), ("hide_after_ms", self.hide_after_ms)] {
            if ms > MOST_DELAY_MS {
                return Err(format!("taskbar.{key} is 0 to {MOST_DELAY_MS}, not {ms}"));
            }
        }
        Ok(())
    }
}

impl ClockConfig {
    pub fn check(&self) -> Result<(), String> {
        for (key, text) in [("format", &self.format), ("second_line", &self.second_line)] {
            if text.len() > MOST_FORMAT || text.chars().any(char::is_control) {
                return Err(format!("clock.{key} is at most {MOST_FORMAT} letters on one line"));
            }
        }
        Ok(())
    }

    /// The whole format, or None for the clock's own. A second line alone goes under `own`.
    pub fn whole(&self, own: &str) -> Option<String> {
        match (self.format.is_empty(), self.second_line.is_empty()) {
            (true, true) => None,
            (false, true) => Some(self.format.clone()),
            (first_is_own, false) => Some(format!("{}\n{}", if first_is_own { own } else { &self.format }, self.second_line)),
        }
    }
}

impl OsdConfig {
    pub fn check(&self) -> Result<(), String> {
        if (500..=10_000).contains(&self.shown_ms) { Ok(()) } else { Err(format!("osd.shown_ms is 500 to 10000, not {}", self.shown_ms)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clock_is_its_own_until_told_otherwise() {
        let clock = |format: &str, second: &str| ClockConfig { format: format.into(), second_line: second.into() };
        assert_eq!(clock("", "").whole("%H:%M"), None);
        assert_eq!(clock("%I:%M", "").whole("%H:%M").as_deref(), Some("%I:%M"));
        assert_eq!(clock("", "%a %d").whole("%H:%M").as_deref(), Some("%H:%M\n%a %d"));
        assert_eq!(clock("%I", "%a").whole("%H:%M").as_deref(), Some("%I\n%a"));
        assert!(clock("a\nb", "").check().is_err());
        assert!(clock("", &"x".repeat(65)).check().is_err());
        assert!(clock("%H", "%a").check().is_ok());
    }

    #[test]
    fn the_corner_by_itself_follows_the_bar() {
        assert_eq!(NoticeCorner::Auto.sides(true), (false, true));
        assert_eq!(NoticeCorner::Auto.sides(false), (false, false));
        assert_eq!(NoticeCorner::TopLeft.sides(true), (true, false));
        assert_eq!(NoticeCorner::BottomLeft.sides(false), (true, true));
    }

    #[test]
    fn times_have_limits() {
        assert!(TaskbarConfig::default().check().is_ok() && OsdConfig::default().check().is_ok());
        assert!(TaskbarConfig { hide_after_ms: 3001, ..Default::default() }.check().is_err());
        assert!(OsdConfig { shown_ms: 100, ..Default::default() }.check().is_err());
    }
}
