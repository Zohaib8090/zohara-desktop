//! Plain data types for Zohara Shell: ids, snapshots, events, commands, and presets.
//! Contains no GTK, Wayland, or D-Bus types.

pub mod bluez;
pub mod calc;
pub mod calendar;
pub mod colour_pick;
pub mod lock_notes;
pub mod choices;
pub mod clipboard;
pub mod emoji;
pub mod links;
pub mod focus;
pub mod keyboard_theme;
pub mod launching;
pub mod marks;
pub mod markup;
pub mod osk;
pub mod osk_auto;
pub mod osk_shape;
pub mod osk_theme;
pub mod polkit;
pub mod preset;
pub mod privacy;
pub mod quick_tiles;
pub mod quiet;
pub mod record;
pub mod removable;
pub mod screenshot;
pub mod search;
pub mod session_end;
pub mod settings_pages;
pub mod settings_notice;
pub mod shortcuts;
pub mod share;
pub mod taskbar;
pub mod thumbs;
pub mod tray;

use serde::{Deserialize, Serialize};

macro_rules! id_type {
    ($name:ident, $doc:expr) => {
        #[doc = $doc]
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub struct $name(pub String);

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self(value.to_owned())
            }
        }

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self(value)
            }
        }
    };
}

id_type!(WindowId, "Opaque identifier for a top-level window.");
id_type!(
    WorkspaceId,
    "Opaque identifier for a workspace / virtual desktop."
);
id_type!(OutputId, "Opaque identifier for a display output.");
id_type!(SurfaceId, "Opaque identifier for a shell layer surface.");
id_type!(AppId, "Opaque identifier for an application (.desktop id).");
id_type!(TrayItemId, "Opaque identifier for a system tray item.");
id_type!(NotificationId, "Opaque identifier for a notification.");
id_type!(AudioDeviceId, "Opaque identifier for an audio device.");
id_type!(NetworkId, "Opaque identifier for a network connection.");
id_type!(
    RestoreToken,
    "Opaque token used to restore previous desktop settings or panels."
);

/// Logical rectangle in compositor coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurfaceRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Capabilities supported by the active compositor / session backend.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    pub window_list: bool,
    pub window_minimize: bool,
    pub window_maximize: bool,
    pub window_close: bool,
    pub workspaces: bool,
    pub launcher_key_bind: bool,
    pub blur: bool,
    pub window_corner_radius: bool,
    pub screen_edge_autohide: bool,
}

/// Physical or virtual display output description.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutputInfo {
    pub id: OutputId,
    pub name: String,
    pub geometry: SurfaceRect,
    pub scale: f64,
    pub primary: bool,
}

/// Top-level window state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowInfo {
    pub id: WindowId,
    pub title: String,
    pub app_id: Option<AppId>,
    pub workspace_id: Option<WorkspaceId>,
    pub output_id: Option<OutputId>,
    pub active: bool,
    pub minimized: bool,
    pub maximized: bool,
    /// Fills its whole screen, over the bars. False where the compositor does not say.
    #[serde(default)]
    pub fullscreen: bool,
}

/// Workspace / virtual desktop state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceInfo {
    pub id: WorkspaceId,
    pub name: String,
    pub active: bool,
}

/// Full point-in-time compositor state.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub revision: u64,
    pub outputs: Vec<OutputInfo>,
    pub workspaces: Vec<WorkspaceInfo>,
    pub windows: Vec<WindowInfo>,
}

/// Ordered compositor state change events.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Event {
    SnapshotReset(Snapshot),
    OutputAdded {
        revision: u64,
        output: OutputInfo,
    },
    OutputRemoved {
        revision: u64,
        id: OutputId,
    },
    WorkspaceAdded {
        revision: u64,
        workspace: WorkspaceInfo,
    },
    WorkspaceActivated {
        revision: u64,
        id: WorkspaceId,
    },
    WorkspaceRemoved {
        revision: u64,
        id: WorkspaceId,
    },
    WindowAdded {
        revision: u64,
        window: WindowInfo,
    },
    WindowUpdated {
        revision: u64,
        window: WindowInfo,
    },
    WindowRemoved {
        revision: u64,
        id: WindowId,
    },
    LauncherKeyPressed,
    Reconnected {
        revision: u64,
    },
}

/// Commands that target a window.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowAction {
    Activate,
    Minimize(bool),
    Maximize(bool),
    Close,
    MoveTo(WorkspaceId),
    MinimizeTarget(Option<SurfaceRect>),
}

/// Commands that target workspaces.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkspaceAction {
    Activate(WorkspaceId),
    Add { name: String },
    Remove(WorkspaceId),
}

/// Specification for placing a shell surface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurfaceSpec {
    pub id: SurfaceId,
    pub output: Option<OutputId>,
    pub edge: preset::Edge,
    pub size: u16,
    pub reserved_space: u16,
    pub floating: bool,
    pub auto_hide: bool,
    pub blur: bool,
}

/// Allow-listed desktop settings values applied to the underlying session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopValues {
    pub entries: Vec<(String, String)>,
}

/// Plan for taking over host desktop panels.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TakeoverPlan {
    pub auto_hide_existing_panels: bool,
    pub remove_existing_panels: bool,
}

#[cfg(test)]
mod tests {
    use super::preset::*;

    #[test]
    fn f3_preset_v1_model_covers_all_parts() {
        let all_parts = vec![
            PartSpec::LauncherButton { icon: None },
            PartSpec::TaskView,
            PartSpec::Tasks {
                pinned: vec!["org.kde.dolphin".into(), "firefox".into()],
                group: true,
                thumbnails: true,
            },
            PartSpec::PinnedApps {
                apps: vec!["org.kde.konsole".into()],
            },
            PartSpec::Spacer { flex: true },
            PartSpec::Separator,
            PartSpec::Clock {
                show_date: true,
                use_24h: true,
                zones: Vec::new(),
            },
            PartSpec::Calendar {
                show_week_numbers: false,
            },
            PartSpec::Tray {
                max_visible: Some(8),
                hidden: Vec::new(),
                spacing: None,
                hover: false,
            },
            PartSpec::QuickSettings { compact: false },
            PartSpec::Volume {
                show_percentage: true,
            },
            PartSpec::Network { show_name: false },
            PartSpec::Battery {
                show_percentage: true,
            },
            PartSpec::Media { show_art: true },
            PartSpec::Notifications { show_count: true },
            PartSpec::Drives,
            PartSpec::Workspaces { show_names: true },
            PartSpec::WindowTitle {
                max_chars: Some(40),
            },
            PartSpec::AppMenu,
            PartSpec::ShowDesktop,
            PartSpec::KeyboardLayout,
            PartSpec::Search {
                placeholder: Some("Search".into()),
            },
            PartSpec::Island {
                expand_on_hover: true,
            },
            PartSpec::DockFolder {
                name: "Tools".into(),
                apps: vec!["org.kde.kate".into()],
            },
            PartSpec::Weather {
                unit: WeatherUnit::Celsius,
            },
            PartSpec::SystemMonitor {
                show_cpu: true,
                show_memory: true,
            },
        ];
        assert_eq!(all_parts.len(), 26);

        let preset = Preset {
            schema: 1,
            meta: PresetMeta {
                id: "windows11-style".into(),
                name: "Windows 11 style".into(),
                author: "Zohara".into(),
                description: "Centred taskbar and the new Start menu".into(),
            },
            look: LookConfig {
                mode: ThemeMode::Dark,
                accent: "#4c8dff".into(),
                font: FontConfig {
                    family: "Inter".into(),
                    size: 10,
                },
                icons: "Fluent-dark".into(),
                wallpaper: Some("assets/wall.jpg".into()),
                motion: 1.0,
                glass: GlassConfig {
                    opacity: 0.58,
                    blur: true,
                    radius: 14,
                },
            },
            windows: WindowsConfig {
                buttons: WindowButtonsSide::Right,
                button_style: "round".into(),
                corner_radius: 10,
                open_animation: "scale".into(),
                minimize_animation: "squash".into(),
                tiling: TilingMode::Off,
                gap: 8,
            },
            bar: vec![BarConfig {
                id: "taskbar".into(),
                screen: BarScreen::All,
                edge: Edge::Bottom,
                size: 48,
                length: BarLength::Fill,
                align: BarAlign::Center,
                floating: false,
                margin: 0,
                visibility: BarVisibility::Always,
                part: all_parts,
                sizes: Default::default(),
            }],
            launcher: LauncherConfig {
                rank_by_use: true,
                emoji: true,
                web_search: "duckduckgo".into(),
                end_programs: true,
                links: Vec::new(),
                style: "grid-with-folders".into(),
                width: 720,
                recommended: true,
            },
            ui: Default::default(),
            gpu: Default::default(),
            sounds: Default::default(),
            taskbar: Default::default(),
            clock: Default::default(),
            osd: Default::default(),
            notifications: Default::default(),
        };

        assert_eq!(preset.schema, 1);
        assert_eq!(preset.bar.len(), 1);
        assert_eq!(preset.bar[0].part.len(), 26);
    }
}
