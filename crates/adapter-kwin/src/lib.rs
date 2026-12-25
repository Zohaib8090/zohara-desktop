//! KWin compositor adapter using `org_kde_plasma_window_management`,
//! `org_kde_plasma_virtual_desktop_management`, and `wl_output`.
//!
//! Connects to `WAYLAND_DISPLAY` and runs an event loop in a background thread.
//! Implements `CompositorAdapter` from `shell-adapter`.

pub mod settings;

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use shell_adapter::{AdapterError, AdapterResult, CompositorAdapter};
use shell_model::{
    Capabilities, Event, OutputId, OutputInfo, Snapshot, SurfaceRect, WindowAction, WindowId,
    WindowInfo, WorkspaceAction, WorkspaceId, WorkspaceInfo,
};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_output, wl_registry},
};
use wayland_protocols_plasma::{
    plasma_virtual_desktop::client::{
        org_kde_plasma_virtual_desktop, org_kde_plasma_virtual_desktop_management,
    },
    plasma_window_management::client::{org_kde_plasma_window, org_kde_plasma_window_management},
};

// State flags from the plasma-window-management protocol spec.
const STATE_ACTIVE: u32 = 0x1;
const STATE_MINIMIZED: u32 = 0x2;
const STATE_MAXIMIZED: u32 = 0x4;
const STATE_FULLSCREEN: u32 = 0x8;
const STATE_SKIP_TASKBAR: u32 = 0x1000;

/// Plain window data accumulated from protocol events.
#[derive(Debug, Clone, Default)]
struct WinData {
    title: String,
    app_id: String,
    flags: u32,
    uuid: String,
    /// True after InitialState event (window is fully ready).
    ready: bool,
}

/// Plain virtual desktop data accumulated from protocol events.
#[derive(Debug, Clone, Default)]
struct DesktopData {
    id: String,
    name: String,
    position: u32,
    active: bool,
    ready: bool,
}

/// Plain output data accumulated from `wl_output` events.
#[derive(Debug, Clone)]
struct OutputData {
    registry_name: u32,
    name: String,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    scale: f64,
    ready: bool,
}

impl OutputData {
    fn new(registry_name: u32) -> Self {
        Self {
            registry_name,
            name: format!("output-{registry_name}"),
            x: 0,
            y: 0,
            width: 0,
            height: 0,
            scale: 1.0,
            ready: false,
        }
    }

    fn output_id(&self) -> OutputId {
        OutputId(format!("wl-output-{}", self.registry_name))
    }

    fn to_info(&self) -> OutputInfo {
        OutputInfo {
            id: self.output_id(),
            name: self.name.clone(),
            geometry: SurfaceRect {
                x: self.x,
                y: self.y,
                width: self.width,
                height: self.height,
            },
            scale: self.scale,
            primary: false,
        }
    }
}

fn make_info(uuid: &str, w: &WinData) -> WindowInfo {
    WindowInfo {
        id: WindowId(uuid.to_owned()),
        title: w.title.clone(),
        app_id: if w.app_id.is_empty() {
            None
        } else {
            Some(w.app_id.clone().into())
        },
        workspace_id: None,
        output_id: None,
        active: w.flags & STATE_ACTIVE != 0,
        minimized: w.flags & STATE_MINIMIZED != 0,
        maximized: w.flags & STATE_MAXIMIZED != 0,
        fullscreen: w.flags & STATE_FULLSCREEN != 0,
    }
}

fn make_workspace_info(d: &DesktopData) -> WorkspaceInfo {
    WorkspaceInfo {
        id: WorkspaceId(d.id.clone()),
        name: d.name.clone(),
        active: d.active,
    }
}

/// Mutable state shared between the event-loop thread and the adapter handle.
struct Shared {
    revision: u64,
    /// keyed by UUID string
    windows: HashMap<String, WinData>,
    /// Proxies kept alive to send window requests (activate, minimize, close, etc.)
    win_proxies: HashMap<String, org_kde_plasma_window::OrgKdePlasmaWindow>,
    /// Virtual desktops keyed by desktop id string
    desktops: HashMap<String, DesktopData>,
    /// Virtual desktop proxies kept alive to send `request_activate`
    desktop_proxies: HashMap<String, org_kde_plasma_virtual_desktop::OrgKdePlasmaVirtualDesktop>,
    /// Outputs keyed by `wl_registry` global name
    outputs: HashMap<u32, OutputData>,
    /// Output proxies kept alive
    output_proxies: HashMap<u32, wl_output::WlOutput>,
    senders: Vec<Sender<Event>>,
}

impl Shared {
    fn snapshot(&self) -> Snapshot {
        let mut workspaces: Vec<&DesktopData> =
            self.desktops.values().filter(|d| d.ready).collect();
        workspaces.sort_by_key(|d| d.position);

        let mut outputs: Vec<&OutputData> = self.outputs.values().filter(|o| o.ready).collect();
        outputs.sort_by_key(|o| o.registry_name);

        Snapshot {
            revision: self.revision,
            outputs: outputs.into_iter().map(OutputData::to_info).collect(),
            workspaces: workspaces.into_iter().map(make_workspace_info).collect(),
            windows: self
                .windows
                .values()
                .filter(|w| w.ready && w.flags & STATE_SKIP_TASKBAR == 0)
                .map(|w| make_info(&w.uuid, w))
                .collect(),
        }
    }

    fn broadcast(&mut self, evt: Event) {
        self.senders.retain(|s| s.send(evt.clone()).is_ok());
    }

    fn bump(&mut self) {
        self.revision += 1;
    }
}

/// Wayland event-loop state (lives entirely on the event-loop thread).
struct WlState {
    shared: Arc<Mutex<Shared>>,
    /// WM global kept alive so we can call `get_window_by_uuid`.
    wm: Option<org_kde_plasma_window_management::OrgKdePlasmaWindowManagement>,
    /// Virtual desktop management global kept alive so we can call `get_virtual_desktop`.
    vdm: Option<org_kde_plasma_virtual_desktop_management::OrgKdePlasmaVirtualDesktopManagement>,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for WlState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == "wl_output" => {
                let proxy: wl_output::WlOutput = registry.bind(name, version.min(4), qh, name);
                let mut shared = state.shared.lock().unwrap_or_else(|e| e.into_inner());
                shared.output_proxies.insert(name, proxy);
                shared.outputs.insert(name, OutputData::new(name));
            }
            wl_registry::Event::GlobalRemove { name } => {
                let mut shared = state.shared.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(removed) = shared.outputs.remove(&name) {
                    let proxy = shared.output_proxies.remove(&name);
                    if removed.ready {
                        shared.bump();
                        let evt = Event::OutputRemoved {
                            revision: shared.revision,
                            id: removed.output_id(),
                        };
                        shared.broadcast(evt);
                    }
                    drop(shared);
                    if let Some(proxy) = proxy
                        && proxy.version() >= 3
                    {
                        proxy.release();
                    }
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_output::WlOutput, u32> for WlState {
    fn event(
        state: &mut Self,
        _proxy: &wl_output::WlOutput,
        event: wl_output::Event,
        registry_name: &u32,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        let mut shared = state.shared.lock().unwrap_or_else(|e| e.into_inner());
        let Some(out) = shared.outputs.get_mut(registry_name) else {
            return;
        };

        match event {
            wl_output::Event::Geometry { x, y, .. } => {
                out.x = x;
                out.y = y;
            }
            wl_output::Event::Mode {
                flags: WEnum::Value(mode_flags),
                width,
                height,
                ..
            } if mode_flags.contains(wl_output::Mode::Current) => {
                out.width = width.max(0) as u32;
                out.height = height.max(0) as u32;
            }
            wl_output::Event::Scale { factor } => {
                out.scale = f64::from(factor.max(1));
            }
            wl_output::Event::Name { name } => {
                out.name = name;
            }
            wl_output::Event::Done if !out.ready => {
                out.ready = true;
                let info = out.to_info();
                shared.bump();
                let evt = Event::OutputAdded {
                    revision: shared.revision,
                    output: info,
                };
                shared.broadcast(evt);
            }
            _ => {}
        }
    }
}

impl Dispatch<org_kde_plasma_window_management::OrgKdePlasmaWindowManagement, ()> for WlState {
    fn event(
        state: &mut Self,
        _proxy: &org_kde_plasma_window_management::OrgKdePlasmaWindowManagement,
        event: org_kde_plasma_window_management::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let org_kde_plasma_window_management::Event::WindowWithUuid { id: _, uuid } = event {
            // Create a proxy for this window and register it in the event queue.
            let proxy = state
                .wm
                .as_ref()
                .map(|wm| wm.get_window_by_uuid(uuid.clone(), qh, uuid.clone()));
            // Initialise data entry (the proxy events fill it in next).
            let mut shared = state.shared.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(proxy) = proxy {
                shared.win_proxies.insert(uuid.clone(), proxy);
            }
            let entry = shared.windows.entry(uuid.clone()).or_default();
            entry.uuid = uuid;
        }
    }
}

impl Dispatch<org_kde_plasma_window::OrgKdePlasmaWindow, String> for WlState {
    fn event(
        state: &mut Self,
        _proxy: &org_kde_plasma_window::OrgKdePlasmaWindow,
        event: org_kde_plasma_window::Event,
        uuid: &String,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        let mut shared = state.shared.lock().unwrap_or_else(|e| e.into_inner());

        match event {
            org_kde_plasma_window::Event::TitleChanged { title } => {
                if let Some(w) = shared.windows.get_mut(uuid)
                    && w.title != title
                {
                    w.title.clone_from(&title);
                    if w.ready {
                        let info = make_info(uuid, w);
                        shared.bump();
                        let evt = Event::WindowUpdated {
                            revision: shared.revision,
                            window: info,
                        };
                        shared.broadcast(evt);
                    }
                }
            }
            org_kde_plasma_window::Event::AppIdChanged { app_id } => {
                if let Some(w) = shared.windows.get_mut(uuid) {
                    w.app_id = app_id;
                }
            }
            org_kde_plasma_window::Event::StateChanged { flags } => {
                let prev = shared.windows.get(uuid).map(|w| w.flags);
                if let Some(w) = shared.windows.get_mut(uuid) {
                    w.flags = flags;
                    if w.ready && prev != Some(flags) {
                        let info = make_info(uuid, w);
                        shared.bump();
                        let evt = Event::WindowUpdated {
                            revision: shared.revision,
                            window: info,
                        };
                        shared.broadcast(evt);
                    }
                }
            }
            org_kde_plasma_window::Event::InitialState => {
                if let Some(w) = shared.windows.get_mut(uuid) {
                    w.ready = true;
                    if w.flags & STATE_SKIP_TASKBAR == 0 {
                        let info = make_info(uuid, w);
                        shared.bump();
                        let evt = Event::WindowAdded {
                            revision: shared.revision,
                            window: info,
                        };
                        shared.broadcast(evt);
                    }
                }
            }
            org_kde_plasma_window::Event::Unmapped => {
                shared.windows.remove(uuid);
                let proxy = shared.win_proxies.remove(uuid);
                shared.bump();
                let evt = Event::WindowRemoved {
                    revision: shared.revision,
                    id: WindowId(uuid.clone()),
                };
                shared.broadcast(evt);
                drop(shared);
                if let Some(proxy) = proxy {
                    proxy.destroy();
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<org_kde_plasma_virtual_desktop_management::OrgKdePlasmaVirtualDesktopManagement, ()>
    for WlState
{
    fn event(
        state: &mut Self,
        _proxy: &org_kde_plasma_virtual_desktop_management::OrgKdePlasmaVirtualDesktopManagement,
        event: org_kde_plasma_virtual_desktop_management::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            org_kde_plasma_virtual_desktop_management::Event::DesktopCreated {
                desktop_id,
                position,
            } => {
                let proxy = state
                    .vdm
                    .as_ref()
                    .map(|vdm| vdm.get_virtual_desktop(desktop_id.clone(), qh, desktop_id.clone()));
                let mut shared = state.shared.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(proxy) = proxy {
                    shared.desktop_proxies.insert(desktop_id.clone(), proxy);
                }
                let entry = shared.desktops.entry(desktop_id.clone()).or_default();
                entry.id = desktop_id;
                entry.position = position;
            }
            org_kde_plasma_virtual_desktop_management::Event::DesktopRemoved { desktop_id } => {
                let mut shared = state.shared.lock().unwrap_or_else(|e| e.into_inner());
                shared.desktops.remove(&desktop_id);
                shared.desktop_proxies.remove(&desktop_id);
                shared.bump();
                let evt = Event::WorkspaceRemoved {
                    revision: shared.revision,
                    id: WorkspaceId(desktop_id),
                };
                shared.broadcast(evt);
            }
            _ => {}
        }
    }
}

impl Dispatch<org_kde_plasma_virtual_desktop::OrgKdePlasmaVirtualDesktop, String> for WlState {
    fn event(
        state: &mut Self,
        _proxy: &org_kde_plasma_virtual_desktop::OrgKdePlasmaVirtualDesktop,
        event: org_kde_plasma_virtual_desktop::Event,
        id: &String,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        let mut shared = state.shared.lock().unwrap_or_else(|e| e.into_inner());
        match event {
            org_kde_plasma_virtual_desktop::Event::DesktopId { desktop_id } => {
                if let Some(d) = shared.desktops.get_mut(id) {
                    d.id = desktop_id;
                }
            }
            org_kde_plasma_virtual_desktop::Event::Name { name } => {
                if let Some(d) = shared.desktops.get_mut(id) {
                    d.name = name;
                }
            }
            org_kde_plasma_virtual_desktop::Event::Activated => {
                for (key, d) in &mut shared.desktops {
                    d.active = key == id;
                }
                if shared.desktops.get(id).is_some_and(|d| d.ready) {
                    shared.bump();
                    let evt = Event::WorkspaceActivated {
                        revision: shared.revision,
                        id: WorkspaceId(id.clone()),
                    };
                    shared.broadcast(evt);
                }
            }
            org_kde_plasma_virtual_desktop::Event::Deactivated => {
                if let Some(d) = shared.desktops.get_mut(id) {
                    d.active = false;
                }
            }
            org_kde_plasma_virtual_desktop::Event::Done => {
                if let Some(d) = shared.desktops.get_mut(id)
                    && !d.ready
                {
                    d.ready = true;
                    let info = make_workspace_info(d);
                    shared.bump();
                    let evt = Event::WorkspaceAdded {
                        revision: shared.revision,
                        workspace: info,
                    };
                    shared.broadcast(evt);
                }
            }
            _ => {}
        }
    }
}

/// A live connection to KWin via Plasma Wayland protocols.
pub struct KWinAdapter {
    conn: Connection,
    shared: Arc<Mutex<Shared>>,
    vdm: Option<org_kde_plasma_virtual_desktop_management::OrgKdePlasmaVirtualDesktopManagement>,
    _thread: thread::JoinHandle<()>,
}

impl KWinAdapter {
    /// Connect to `WAYLAND_DISPLAY` and start the event loop thread.
    pub fn connect() -> Result<Self, String> {
        let conn = Connection::connect_to_env().map_err(|e| format!("wayland connect: {e}"))?;

        let shared = Arc::new(Mutex::new(Shared {
            revision: 0,
            windows: HashMap::new(),
            win_proxies: HashMap::new(),
            desktops: HashMap::new(),
            desktop_proxies: HashMap::new(),
            outputs: HashMap::new(),
            output_proxies: HashMap::new(),
            senders: vec![],
        }));

        let (globals, mut queue) =
            registry_queue_init::<WlState>(&conn).map_err(|e| format!("registry init: {e}"))?;

        let qh = queue.handle();

        let wm: org_kde_plasma_window_management::OrgKdePlasmaWindowManagement = globals
            .bind(&qh, 1..=18, ())
            .map_err(|e| format!("bind org_kde_plasma_window_management: {e}"))?;

        let vdm: Option<
            org_kde_plasma_virtual_desktop_management::OrgKdePlasmaVirtualDesktopManagement,
        > = globals.bind(&qh, 1..=2, ()).ok();

        // Bind all initial wl_output globals.
        {
            let list = globals.contents().clone_list();
            let registry = globals.registry();
            let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
            for g in list {
                if g.interface == "wl_output" {
                    let proxy: wl_output::WlOutput =
                        registry.bind(g.name, g.version.min(4), &qh, g.name);
                    s.output_proxies.insert(g.name, proxy);
                    s.outputs.insert(g.name, OutputData::new(g.name));
                }
            }
        }

        let mut ws = WlState {
            shared: Arc::clone(&shared),
            wm: Some(wm),
            vdm: vdm.clone(),
        };

        // Two roundtrips:
        // 1st: gets window_with_uuid, desktop_created, and wl_output events.
        // 2nd: gets per-window and per-desktop initial state events.
        queue
            .roundtrip(&mut ws)
            .map_err(|e| format!("roundtrip 1: {e}"))?;
        queue
            .roundtrip(&mut ws)
            .map_err(|e| format!("roundtrip 2: {e}"))?;

        let thread = thread::Builder::new()
            .name("kwin-adapter".to_owned())
            .spawn(move || {
                let mut state = ws;
                loop {
                    if queue.blocking_dispatch(&mut state).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| format!("spawn: {e}"))?;

        Ok(Self {
            conn,
            shared,
            vdm,
            _thread: thread,
        })
    }
}

impl CompositorAdapter for KWinAdapter {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            window_list: true,
            window_minimize: true,
            window_maximize: true,
            window_close: true,
            workspaces: self.vdm.is_some(),
            launcher_key_bind: false,
            blur: false,
            window_corner_radius: false,
            screen_edge_autohide: false,
        }
    }

    fn snapshot(&self) -> Snapshot {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .snapshot()
    }

    fn subscribe(&self) -> Receiver<Event> {
        let (tx, rx) = mpsc::channel();
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .senders
            .push(tx);
        rx
    }

    fn window(&self, id: &WindowId, action: WindowAction) -> AdapterResult<()> {
        let proxy = {
            let shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            shared
                .win_proxies
                .get(&id.0)
                .cloned()
                .ok_or_else(|| AdapterError::NotFound(format!("window {}", id.0)))?
        };

        match action {
            WindowAction::Activate => {
                proxy.set_state(STATE_ACTIVE, STATE_ACTIVE);
            }
            WindowAction::Minimize(min) => {
                proxy.set_state(STATE_MINIMIZED, if min { STATE_MINIMIZED } else { 0 });
            }
            WindowAction::Maximize(max) => {
                proxy.set_state(STATE_MAXIMIZED, if max { STATE_MAXIMIZED } else { 0 });
            }
            WindowAction::Close => {
                proxy.close();
            }
            WindowAction::MoveTo(ws_id) => {
                proxy.request_enter_virtual_desktop(ws_id.0);
            }
            _ => {
                return Err(AdapterError::NotSupported(format!(
                    "window action {action:?} not supported"
                )));
            }
        }

        self.conn
            .flush()
            .map_err(|e| AdapterError::Disconnected(format!("wayland flush: {e}")))
    }

    fn workspace(&self, action: WorkspaceAction) -> AdapterResult<()> {
        let vdm = self.vdm.as_ref().ok_or_else(|| {
            AdapterError::NotSupported(
                "org_kde_plasma_virtual_desktop_management not available".to_owned(),
            )
        })?;

        match action {
            WorkspaceAction::Activate(id) => {
                let proxy = {
                    let shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
                    shared
                        .desktop_proxies
                        .get(&id.0)
                        .cloned()
                        .ok_or_else(|| AdapterError::NotFound(format!("workspace {}", id.0)))?
                };
                proxy.request_activate();
            }
            WorkspaceAction::Add { name } => {
                let count = {
                    let shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
                    shared.desktops.len() as u32
                };
                vdm.request_create_virtual_desktop(name, count);
            }
            WorkspaceAction::Remove(id) => {
                vdm.request_remove_virtual_desktop(id.0);
            }
            _ => {
                return Err(AdapterError::NotSupported(format!(
                    "workspace action {action:?} not supported"
                )));
            }
        }

        self.conn
            .flush()
            .map_err(|e| AdapterError::Disconnected(format!("wayland flush: {e}")))
    }

    fn bind_launcher_key(&self, _on: bool) -> AdapterResult<()> {
        Err(AdapterError::NotSupported(
            "launcher key binding not yet implemented".to_owned(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_filters_unready_and_skip_taskbar() {
        let mut shared = Shared {
            revision: 3,
            windows: HashMap::new(),
            win_proxies: HashMap::new(),
            desktops: HashMap::new(),
            desktop_proxies: HashMap::new(),
            outputs: HashMap::new(),
            output_proxies: HashMap::new(),
            senders: vec![],
        };
        shared.windows.insert(
            "u1".to_owned(),
            WinData {
                title: "Normal".to_owned(),
                app_id: "org.example.App".to_owned(),
                flags: STATE_ACTIVE,
                uuid: "u1".to_owned(),
                ready: true,
            },
        );
        shared.windows.insert(
            "u2".to_owned(),
            WinData {
                title: "Unready".to_owned(),
                app_id: String::new(),
                flags: 0,
                uuid: "u2".to_owned(),
                ready: false,
            },
        );
        shared.windows.insert(
            "u3".to_owned(),
            WinData {
                title: "Panel".to_owned(),
                app_id: String::new(),
                flags: STATE_SKIP_TASKBAR,
                uuid: "u3".to_owned(),
                ready: true,
            },
        );

        let snap = shared.snapshot();
        assert_eq!(snap.revision, 3);
        assert_eq!(snap.windows.len(), 1);
        assert_eq!(snap.windows[0].id, WindowId("u1".to_owned()));
        assert!(snap.windows[0].active);
        assert!(!snap.windows[0].minimized);
    }
}
