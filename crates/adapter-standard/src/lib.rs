//! The window list on any compositor that offers `wlr-foreign-toplevel-management`, the Zohara compositor among them:
//! what is open, which is active, and activating, minimising, maximising and closing it.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;

use shell_adapter::{AdapterError, AdapterResult, CompositorAdapter};
use shell_model::{
    AppId, Capabilities, Event, Snapshot, WindowAction, WindowId, WindowInfo, WorkspaceAction,
};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_registry, wl_seat},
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
}

struct Window {
    id: u32,
    handle: Option<ZwlrForeignToplevelHandleV1>,
    /// Being collected until the next `done`.
    pending: Told,
    /// As of the last `done`; `None` before the first.
    known: Option<Told>,
}

/// The windows in the order they appeared, so that a taskbar does not reshuffle.
#[derive(Default)]
struct Shared {
    revision: u64,
    windows: Vec<Window>,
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
                })
            })
            .collect();
        Snapshot {
            revision: self.revision,
            outputs: Vec::new(),
            workspaces: Vec::new(),
            windows,
        }
    }

    fn changed(&mut self) {
        self.revision += 1;
        let snapshot = self.snapshot();
        self.senders
            .retain(|s| s.send(Event::SnapshotReset(snapshot.clone())).is_ok());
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
            workspaces: false,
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
        Err(AdapterError::NotSupported(format!(
            "no virtual desktops here: {action:?}"
        )))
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
