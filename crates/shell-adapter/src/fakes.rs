//! In-memory fake implementations of adapter and service traits for deterministic tests.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, Sender};

use shell_model::{
    AppId, AudioDeviceId, Capabilities, DesktopValues, Event, NetworkId, NotificationId, OutputId,
    OutputInfo, RestoreToken, Snapshot, TrayItemId, WindowAction, WindowId, WindowInfo,
    WorkspaceAction, WorkspaceId, WorkspaceInfo,
};

use crate::{
    AdapterError, AdapterResult, AppEntry, AppsService, AudioDevice, AudioService,
    CompositorAdapter, DesktopSettings, NetworkInfo, NetworkService, NotificationItem,
    NotificationsService, PowerService, PowerState, TrayItem, TrayService,
};

#[derive(Debug, Default)]
struct FakeCompositorState {
    capabilities: Capabilities,
    snapshot: Snapshot,
    subscribers: Vec<Sender<Event>>,
    launcher_key_bound: bool,
    connected: bool,
}

/// Fake compositor adapter for unit and integration tests.
pub struct FakeCompositorAdapter {
    state: Mutex<FakeCompositorState>,
}

impl FakeCompositorAdapter {
    pub fn new(capabilities: Capabilities) -> Self {
        Self {
            state: Mutex::new(FakeCompositorState {
                capabilities,
                connected: true,
                ..Default::default()
            }),
        }
    }

    pub fn add_output(&self, output: OutputInfo) -> AdapterResult<()> {
        let mut guard = self.lock_state()?;
        guard.snapshot.revision += 1;
        let rev = guard.snapshot.revision;
        guard.snapshot.outputs.push(output.clone());
        emit(
            &mut guard.subscribers,
            Event::OutputAdded {
                revision: rev,
                output,
            },
        );
        Ok(())
    }

    pub fn remove_output(&self, id: &OutputId) -> AdapterResult<()> {
        let mut guard = self.lock_state()?;
        let before = guard.snapshot.outputs.len();
        guard.snapshot.outputs.retain(|o| &o.id != id);
        if guard.snapshot.outputs.len() == before {
            return Err(AdapterError::NotFound(id.0.clone()));
        }
        guard.snapshot.revision += 1;
        let rev = guard.snapshot.revision;
        emit(
            &mut guard.subscribers,
            Event::OutputRemoved {
                revision: rev,
                id: id.clone(),
            },
        );
        Ok(())
    }

    pub fn add_window(&self, window: WindowInfo) -> AdapterResult<()> {
        let mut guard = self.lock_state()?;
        guard.snapshot.revision += 1;
        let rev = guard.snapshot.revision;
        guard.snapshot.windows.push(window.clone());
        emit(
            &mut guard.subscribers,
            Event::WindowAdded {
                revision: rev,
                window,
            },
        );
        Ok(())
    }

    pub fn trigger_launcher_key(&self) -> AdapterResult<()> {
        let mut guard = self.lock_state()?;
        if !guard.launcher_key_bound {
            return Err(AdapterError::InvalidArgument(
                "launcher key not bound".into(),
            ));
        }
        emit(&mut guard.subscribers, Event::LauncherKeyPressed);
        Ok(())
    }

    /// Simulates a compositor disconnect followed by a reconnect that delivers a fresh snapshot.
    pub fn simulate_reconnect(&self) -> AdapterResult<()> {
        let mut guard = self.lock_state()?;
        guard.connected = true;
        guard.snapshot.revision += 1;
        let rev = guard.snapshot.revision;
        let snap = guard.snapshot.clone();
        emit(&mut guard.subscribers, Event::Reconnected { revision: rev });
        emit(&mut guard.subscribers, Event::SnapshotReset(snap));
        Ok(())
    }

    fn lock_state(&self) -> AdapterResult<std::sync::MutexGuard<'_, FakeCompositorState>> {
        self.state
            .lock()
            .map_err(|_| AdapterError::Disconnected("state mutex poisoned".into()))
    }
}

fn emit(subscribers: &mut Vec<Sender<Event>>, event: Event) {
    subscribers.retain(|tx| tx.send(event.clone()).is_ok());
}

impl CompositorAdapter for FakeCompositorAdapter {
    fn capabilities(&self) -> Capabilities {
        self.state
            .lock()
            .map(|g| g.capabilities.clone())
            .unwrap_or_default()
    }

    fn snapshot(&self) -> Snapshot {
        self.state
            .lock()
            .map(|g| g.snapshot.clone())
            .unwrap_or_default()
    }

    fn subscribe(&self) -> Receiver<Event> {
        let (tx, rx) = mpsc::channel();
        if let Ok(mut guard) = self.state.lock() {
            guard.subscribers.push(tx);
        }
        rx
    }

    fn window(&self, id: &WindowId, action: WindowAction) -> AdapterResult<()> {
        let mut guard = self.lock_state()?;
        let idx = guard
            .snapshot
            .windows
            .iter()
            .position(|w| &w.id == id)
            .ok_or_else(|| AdapterError::NotFound(id.0.clone()))?;

        match action {
            WindowAction::Activate => {
                for (i, w) in guard.snapshot.windows.iter_mut().enumerate() {
                    w.active = i == idx;
                    if i == idx {
                        w.minimized = false;
                    }
                }
                guard.snapshot.revision += 1;
                let rev = guard.snapshot.revision;
                let updated = guard.snapshot.windows[idx].clone();
                emit(
                    &mut guard.subscribers,
                    Event::WindowUpdated {
                        revision: rev,
                        window: updated,
                    },
                );
            }
            WindowAction::Minimize(min) => {
                guard.snapshot.windows[idx].minimized = min;
                if min {
                    guard.snapshot.windows[idx].active = false;
                }
                guard.snapshot.revision += 1;
                let rev = guard.snapshot.revision;
                let updated = guard.snapshot.windows[idx].clone();
                emit(
                    &mut guard.subscribers,
                    Event::WindowUpdated {
                        revision: rev,
                        window: updated,
                    },
                );
            }
            WindowAction::Maximize(max) => {
                guard.snapshot.windows[idx].maximized = max;
                guard.snapshot.revision += 1;
                let rev = guard.snapshot.revision;
                let updated = guard.snapshot.windows[idx].clone();
                emit(
                    &mut guard.subscribers,
                    Event::WindowUpdated {
                        revision: rev,
                        window: updated,
                    },
                );
            }
            WindowAction::MoveTo(ws) => {
                guard.snapshot.windows[idx].workspace_id = Some(ws);
                guard.snapshot.revision += 1;
                let rev = guard.snapshot.revision;
                let updated = guard.snapshot.windows[idx].clone();
                emit(
                    &mut guard.subscribers,
                    Event::WindowUpdated {
                        revision: rev,
                        window: updated,
                    },
                );
            }
            WindowAction::MinimizeTarget(_) => {}
            WindowAction::Close => {
                guard.snapshot.windows.remove(idx);
                guard.snapshot.revision += 1;
                let rev = guard.snapshot.revision;
                emit(
                    &mut guard.subscribers,
                    Event::WindowRemoved {
                        revision: rev,
                        id: id.clone(),
                    },
                );
            }
            _ => return Err(AdapterError::NotSupported("unknown window action".into())),
        }
        Ok(())
    }

    fn workspace(&self, action: WorkspaceAction) -> AdapterResult<()> {
        let mut guard = self.lock_state()?;
        match action {
            WorkspaceAction::Add { name } => {
                let id = WorkspaceId::from(format!("ws-{}", guard.snapshot.workspaces.len() + 1));
                let ws = WorkspaceInfo {
                    id,
                    name,
                    active: guard.snapshot.workspaces.is_empty(),
                };
                guard.snapshot.revision += 1;
                let rev = guard.snapshot.revision;
                guard.snapshot.workspaces.push(ws.clone());
                emit(
                    &mut guard.subscribers,
                    Event::WorkspaceAdded {
                        revision: rev,
                        workspace: ws,
                    },
                );
            }
            WorkspaceAction::Activate(id) => {
                if !guard.snapshot.workspaces.iter().any(|w| w.id == id) {
                    return Err(AdapterError::NotFound(id.0));
                }
                for w in &mut guard.snapshot.workspaces {
                    w.active = w.id == id;
                }
                guard.snapshot.revision += 1;
                let rev = guard.snapshot.revision;
                emit(
                    &mut guard.subscribers,
                    Event::WorkspaceActivated { revision: rev, id },
                );
            }
            WorkspaceAction::Remove(id) => {
                let before = guard.snapshot.workspaces.len();
                guard.snapshot.workspaces.retain(|w| w.id != id);
                if guard.snapshot.workspaces.len() == before {
                    return Err(AdapterError::NotFound(id.0));
                }
                guard.snapshot.revision += 1;
                let rev = guard.snapshot.revision;
                emit(
                    &mut guard.subscribers,
                    Event::WorkspaceRemoved { revision: rev, id },
                );
            }
            _ => {
                return Err(AdapterError::NotSupported(
                    "unknown workspace action".into(),
                ));
            }
        }
        Ok(())
    }

    fn bind_launcher_key(&self, on: bool) -> AdapterResult<()> {
        let mut guard = self.lock_state()?;
        guard.launcher_key_bound = on;
        Ok(())
    }
}

/// Fake `DesktopSettings` enforcing an allow-list and supporting apply + restore.
pub struct FakeDesktopSettings {
    allowed_keys: Vec<String>,
    state: Mutex<FakeSettingsState>,
}

#[derive(Debug, Default)]
struct FakeSettingsState {
    current: BTreeMap<String, String>,
    snapshots: HashMap<RestoreToken, BTreeMap<String, Option<String>>>,
    next_token: u64,
}

impl FakeDesktopSettings {
    pub fn new(allowed_keys: Vec<String>, initial: BTreeMap<String, String>) -> Self {
        Self {
            allowed_keys,
            state: Mutex::new(FakeSettingsState {
                current: initial,
                ..Default::default()
            }),
        }
    }

    pub fn current(&self) -> BTreeMap<String, String> {
        self.state
            .lock()
            .map(|g| g.current.clone())
            .unwrap_or_default()
    }
}

impl DesktopSettings for FakeDesktopSettings {
    fn apply(&self, wanted: &DesktopValues) -> AdapterResult<RestoreToken> {
        for (k, _) in &wanted.entries {
            if !self.allowed_keys.contains(k) {
                return Err(AdapterError::InvalidArgument(format!(
                    "key '{k}' is outside allow-list"
                )));
            }
        }
        let mut guard = self
            .state
            .lock()
            .map_err(|_| AdapterError::Disconnected("settings mutex poisoned".into()))?;
        let mut prev = BTreeMap::new();
        for (k, v) in &wanted.entries {
            prev.insert(k.clone(), guard.current.get(k).cloned());
            guard.current.insert(k.clone(), v.clone());
        }
        guard.next_token += 1;
        let token = RestoreToken::from(format!("restore-{}", guard.next_token));
        guard.snapshots.insert(token.clone(), prev);
        Ok(token)
    }

    fn restore(&self, token: &RestoreToken) -> AdapterResult<()> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| AdapterError::Disconnected("settings mutex poisoned".into()))?;
        let prev = guard
            .snapshots
            .remove(token)
            .ok_or_else(|| AdapterError::NotFound(token.0.clone()))?;
        for (k, old) in prev {
            match old {
                Some(val) => {
                    guard.current.insert(k, val);
                }
                None => {
                    guard.current.remove(&k);
                }
            }
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct FakeAppsService {
    apps: Mutex<(Vec<AppEntry>, Vec<AppId>)>,
}

impl FakeAppsService {
    pub fn new(entries: Vec<AppEntry>) -> Self {
        Self {
            apps: Mutex::new((entries, Vec::new())),
        }
    }

    pub fn launched(&self) -> Vec<AppId> {
        self.apps.lock().map(|g| g.1.clone()).unwrap_or_default()
    }
}

impl AppsService for FakeAppsService {
    fn list_apps(&self) -> Vec<AppEntry> {
        self.apps.lock().map(|g| g.0.clone()).unwrap_or_default()
    }

    fn launch(&self, id: &AppId) -> AdapterResult<()> {
        let mut guard = self
            .apps
            .lock()
            .map_err(|_| AdapterError::Disconnected("apps mutex poisoned".into()))?;
        if !guard.0.iter().any(|a| &a.id == id) {
            return Err(AdapterError::NotFound(id.0.clone()));
        }
        guard.1.push(id.clone());
        Ok(())
    }
}

#[derive(Default)]
pub struct FakeTrayService {
    state: Mutex<(Vec<TrayItem>, Vec<TrayItemId>)>,
}

impl FakeTrayService {
    pub fn new(items: Vec<TrayItem>) -> Self {
        Self {
            state: Mutex::new((items, Vec::new())),
        }
    }

    pub fn activated(&self) -> Vec<TrayItemId> {
        self.state.lock().map(|g| g.1.clone()).unwrap_or_default()
    }
}

impl TrayService for FakeTrayService {
    fn items(&self) -> Vec<TrayItem> {
        self.state.lock().map(|g| g.0.clone()).unwrap_or_default()
    }

    fn activate(&self, id: &TrayItemId) -> AdapterResult<()> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| AdapterError::Disconnected("tray mutex poisoned".into()))?;
        if !guard.0.iter().any(|i| &i.id == id) {
            return Err(AdapterError::NotFound(id.0.clone()));
        }
        guard.1.push(id.clone());
        Ok(())
    }
}

#[derive(Default)]
pub struct FakeNotificationsService {
    items: Mutex<Vec<NotificationItem>>,
}

impl FakeNotificationsService {
    pub fn new(items: Vec<NotificationItem>) -> Self {
        Self {
            items: Mutex::new(items),
        }
    }
}

impl NotificationsService for FakeNotificationsService {
    fn list(&self) -> Vec<NotificationItem> {
        self.items.lock().map(|g| g.clone()).unwrap_or_default()
    }

    fn dismiss(&self, id: &NotificationId) -> AdapterResult<()> {
        let mut guard = self
            .items
            .lock()
            .map_err(|_| AdapterError::Disconnected("notifications mutex poisoned".into()))?;
        let before = guard.len();
        guard.retain(|n| &n.id != id);
        if guard.len() == before {
            return Err(AdapterError::NotFound(id.0.clone()));
        }
        Ok(())
    }

    fn invoke_action(&self, id: &NotificationId, action: &str) -> AdapterResult<()> {
        let guard = self
            .items
            .lock()
            .map_err(|_| AdapterError::Disconnected("notifications mutex poisoned".into()))?;
        let item = guard
            .iter()
            .find(|n| &n.id == id)
            .ok_or_else(|| AdapterError::NotFound(id.0.clone()))?;
        if !item.actions.iter().any(|a| a == action) {
            return Err(AdapterError::NotFound(action.to_owned()));
        }
        Ok(())
    }
}

pub struct FakeAudioService {
    device: Mutex<Option<AudioDevice>>,
}

impl FakeAudioService {
    pub fn new(device: Option<AudioDevice>) -> Self {
        Self {
            device: Mutex::new(device),
        }
    }
}

impl AudioService for FakeAudioService {
    fn default_output(&self) -> Option<AudioDevice> {
        self.device.lock().ok().and_then(|g| g.clone())
    }

    fn set_volume(&self, id: &AudioDeviceId, volume_percent: u8) -> AdapterResult<()> {
        let mut guard = self
            .device
            .lock()
            .map_err(|_| AdapterError::Disconnected("audio mutex poisoned".into()))?;
        let dev = guard
            .as_mut()
            .filter(|d| &d.id == id)
            .ok_or_else(|| AdapterError::NotFound(id.0.clone()))?;
        dev.volume_percent = volume_percent.min(100);
        Ok(())
    }

    fn set_muted(&self, id: &AudioDeviceId, muted: bool) -> AdapterResult<()> {
        let mut guard = self
            .device
            .lock()
            .map_err(|_| AdapterError::Disconnected("audio mutex poisoned".into()))?;
        let dev = guard
            .as_mut()
            .filter(|d| &d.id == id)
            .ok_or_else(|| AdapterError::NotFound(id.0.clone()))?;
        dev.muted = muted;
        Ok(())
    }
}

pub struct FakeNetworkService {
    conns: Mutex<Vec<NetworkInfo>>,
}

impl FakeNetworkService {
    pub fn new(conns: Vec<NetworkInfo>) -> Self {
        Self {
            conns: Mutex::new(conns),
        }
    }
}

impl NetworkService for FakeNetworkService {
    fn connections(&self) -> Vec<NetworkInfo> {
        self.conns.lock().map(|g| g.clone()).unwrap_or_default()
    }

    fn connect(&self, id: &NetworkId) -> AdapterResult<()> {
        let mut guard = self
            .conns
            .lock()
            .map_err(|_| AdapterError::Disconnected("network mutex poisoned".into()))?;
        let conn = guard
            .iter_mut()
            .find(|c| &c.id == id)
            .ok_or_else(|| AdapterError::NotFound(id.0.clone()))?;
        conn.connected = true;
        Ok(())
    }

    fn disconnect(&self, id: &NetworkId) -> AdapterResult<()> {
        let mut guard = self
            .conns
            .lock()
            .map_err(|_| AdapterError::Disconnected("network mutex poisoned".into()))?;
        let conn = guard
            .iter_mut()
            .find(|c| &c.id == id)
            .ok_or_else(|| AdapterError::NotFound(id.0.clone()))?;
        conn.connected = false;
        Ok(())
    }
}

pub struct FakePowerService {
    state: Mutex<PowerState>,
}

impl FakePowerService {
    pub fn new(state: PowerState) -> Self {
        Self {
            state: Mutex::new(state),
        }
    }
}

impl PowerService for FakePowerService {
    fn state(&self) -> PowerState {
        self.state.lock().map(|g| g.clone()).unwrap_or(PowerState {
            battery_percent: None,
            on_ac: true,
            brightness_percent: 100,
        })
    }

    fn set_brightness(&self, percent: u8) -> AdapterResult<()> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| AdapterError::Disconnected("power mutex poisoned".into()))?;
        guard.brightness_percent = percent.min(100);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shell_model::SurfaceRect;

    #[test]
    fn f3_fake_compositor_drives_windows_workspaces_screens_and_reconnect() {
        let adapter = FakeCompositorAdapter::new(Capabilities {
            window_list: true,
            window_minimize: true,
            window_maximize: true,
            window_close: true,
            workspaces: true,
            launcher_key_bind: true,
            ..Default::default()
        });
        let rx = adapter.subscribe();

        // Screens
        adapter
            .add_output(OutputInfo {
                id: "out-1".into(),
                name: "Virtual-1".into(),
                geometry: SurfaceRect {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1200,
                },
                scale: 1.25,
                primary: true,
            })
            .unwrap();
        assert_eq!(adapter.snapshot().outputs.len(), 1);

        // Workspaces
        adapter
            .workspace(WorkspaceAction::Add {
                name: "Main".into(),
            })
            .unwrap();
        adapter
            .workspace(WorkspaceAction::Add {
                name: "Code".into(),
            })
            .unwrap();
        let ws2 = adapter.snapshot().workspaces[1].id.clone();
        adapter
            .workspace(WorkspaceAction::Activate(ws2.clone()))
            .unwrap();
        assert!(adapter.snapshot().workspaces[1].active);

        // Windows
        let win_id = WindowId::from("win-1");
        adapter
            .add_window(WindowInfo {
                id: win_id.clone(),
                title: "Terminal".into(),
                app_id: Some("org.zohara.terminal".into()),
                workspace_id: Some(ws2.clone()),
                output_id: Some("out-1".into()),
                active: false,
                minimized: false,
                maximized: false,
                fullscreen: false,
            })
            .unwrap();
        adapter.window(&win_id, WindowAction::Activate).unwrap();
        adapter
            .window(&win_id, WindowAction::Maximize(true))
            .unwrap();
        adapter
            .window(&win_id, WindowAction::Minimize(true))
            .unwrap();
        assert!(adapter.snapshot().windows[0].minimized);

        // Reconnect sends Reconnected + SnapshotReset
        adapter.simulate_reconnect().unwrap();
        let events: Vec<Event> = rx.try_iter().collect();
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::Reconnected { .. }))
        );
        assert!(events.iter().any(|e| matches!(e, Event::SnapshotReset(_))));

        // Close window & remove output
        adapter.window(&win_id, WindowAction::Close).unwrap();
        assert!(adapter.snapshot().windows.is_empty());
        adapter.remove_output(&OutputId::from("out-1")).unwrap();
        assert!(adapter.snapshot().outputs.is_empty());
    }

    #[test]
    fn f3_fake_desktop_settings_allowlist_and_restore() {
        let mut initial = BTreeMap::new();
        initial.insert("windows.buttons".into(), "right".into());
        initial.insert("look.accent".into(), "#111111".into());
        let settings = FakeDesktopSettings::new(
            vec!["windows.buttons".into(), "look.accent".into()],
            initial.clone(),
        );

        let rejected = settings.apply(&DesktopValues {
            entries: vec![("arbitrary.command".into(), "evil".into())],
        });
        assert!(rejected.is_err());
        assert_eq!(settings.current(), initial);

        let token = settings
            .apply(&DesktopValues {
                entries: vec![("windows.buttons".into(), "left".into())],
            })
            .unwrap();
        assert_eq!(settings.current().get("windows.buttons").unwrap(), "left");

        settings.restore(&token).unwrap();
        assert_eq!(settings.current(), initial);
    }

    #[test]
    fn f3_fake_services_roundtrip() {
        let apps = FakeAppsService::new(vec![AppEntry {
            id: "firefox".into(),
            name: "Firefox".into(),
            icon: None,
            categories: vec!["Network".into()],
            wm_class: None,
        }]);
        assert_eq!(apps.list_apps().len(), 1);
        apps.launch(&AppId::from("firefox")).unwrap();
        assert_eq!(apps.launched(), vec![AppId::from("firefox")]);

        let tray = FakeTrayService::new(vec![TrayItem {
            id: "nm".into(),
            title: "Network".into(),
            icon: None,
        }]);
        tray.activate(&TrayItemId::from("nm")).unwrap();
        assert_eq!(tray.activated().len(), 1);

        let notifs = FakeNotificationsService::new(vec![NotificationItem {
            id: "n1".into(),
            app_name: "Test".into(),
            summary: "Hello".into(),
            body: "World".into(),
            actions: vec!["open".into()],
        }]);
        notifs
            .invoke_action(&NotificationId::from("n1"), "open")
            .unwrap();
        notifs.dismiss(&NotificationId::from("n1")).unwrap();
        assert!(notifs.list().is_empty());

        let audio = FakeAudioService::new(Some(AudioDevice {
            id: "spk".into(),
            name: "Speaker".into(),
            volume_percent: 50,
            muted: false,
        }));
        audio.set_volume(&AudioDeviceId::from("spk"), 80).unwrap();
        audio.set_muted(&AudioDeviceId::from("spk"), true).unwrap();
        assert!(audio.default_output().unwrap().muted);

        let net = FakeNetworkService::new(vec![NetworkInfo {
            id: "wifi-1".into(),
            name: "Home".into(),
            connected: false,
        }]);
        net.connect(&NetworkId::from("wifi-1")).unwrap();
        assert!(net.connections()[0].connected);

        let power = FakePowerService::new(PowerState {
            battery_percent: Some(75),
            on_ac: false,
            brightness_percent: 60,
        });
        power.set_brightness(90).unwrap();
        assert_eq!(power.state().brightness_percent, 90);
    }
}
