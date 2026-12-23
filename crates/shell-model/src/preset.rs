//! Version 1 preset schema types matching `docs/PRESETS.md`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ui_sizes::{BarSizes, UiSizes};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub schema: u32,
    pub meta: PresetMeta,
    pub look: LookConfig,
    pub windows: WindowsConfig,
    #[serde(default)]
    pub bar: Vec<BarConfig>,
    pub launcher: LauncherConfig,
    /// The sizes of the parts that are not bars (the menu, the pointer ...), each on its own.
    #[serde(default, skip_serializing_if = "UiSizes::is_empty")]
    pub ui: UiSizes,
    /// Which graphics card apps prefer.
    #[serde(default, skip_serializing_if = "GpuConfig::is_empty")]
    pub gpu: GpuConfig,
}

/// The graphics card each app prefers on a laptop with two: app id (the name of its `.desktop` file without the
/// extension) to "auto" (also "hybrid"), "intel" or "nvidia". The names are checked when the preset is read; the shell
/// turns them into environment variables for programs started from it (a preference, not a lock).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GpuConfig {
    #[serde(default)]
    pub apps: BTreeMap<String, String>,
}

impl GpuConfig {
    pub fn is_empty(&self) -> bool {
        self.apps.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresetMeta {
    pub id: String,
    pub name: String,
    pub author: String,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeMode {
    Dark,
    Light,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FontConfig {
    pub family: String,
    pub size: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GlassConfig {
    pub opacity: f32,
    pub blur: bool,
    pub radius: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LookConfig {
    pub mode: ThemeMode,
    pub accent: String,
    pub font: FontConfig,
    pub icons: String,
    pub wallpaper: Option<String>,
    pub motion: f32,
    pub glass: GlassConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WindowButtonsSide {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TilingMode {
    Off,
    Tiling,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowsConfig {
    pub buttons: WindowButtonsSide,
    pub button_style: String,
    pub corner_radius: u16,
    pub open_animation: String,
    pub minimize_animation: String,
    pub tiling: TilingMode,
    pub gap: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BarScreen {
    All,
    Primary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BarLength {
    Fill,
    Fit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BarAlign {
    Start,
    Center,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BarVisibility {
    Always,
    AutoHide,
    DodgeWindows,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BarConfig {
    pub id: String,
    pub screen: BarScreen,
    pub edge: Edge,
    pub size: u16,
    pub length: BarLength,
    pub align: BarAlign,
    pub floating: bool,
    pub margin: u16,
    pub visibility: BarVisibility,
    #[serde(default)]
    pub part: Vec<PartSpec>,
    /// What is inside this bar, sized on its own: `[bar.sizes]` and `[bar.sizes.part.clock]`.
    #[serde(default, skip_serializing_if = "BarSizes::is_empty")]
    pub sizes: BarSizes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WeatherUnit {
    Celsius,
    Fahrenheit,
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum PartSpec {
    LauncherButton {
        #[serde(default)]
        icon: Option<String>,
    },
    Tasks {
        #[serde(default)]
        pinned: Vec<String>,
        #[serde(default = "default_true")]
        group: bool,
    },
    PinnedApps {
        #[serde(default)]
        apps: Vec<String>,
    },
    Spacer {
        #[serde(default = "default_true")]
        flex: bool,
    },
    Separator,
    Clock {
        #[serde(default = "default_true")]
        show_date: bool,
        #[serde(default = "default_true")]
        use_24h: bool,
    },
    Calendar {
        #[serde(default)]
        show_week_numbers: bool,
    },
    Tray {
        #[serde(default)]
        max_visible: Option<u16>,
    },
    QuickSettings {
        #[serde(default)]
        compact: bool,
    },
    Volume {
        #[serde(default = "default_true")]
        show_percentage: bool,
    },
    Network {
        #[serde(default = "default_true")]
        show_name: bool,
    },
    Battery {
        #[serde(default = "default_true")]
        show_percentage: bool,
    },
    Media {
        #[serde(default = "default_true")]
        show_art: bool,
    },
    Notifications {
        #[serde(default = "default_true")]
        show_count: bool,
    },
    Workspaces {
        #[serde(default = "default_true")]
        show_names: bool,
    },
    WindowTitle {
        #[serde(default)]
        max_chars: Option<u16>,
    },
    AppMenu,
    ShowDesktop,
    Search {
        #[serde(default)]
        placeholder: Option<String>,
    },
    Island {
        #[serde(default = "default_true")]
        expand_on_hover: bool,
    },
    Dock {
        #[serde(default)]
        apps: Vec<String>,
        #[serde(default = "default_true")]
        magnify: bool,
    },
    DockFolder {
        name: String,
        #[serde(default)]
        apps: Vec<String>,
    },
    Weather {
        #[serde(default = "default_celsius")]
        unit: WeatherUnit,
    },
    SystemMonitor {
        #[serde(default = "default_true")]
        show_cpu: bool,
        #[serde(default = "default_true")]
        show_memory: bool,
    },
}

/// The names of all kinds of part, as a preset writes them.
pub const PART_NAMES: &[&str] = &[
    "launcher-button",
    "tasks",
    "pinned-apps",
    "spacer",
    "separator",
    "clock",
    "calendar",
    "tray",
    "quick-settings",
    "volume",
    "network",
    "battery",
    "media",
    "notifications",
    "workspaces",
    "window-title",
    "app-menu",
    "show-desktop",
    "search",
    "island",
    "dock",
    "dock-folder",
    "weather",
    "system-monitor",
];

impl PartSpec {
    /// The name a preset uses for this kind of part.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::LauncherButton { .. } => "launcher-button",
            Self::Tasks { .. } => "tasks",
            Self::PinnedApps { .. } => "pinned-apps",
            Self::Spacer { .. } => "spacer",
            Self::Separator => "separator",
            Self::Clock { .. } => "clock",
            Self::Calendar { .. } => "calendar",
            Self::Tray { .. } => "tray",
            Self::QuickSettings { .. } => "quick-settings",
            Self::Volume { .. } => "volume",
            Self::Network { .. } => "network",
            Self::Battery { .. } => "battery",
            Self::Media { .. } => "media",
            Self::Notifications { .. } => "notifications",
            Self::Workspaces { .. } => "workspaces",
            Self::WindowTitle { .. } => "window-title",
            Self::AppMenu => "app-menu",
            Self::ShowDesktop => "show-desktop",
            Self::Search { .. } => "search",
            Self::Island { .. } => "island",
            Self::Dock { .. } => "dock",
            Self::DockFolder { .. } => "dock-folder",
            Self::Weather { .. } => "weather",
            Self::SystemMonitor { .. } => "system-monitor",
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_celsius() -> WeatherUnit {
    WeatherUnit::Celsius
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LauncherConfig {
    pub style: String,
    pub width: u16,
    pub recommended: bool,
}
