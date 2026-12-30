//! Traits and test fakes for compositor, surface, desktop settings, and system services.
//! No protocol objects, GTK types, or D-Bus paths appear in any signature.

pub mod fakes;

use std::fmt;
use std::sync::mpsc::Receiver;

use shell_model::{
    AppId, AudioDeviceId, Capabilities, DesktopValues, Event, NetworkId, NotificationId,
    RestoreToken, Snapshot, SurfaceId, SurfaceSpec, TakeoverPlan, TrayItemId, WindowAction,
    WindowId, WorkspaceAction,
};

/// Errors returned by adapters and services.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterError {
    NotSupported(String),
    NotFound(String),
    InvalidArgument(String),
    Disconnected(String),
}

impl fmt::Display for AdapterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSupported(msg) => write!(f, "not supported: {msg}"),
            Self::NotFound(msg) => write!(f, "not found: {msg}"),
            Self::InvalidArgument(msg) => write!(f, "invalid argument: {msg}"),
            Self::Disconnected(msg) => write!(f, "disconnected: {msg}"),
        }
    }
}

impl std::error::Error for AdapterError {}

pub type AdapterResult<T> = Result<T, AdapterError>;

/// Compositor backend trait implemented by KWin and standard Wayland adapters.
pub trait CompositorAdapter: Send + Sync {
    fn capabilities(&self) -> Capabilities;
    fn snapshot(&self) -> Snapshot;
    fn subscribe(&self) -> Receiver<Event>;
    fn window(&self, id: &WindowId, action: WindowAction) -> AdapterResult<()>;
    fn workspace(&self, action: WorkspaceAction) -> AdapterResult<()>;
    fn bind_launcher_key(&self, on: bool) -> AdapterResult<()>;
}

/// Handle to a placed shell surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceHandle {
    pub id: SurfaceId,
}

/// Layer-shell surface placement host (UI thread only).
pub trait SurfaceHost {
    fn place(&self, spec: &SurfaceSpec) -> AdapterResult<SurfaceHandle>;
}

/// Allow-listed desktop settings apply/restore.
pub trait DesktopSettings: Send + Sync {
    fn apply(&self, wanted: &DesktopValues) -> AdapterResult<RestoreToken>;
    fn restore(&self, token: &RestoreToken) -> AdapterResult<()>;
}

/// Host desktop panel takeover and restore.
pub trait SessionIntegration: Send + Sync {
    fn takeover(&self, plan: &TakeoverPlan) -> AdapterResult<RestoreToken>;
    fn restore(&self, token: &RestoreToken) -> AdapterResult<()>;
}

/// Plain copy of an installed application entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    pub id: AppId,
    /// The entry's `StartupWMClass`: what its windows call themselves when that is not the id.
    pub wm_class: Option<String>,
    pub name: String,
    pub icon: Option<String>,
    pub categories: Vec<String>,
}

/// An action a program's `.desktop` file offers, such as "New private window": its id and the name to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppAction {
    pub id: String,
    pub name: String,
}

/// What a program's `.desktop` file says about its windows: whether it allows one main window, and the window class
/// its windows carry when that is not its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowHint {
    /// SingleMainWindow=true or X-GNOME-SingleWindow=true: a second start brings the window forward instead.
    pub single: bool,
    /// StartupWMClass, when the entry gives one.
    pub wm_class: Option<String>,
}

pub trait AppsService: Send + Sync {
    fn list_apps(&self) -> Vec<AppEntry>;
    fn launch(&self, id: &AppId) -> AdapterResult<()>;
    /// What the entry says about its windows. A service that does not know the entry says nothing.
    fn window_hint(&self, _id: &AppId) -> Option<WindowHint> {
        None
    }
    /// The actions the program's `.desktop` file offers, in the file's order. A service without them offers none.
    fn actions(&self, _id: &AppId) -> Vec<AppAction> {
        Vec::new()
    }
    /// Starts one of those actions. A service without actions cannot.
    fn launch_action(&self, _id: &AppId, action: &str) -> AdapterResult<()> {
        Err(AdapterError::NotFound(format!("action {action}")))
    }
    /// Which graphics card each app prefers, by app id: "auto", "hybrid", "intel" or "nvidia". Replaces what was set
    /// before; a service that cannot start apps in a chosen way ignores it.
    fn set_gpu_preferences(&self, _preferences: std::collections::BTreeMap<String, String>) {}
    /// Programs to offer first ("Recommended" in the start menu), the best first. They may include one that is not
    /// installed any more. A service that knows of none offers none.
    fn suggested(&self) -> Vec<AppId> {
        Vec::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayItem {
    pub id: TrayItemId,
    pub title: String,
    pub icon: Option<String>,
}

pub trait TrayService: Send + Sync {
    fn items(&self) -> Vec<TrayItem>;
    fn activate(&self, id: &TrayItemId) -> AdapterResult<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationItem {
    pub id: NotificationId,
    pub app_name: String,
    pub summary: String,
    pub body: String,
    pub actions: Vec<String>,
}

pub trait NotificationsService: Send + Sync {
    fn list(&self) -> Vec<NotificationItem>;
    fn dismiss(&self, id: &NotificationId) -> AdapterResult<()>;
    fn invoke_action(&self, id: &NotificationId, action: &str) -> AdapterResult<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    pub id: AudioDeviceId,
    pub name: String,
    pub volume_percent: u8,
    pub muted: bool,
}

pub trait AudioService: Send + Sync {
    fn default_output(&self) -> Option<AudioDevice>;
    fn set_volume(&self, id: &AudioDeviceId, volume_percent: u8) -> AdapterResult<()>;
    fn set_muted(&self, id: &AudioDeviceId, muted: bool) -> AdapterResult<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkInfo {
    pub id: NetworkId,
    pub name: String,
    pub connected: bool,
}

pub trait NetworkService: Send + Sync {
    fn connections(&self) -> Vec<NetworkInfo>;
    fn connect(&self, id: &NetworkId) -> AdapterResult<()>;
    fn disconnect(&self, id: &NetworkId) -> AdapterResult<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerState {
    pub battery_percent: Option<u8>,
    pub on_ac: bool,
    pub brightness_percent: u8,
}

pub trait PowerService: Send + Sync {
    fn state(&self) -> PowerState;
    fn set_brightness(&self, percent: u8) -> AdapterResult<()>;
}
