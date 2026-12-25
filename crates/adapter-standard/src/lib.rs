//! The window list on any compositor that offers `wlr-foreign-toplevel-management`, the Zohara compositor among them:
//! what is open, which is active, and activating, minimising, maximising and closing it.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;

use shell_adapter::{AdapterError, AdapterResult, CompositorAdapter};
use shell_model::{
    AppId, Capabilities, Event, Snapshot, WindowAction, WindowId, WindowInfo, WorkspaceAction,
    WorkspaceId, WorkspaceInfo,
};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_compositor, wl_registry, wl_seat, wl_surface},
};
use wayland_protocols::ext::workspace::v1::client::{
    ext_workspace_group_handle_v1::{self, ExtWorkspaceGroupHandleV1},
    ext_workspace_handle_v1::{self, ExtWorkspaceHandleV1},
    ext_workspace_manager_v1::{self, ExtWorkspaceManagerV1},
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
};

/// What a window says about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Told {
    title: String,
    app_id: String,
    active: bool,
    minimized: bool,
    maximized: bool,
    fullscreen: bool,
}

struct Window {
    id: u32,
    handle: Option<ZwlrForeignToplevelHandleV1>,
    /// Being collected until the next `done`.
    pending: Told,
    /// As of the last `done`; `None` before the first.
    known: Option<Told>,
}

struct Desktop {
    id: u32,
    handle: Option<ExtWorkspaceHandleV1>,
    name: String,
    active: bool,
}

/// The windows in the order they appeared, so that a taskbar does not reshuffle.
#[derive(Default)]
struct Shared {
    revision: u64,
    windows: Vec<Window>,
    /// In the order they were announced.
    desktops: Vec<Desktop>,
    senders: Vec<Sender<Event>>,
}

impl Shared {
    fn snapshot(&self) -> Snapshot {
        let windows = self
            .windows
            .iter()
            .filter_map(|w| {
                let told = w.known.as_ref()?;
                Some(WindowInfo {
                    id: WindowId(w.id.to_string()),
                    title: told.title.clone(),
                    app_id: (!told.app_id.is_empty()).then(|| AppId::from(told.app_id.as_str())),
                    workspace_id: None,
                    output_id: None,
                    active: told.active,
                    minimized: told.minimized,
                    maximized: told.maximized,
                    fullscreen: told.fullscreen,
                })
            })
            .collect();
        Snapshot {
            revision: self.revision,
            outputs: Vec::new(),
            workspaces: self
                .desktops
                .iter()
                .map(|d| WorkspaceInfo {
                    id: WorkspaceId(d.id.to_string()),
                    name: d.name.clone(),
                    active: d.active,
                })
                .collect(),
            windows,
        }
    }

    fn changed(&mut self) {
        self.revision += 1;
        let snapshot = self.snapshot();
        self.senders
            .retain(|s| s.send(Event::SnapshotReset(snapshot.clone())).is_ok());
    }

    fn desktop(&mut self, id: u32) -> Option<&mut Desktop> {
        self.desktops.iter_mut().find(|d| d.id == id)
    }

    fn window(&mut self, id: u32) -> Option<&mut Window> {
        self.windows.iter_mut().find(|w| w.id == id)
    }

    fn done(&mut self, id: u32) {
        let Some(window) = self.window(id) else {
            return;
        };
        if window.known.as_ref() != Some(&window.pending) {
            window.known = Some(window.pending.clone());
            self.changed();
        }
    }

    fn closed(&mut self, id: u32) {
        let before = self.windows.len();
        self.windows.retain(|w| {
            if w.id != id {
                return true;
            }
            if let Some(handle) = &w.handle {
                handle.destroy();
            }
            false
        });
        if self.windows.len() != before {
            self.changed();
        }
    }
}

/// The states of a window as the protocol sends them: 32-bit numbers one after the other.
fn read_states(bytes: &[u8], told: &mut Told) {
    use zwlr_foreign_toplevel_handle_v1::State;
    let numbers = bytes.as_chunks::<4>().0;
    let has = |wanted: State| {
        numbers
            .iter()
            .any(|b| u32::from_ne_bytes(*b) == wanted as u32)
    };
    told.maximized = has(State::Maximized);
    told.minimized = has(State::Minimized);
    told.active = has(State::Activated);
    told.fullscreen = has(State::Fullscreen);
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

struct Listener {
    shared: Arc<Mutex<Shared>>,
}

/// Implements `CompositorAdapter` with a thread that listens to the compositor.
pub struct StandardAdapter {
    connection: Connection,
    seat: wl_seat::WlSeat,
    /// Named with a button's place. The bar itself is on GTK's connection and cannot be named here; the Zohara
    /// compositor takes a surface that is no bar to mean points on the screens.
    place: Option<wl_surface::WlSurface>,
    /// Absent where the compositor does not list its virtual desktops.
    desktops: Option<ExtWorkspaceManagerV1>,
    shared: Arc<Mutex<Shared>>,
}

impl StandardAdapter {
    /// Connects to `WAYLAND_DISPLAY`; fails where the compositor does not list its windows.
    pub fn connect() -> Result<Self, String> {
        let connection =
            Connection::connect_to_env().map_err(|e| format!("wayland connect: {e}"))?;
        let (globals, mut queue) =
            registry_queue_init::<Listener>(&connection).map_err(|e| format!("registry: {e}"))?;
        let qh = queue.handle();
        let seat: wl_seat::WlSeat = globals
            .bind(&qh, 1..=1, ())
            .map_err(|e| format!("no seat: {e}"))?;
        let _manager: ZwlrForeignToplevelManagerV1 = globals
            .bind(&qh, 1..=3, ())
            .map_err(|e| format!("the compositor does not list its windows: {e}"))?;
        let place = globals
            .bind::<wl_compositor::WlCompositor, _, _>(&qh, 1..=4, ())
            .ok()
            .map(|c| c.create_surface(&qh, ()));
        let desktops: Option<ExtWorkspaceManagerV1> = globals.bind(&qh, 1..=1, ()).ok();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let mut listener = Listener {
            shared: Arc::clone(&shared),
        };
        // once for the windows, once for what they say about themselves
        for _ in 0..2 {
            queue
                .roundtrip(&mut listener)
                .map_err(|e| format!("window list: {e}"))?;
        }
        thread::Builder::new()
            .name("window-list".to_owned())
            .spawn(move || while queue.blocking_dispatch(&mut listener).is_ok() {})
            .map_err(|e| format!("thread: {e}"))?;
        Ok(Self {
            connection,
            seat,
            place,
            desktops,
            shared,
        })
    }
}

impl CompositorAdapter for StandardAdapter {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            window_list: true,
            window_minimize: true,
            window_maximize: true,
            window_close: true,
            workspaces: self.desktops.is_some(),
            launcher_key_bind: false,
            blur: false,
            window_corner_radius: false,
            screen_edge_autohide: false,
        }
    }

    fn snapshot(&self) -> Snapshot {
        lock(&self.shared).snapshot()
    }

    fn subscribe(&self) -> Receiver<Event> {
        let (tx, rx) = mpsc::channel();
        lock(&self.shared).senders.push(tx);
        rx
    }

    fn window(&self, id: &WindowId, action: WindowAction) -> AdapterResult<()> {
        let handle = {
            let shared = lock(&self.shared);
            shared
                .windows
                .iter()
                .find(|w| w.id.to_string() == id.0)
                .and_then(|w| w.handle.clone())
                .ok_or_else(|| AdapterError::NotFound(format!("window {}", id.0)))?
        };
        match action {
            WindowAction::Activate => {
                handle.unset_minimized();
                handle.activate(&self.seat);
            }
            WindowAction::Minimize(true) => handle.set_minimized(),
            WindowAction::Minimize(false) => handle.unset_minimized(),
            WindowAction::Maximize(true) => handle.set_maximized(),
            WindowAction::Maximize(false) => handle.unset_maximized(),
            WindowAction::Close => handle.close(),
            WindowAction::MinimizeTarget(rect) => {
                let Some(place) = &self.place else {
                    return Err(AdapterError::NotSupported("no surface to name".to_owned()));
                };
                // no size takes the place away
                let (x, y, w, h) = rect.map_or((0, 0, 0, 0), |r| {
                    let side = |n: u32| i32::try_from(n).unwrap_or(0);
                    (r.x, r.y, side(r.width), side(r.height))
                });
                handle.set_rectangle(place, x, y, w, h);
            }
            other => {
                return Err(AdapterError::NotSupported(format!(
                    "window action {other:?}"
                )));
            }
        }
        self.connection
            .flush()
            .map_err(|e| AdapterError::Disconnected(format!("wayland flush: {e}")))
    }

    fn workspace(&self, action: WorkspaceAction) -> AdapterResult<()> {
        let (Some(manager), WorkspaceAction::Activate(id)) = (&self.desktops, &action) else {
            return Err(AdapterError::NotSupported(format!(
                "no such thing with virtual desktops here: {action:?}"
            )));
        };
        let handle = lock(&self.shared)
            .desktops
            .iter()
            .find(|d| d.id.to_string() == id.0)
            .and_then(|d| d.handle.clone())
            .ok_or_else(|| AdapterError::NotFound(format!("desktop {}", id.0)))?;
        handle.activate();
        manager.commit();
        self.connection
            .flush()
            .map_err(|e| AdapterError::Disconnected(format!("wayland flush: {e}")))
    }

    fn bind_launcher_key(&self, _on: bool) -> AdapterResult<()> {
        Err(AdapterError::NotSupported(
            "the compositor has the keys".to_owned(),
        ))
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Listener {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for Listener {
    fn event(
        _: &mut Self,
        _: &wl_seat::WlSeat,
        _: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for Listener {
    fn event(
        state: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        event: zwlr_foreign_toplevel_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = event {
            // the number the handle was given when it was announced
            let id = toplevel.data::<u32>().copied();
            let mut shared = lock(&state.shared);
            if let Some(id) = id {
                shared.windows.push(Window {
                    id,
                    handle: Some(toplevel),
                    pending: Told::default(),
                    known: None,
                });
            }
        }
    }

    wayland_client::event_created_child!(Listener, ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, next_number()),
    ]);
}

impl Dispatch<ExtWorkspaceManagerV1, ()> for Listener {
    fn event(
        state: &mut Self,
        _: &ExtWorkspaceManagerV1,
        event: ext_workspace_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_workspace_manager_v1::Event as E;
        match event {
            E::Workspace { workspace } => {
                if let Some(id) = workspace.data::<u32>().copied() {
                    lock(&state.shared).desktops.push(Desktop {
                        id,
                        handle: Some(workspace),
                        name: String::new(),
                        active: false,
                    });
                }
            }
            E::Done => lock(&state.shared).changed(),
            _ => {}
        }
    }

    wayland_client::event_created_child!(Listener, ExtWorkspaceManagerV1, [
        ext_workspace_manager_v1::EVT_WORKSPACE_GROUP_OPCODE => (ExtWorkspaceGroupHandleV1, ()),
        ext_workspace_manager_v1::EVT_WORKSPACE_OPCODE => (ExtWorkspaceHandleV1, next_number()),
    ]);
}

impl Dispatch<ExtWorkspaceGroupHandleV1, ()> for Listener {
    fn event(
        _: &mut Self,
        _: &ExtWorkspaceGroupHandleV1,
        _: ext_workspace_group_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_compositor::WlCompositor, ()> for Listener {
    fn event(
        _: &mut Self,
        _: &wl_compositor::WlCompositor,
        _: wl_compositor::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for Listener {
    fn event(
        _: &mut Self,
        _: &wl_surface::WlSurface,
        _: wl_surface::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtWorkspaceHandleV1, u32> for Listener {
    fn event(
        state: &mut Self,
        handle: &ExtWorkspaceHandleV1,
        event: ext_workspace_handle_v1::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_workspace_handle_v1::Event as E;
        let mut shared = lock(&state.shared);
        match event {
            E::Name { name } => {
                if let Some(d) = shared.desktop(*id) {
                    d.name = name;
                }
            }
            E::State { state } => {
                if let Some(d) = shared.desktop(*id) {
                    d.active = matches!(state, wayland_client::WEnum::Value(s) if s.contains(ext_workspace_handle_v1::State::Active));
                }
            }
            E::Removed => {
                handle.destroy();
                shared.desktops.retain(|d| d.id != *id);
            }
            _ => {}
        }
    }
}

/// A number no window had before.
fn next_number() -> u32 {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl Dispatch<ZwlrForeignToplevelHandleV1, u32> for Listener {
    fn event(
        state: &mut Self,
        _: &ZwlrForeignToplevelHandleV1,
        event: zwlr_foreign_toplevel_handle_v1::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_foreign_toplevel_handle_v1::Event as E;
        let mut shared = lock(&state.shared);
        match event {
            E::Title { title } => {
                if let Some(w) = shared.window(*id) {
                    w.pending.title = title;
                }
            }
            E::AppId { app_id } => {
                if let Some(w) = shared.window(*id) {
                    w.pending.app_id = app_id;
                }
            }
            E::State { state } => {
                if let Some(w) = shared.window(*id) {
                    read_states(&state, &mut w.pending);
                }
            }
            E::Done => shared.done(*id),
            E::Closed => shared.closed(*id),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: u32) -> Window {
        Window {
            id,
            handle: None,
            pending: Told::default(),
            known: None,
        }
    }

    #[test]
    fn windows_appear_when_complete_and_keep_their_order() {
        let mut shared = Shared {
            windows: vec![window(1), window(2)],
            ..Default::default()
        };
        let (tx, rx) = mpsc::channel();
        shared.senders.push(tx);
        assert!(
            shared.snapshot().windows.is_empty(),
            "nothing before the first done"
        );
        shared.window(2).unwrap().pending.title = "Second".into();
        shared.done(2);
        shared.window(1).unwrap().pending.title = "First".into();
        shared.done(1);
        let titles: Vec<String> = shared
            .snapshot()
            .windows
            .into_iter()
            .map(|w| w.title)
            .collect();
        assert_eq!(titles, ["First", "Second"]);
        // an unchanged window says nothing
        shared.done(1);
        assert_eq!(rx.try_iter().count(), 2);
        shared.closed(1);
        shared.closed(99);
        assert_eq!(shared.snapshot().windows.len(), 1);
        assert_eq!(rx.try_iter().count(), 1);
    }

    #[test]
    fn states_are_read_from_their_numbers() {
        let mut told = Told::default();
        // activated is 2, maximised 0; a stray byte at the end is ignored
        let bytes: Vec<u8> = [2u32, 0]
            .iter()
            .flat_map(|n| n.to_ne_bytes())
            .chain([7])
            .collect();
        read_states(&bytes, &mut told);
        assert!(told.active && told.maximized && !told.minimized);
        read_states(&[], &mut told);
        assert!(!told.active && !told.maximized);
    }
}
