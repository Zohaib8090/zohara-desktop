//! The virtual desktops for taskbars: `ext-workspace-v1`. One group holding the four desktops; a program may ask for one to be
//! shown, which happens when it commits.

use smithay::{
    reexports::{
        wayland_protocols::ext::workspace::v1::server::{
            ext_workspace_group_handle_v1::{self as group, ExtWorkspaceGroupHandleV1},
            ext_workspace_handle_v1::{self as handle, ExtWorkspaceHandleV1},
            ext_workspace_manager_v1::{self as manager, ExtWorkspaceManagerV1},
        },
        wayland_server::{Client, DataInit, DisplayHandle, New, Resource, backend::ClientId, protocol::wl_output},
    },
    wayland::{Dispatch2, GlobalDispatch2},
};

use crate::state::State;

/// One program that asked for the list.
struct Watcher {
    manager: ExtWorkspaceManagerV1,
    group: ExtWorkspaceGroupHandleV1,
    handles: Vec<ExtWorkspaceHandleV1>,
    /// Asked for, and done at the next commit.
    wanted: Option<usize>,
}

pub struct Workspaces {
    watchers: Vec<Watcher>,
    /// The desktop the watchers were last told is shown.
    shown: usize,
}

impl Workspaces {
    pub fn new(dh: &DisplayHandle) -> Self {
        dh.create_global::<State, ExtWorkspaceManagerV1, _>(1, WorkspaceGlobal);
        Self { watchers: Vec::new(), shown: 0 }
    }
}

fn state_of(desktop: usize, shown: usize) -> handle::State {
    if desktop == shown { handle::State::Active } else { handle::State::empty() }
}

impl State {
    /// Tells taskbars the desktops again after their number, names or the shown one changed: the old handles are taken
    /// away (`removed`) and one new handle is made for each desktop, in order, the shown one active.
    pub fn sync_workspaces_layout(&mut self) {
        let count = self.layout.count();
        let shown = self.desktop;
        let names = self.layout.names.clone();
        let dh = self.display_handle.clone();
        for watcher in self.workspaces.watchers.iter_mut() {
            for old in watcher.handles.drain(..) {
                watcher.group.workspace_leave(&old);
                old.removed();
            }
            let Some(client) = watcher.group.client() else { continue };
            let version = watcher.manager.version();
            for i in 0..count {
                let Ok(h) = client.create_resource::<ExtWorkspaceHandleV1, _, State>(&dh, version, HandleData(i)) else { continue };
                watcher.manager.workspace(&h);
                h.id(format!("zohara-desktop-{}", i + 1));
                h.name(crate::desktops::label(&names, i));
                h.coordinates((i as u32).to_ne_bytes().to_vec());
                h.capabilities(handle::WorkspaceCapabilities::Activate);
                h.state(state_of(i, shown));
                watcher.group.workspace_enter(&h);
                watcher.handles.push(h);
            }
            watcher.manager.done();
        }
        self.workspaces.shown = shown;
    }

    /// Tells taskbars when another desktop is shown.
    pub fn sync_workspaces(&mut self) {
        let shown = self.desktop;
        if self.workspaces.shown == shown {
            return;
        }
        self.workspaces.shown = shown;
        for watcher in &self.workspaces.watchers {
            for (i, h) in watcher.handles.iter().enumerate() {
                h.state(state_of(i, shown));
            }
            watcher.manager.done();
        }
    }

    pub fn workspaces_output_bound(&self, bound: &wl_output::WlOutput) {
        let Some(client) = bound.client() else { return };
        for watcher in self.workspaces.watchers.iter().filter(|w| w.group.client().as_ref() == Some(&client)) {
            watcher.group.output_enter(bound);
            watcher.manager.done();
        }
    }
}

pub struct WorkspaceGlobal;
pub struct ManagerData;
pub struct GroupData;
pub struct HandleData(usize);

impl GlobalDispatch2<ExtWorkspaceManagerV1, State> for WorkspaceGlobal {
    fn bind(
        &self,
        state: &mut State,
        dh: &DisplayHandle,
        client: &Client,
        resource: New<ExtWorkspaceManagerV1>,
        data_init: &mut DataInit<'_, State>,
    ) {
        let made = data_init.init(resource, ManagerData);
        let version = made.version();
        let Ok(group) = client.create_resource::<ExtWorkspaceGroupHandleV1, _, State>(dh, version, GroupData) else { return };
        made.workspace_group(&group);
        group.capabilities(group::GroupCapabilities::empty());
        for output in state.space.outputs() {
            output.client_outputs(client).for_each(|o| group.output_enter(&o));
        }
        state.workspaces.shown = state.desktop;
        let mut handles = Vec::new();
        for i in 0..state.layout.count() {
            let Ok(h) = client.create_resource::<ExtWorkspaceHandleV1, _, State>(dh, version, HandleData(i)) else { return };
            made.workspace(&h);
            h.id(format!("zohara-desktop-{}", i + 1));
            h.name(state.layout.label(i));
            h.coordinates((i as u32).to_ne_bytes().to_vec());
            h.capabilities(handle::WorkspaceCapabilities::Activate);
            h.state(state_of(i, state.desktop));
            group.workspace_enter(&h);
            handles.push(h);
        }
        made.done();
        state.workspaces.watchers.push(Watcher { manager: made, group, handles, wanted: None });
    }

    fn can_view(&self, client: &Client) -> bool {
        crate::x11::may_use(client)
    }
}

impl Dispatch2<ExtWorkspaceManagerV1, State> for ManagerData {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        resource: &ExtWorkspaceManagerV1,
        request: manager::Request,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        match request {
            manager::Request::Commit => {
                let wanted = state.workspaces.watchers.iter_mut().find(|w| &w.manager == resource).and_then(|w| w.wanted.take());
                if let Some(to) = wanted {
                    state.switch_desktop(to);
                }
            }
            manager::Request::Stop => {
                state.workspaces.watchers.retain(|w| &w.manager != resource);
                resource.finished();
            }
            _ => {}
        }
    }

    fn destroyed(&self, state: &mut State, _client: ClientId, resource: &ExtWorkspaceManagerV1) {
        state.workspaces.watchers.retain(|w| &w.manager != resource);
    }
}

impl Dispatch2<ExtWorkspaceGroupHandleV1, State> for GroupData {
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        _resource: &ExtWorkspaceGroupHandleV1,
        _request: group::Request,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        // no desktops can be made; destroying needs nothing
    }
}

impl Dispatch2<ExtWorkspaceHandleV1, State> for HandleData {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        resource: &ExtWorkspaceHandleV1,
        request: handle::Request,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        if let handle::Request::Activate = request {
            if let Some(watcher) = state.workspaces.watchers.iter_mut().find(|w| w.handles.contains(resource)) {
                watcher.wanted = Some(self.0);
            }
        }
    }

    fn destroyed(&self, state: &mut State, _client: ClientId, resource: &ExtWorkspaceHandleV1) {
        state.workspaces.watchers.iter_mut().for_each(|w| w.handles.retain(|h| h != resource));
    }
}
