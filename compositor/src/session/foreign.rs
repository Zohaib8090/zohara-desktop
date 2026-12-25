//! The list of windows for taskbars: `ext-foreign-toplevel-list` (the list) and `wlr-foreign-toplevel-management`
//! (the list with each window's state, and the requests a taskbar needs: activate, minimise, maximise, close).
//!
//! Like other compositors with these protocols, every program in the session may use them.
//!
//! The lists are brought up to date once per round of the event loop by comparing with what was last sent, so no change
//! to a window can be forgotten.

use smithay::{
    desktop::Window,
    output::Output,
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_protocols_wlr::foreign_toplevel::v1::server::{
            zwlr_foreign_toplevel_handle_v1::{self as handle, ZwlrForeignToplevelHandleV1},
            zwlr_foreign_toplevel_manager_v1::{self as manager, ZwlrForeignToplevelManagerV1},
        },
        wayland_server::{
            Client, DataInit, DisplayHandle, New, Resource, backend::ClientId,
            protocol::{wl_output, wl_surface::WlSurface},
        },
    },
    wayland::{
        Dispatch2, GlobalDispatch2,
        compositor::with_states,
        foreign_toplevel_list::{ForeignToplevelHandle, ForeignToplevelListHandler, ForeignToplevelListState},
        shell::xdg::XdgToplevelSurfaceData,
    },
};

use smithay::{
    desktop::{WindowSurfaceType, layer_map_for_output},
    utils::{Logical, Point, Rectangle},
};

use crate::{
    animation::button_rect,
    state::State,
    windows::{self, Mode},
};

/// What a taskbar is told about one window.
#[derive(Clone, PartialEq, Eq, Default)]
struct Info {
    title: String,
    app_id: String,
    maximized: bool,
    minimized: bool,
    activated: bool,
    fullscreen: bool,
    output: Option<Output>,
}

struct Entry {
    surface: WlSurface,
    info: Info,
    listed: ForeignToplevelHandle,
    /// One object for every taskbar that asked.
    handles: Vec<(ZwlrForeignToplevelManagerV1, ZwlrForeignToplevelHandleV1)>,
    /// Where the taskbar shows the window's button, as the taskbar last said (`set_rectangle`).
    button: Option<Button>,
}

/// A taskbar button: the rectangle, relative to the bar's surface (`anchor`).
struct Button {
    anchor: WlSurface,
    rect: Rectangle<i32, Logical>,
}

pub struct Foreign {
    list: ForeignToplevelListState,
    managers: Vec<ZwlrForeignToplevelManagerV1>,
    entries: Vec<Entry>,
}

impl Foreign {
    /// The identifier `ext-foreign-toplevel-list` has for this window, if it is listed.
    pub fn identifier_of(&self, surface: &WlSurface) -> Option<String> {
        self.entries.iter().find(|e| &e.surface == surface).map(|e| e.listed.identifier())
    }

    /// The surface of the window whose identifier this is (as `ext-foreign-toplevel-list` names it), if it is listed.
    pub fn surface_of(&self, identifier: &str) -> Option<WlSurface> {
        self.entries.iter().find(|e| e.listed.identifier() == identifier).map(|e| e.surface.clone())
    }

    pub fn new(dh: &DisplayHandle) -> Self {
        dh.create_global::<State, ZwlrForeignToplevelManagerV1, _>(3, ManagerGlobal);
        Self { list: ForeignToplevelListState::new_with_filter::<State>(dh, crate::x11::may_use), managers: Vec::new(), entries: Vec::new() }
    }

    /// A taskbar said where a window's button is: `None` takes the rectangle away.
    fn set_button(&mut self, window: &WlSurface, anchor: &WlSurface, rect: Option<Rectangle<i32, Logical>>) {
        if let Some(entry) = self.entries.iter_mut().find(|e| &e.surface == window) {
            entry.button = rect.map(|rect| Button { anchor: anchor.clone(), rect });
        }
    }
}

impl ForeignToplevelListHandler for State {
    fn foreign_toplevel_list_state(&mut self) -> &mut ForeignToplevelListState {
        &mut self.foreign.list
    }
}

fn state_bytes(info: &Info, version: u32) -> Vec<u8> {
    let mut states = Vec::new();
    let mut add = |s: handle::State| states.extend_from_slice(&(s as u32).to_ne_bytes());
    if info.maximized {
        add(handle::State::Maximized);
    }
    if info.minimized {
        add(handle::State::Minimized);
    }
    if info.activated {
        add(handle::State::Activated);
    }
    if info.fullscreen && version >= 2 {
        add(handle::State::Fullscreen);
    }
    states
}

/// Sends what differs between `old` (nothing for a new object) and `new`, then `done`.
fn describe(to: &ZwlrForeignToplevelHandleV1, old: Option<&Info>, new: &Info) {
    if old.is_none_or(|o| o.title != new.title) {
        to.title(new.title.clone());
    }
    if old.is_none_or(|o| o.app_id != new.app_id) {
        to.app_id(new.app_id.clone());
    }
    let Some(client) = to.client() else { return };
    if old.is_none_or(|o| o.output != new.output) {
        if let Some(gone) = old.and_then(|o| o.output.as_ref()) {
            gone.client_outputs(&client).for_each(|o| to.output_leave(&o));
        }
        if let Some(here) = &new.output {
            here.client_outputs(&client).for_each(|o| to.output_enter(&o));
        }
    }
    to.state(state_bytes(new, to.version()));
    to.done();
}

fn new_handle(dh: &DisplayHandle, to: &ZwlrForeignToplevelManagerV1, surface: &WlSurface, info: &Info) -> Option<ZwlrForeignToplevelHandleV1> {
    let client: Client = to.client()?;
    let made = client
        .create_resource::<ZwlrForeignToplevelHandleV1, _, State>(dh, to.version(), HandleData(surface.clone()))
        .ok()?;
    to.toplevel(&made);
    describe(&made, None, info);
    Some(made)
}

impl State {
    /// Where the taskbar shows a window's button, on the screens. The rectangle the taskbar sent is relative to its bar,
    /// whose place is the bar's layer surface on its screen; a surface that is not a layer surface gives it on the screens.
    pub fn button_of(&self, window: &Window) -> Option<Rectangle<i32, Logical>> {
        let surface = window.toplevel()?.wl_surface();
        let button = self.foreign.entries.iter().find(|e| &e.surface == surface)?.button.as_ref()?;
        if !button.anchor.is_alive() {
            return None;
        }
        let origin = self.bar_origin(&button.anchor).unwrap_or_default();
        Some(Rectangle::new(origin + button.rect.loc, button.rect.size))
    }

    /// Where a layer surface is on the screens, if it is one.
    fn bar_origin(&self, anchor: &WlSurface) -> Option<Point<i32, Logical>> {
        self.space.outputs().find_map(|o| {
            let map = layer_map_for_output(o);
            let layer = map.layer_for_surface(anchor, WindowSurfaceType::TOPLEVEL)?;
            let at = map.layer_geometry(layer)?.loc;
            Some(self.space.output_geometry(o)?.loc + at)
        })
    }

    /// A window's program id and title, as the taskbar is told them.
    pub(crate) fn app_and_title(&self, window: &Window) -> Option<(String, String)> {
        self.window_info(window).map(|(_, info)| (info.app_id, info.title))
    }

    fn window_info(&self, window: &Window) -> Option<(WlSurface, Info)> {
        let surface = window.toplevel()?.wl_surface().clone();
        let (title, app_id) = with_states(&surface, |s| {
            let data = s.data_map.get::<XdgToplevelSurfaceData>()?.lock().unwrap();
            Some((data.title.clone().unwrap_or_default(), data.app_id.clone().unwrap_or_default()))
        })?;
        let mode = windows::mode(window);
        let shown = self.space.element_location(window).is_some();
        let info = Info {
            title,
            app_id,
            maximized: mode == Mode::Maximized,
            minimized: self.minimized.contains(window),
            // what the window itself was told: it stays active while a bar or launcher borrows the keyboard
            activated: shown && window.toplevel().is_some_and(|t| t.with_pending_state(|s| s.states.contains(xdg_toplevel::State::Activated))),
            fullscreen: mode == Mode::Fullscreen,
            output: self.output_for(window),
        };
        Some((surface, info))
    }

    /// A program learned of a screen only now: tell it which of its window objects are on it.
    pub fn window_list_output_bound(&self, output: &Output, bound: &wl_output::WlOutput) {
        let Some(client) = bound.client() else { return };
        for entry in self.foreign.entries.iter().filter(|e| e.info.output.as_ref() == Some(output)) {
            for (_, h) in entry.handles.iter().filter(|(_, h)| h.client().as_ref() == Some(&client)) {
                h.output_enter(bound);
                h.done();
            }
        }
    }

    /// Tells taskbars what changed since the last time.
    pub fn sync_window_list(&mut self) {
        let now: Vec<(WlSurface, Info)> = self
            .space
            .elements()
            .chain(self.minimized.iter())
            .chain(self.parked.iter())
            // a window is listed once it has something to show
            .filter(|w| w.toplevel().is_some_and(|t| t.alive() && windows::has_picture(t.wl_surface())))
            // a dialog of a minimised window comes back with it: it is no entry of its own
            .filter(|w| !self.under_minimised(w))
            .filter_map(|w| self.window_info(w))
            .collect();

        // gone
        let mut i = 0;
        while i < self.foreign.entries.len() {
            if now.iter().any(|(s, _)| s == &self.foreign.entries[i].surface) {
                i += 1;
                continue;
            }
            let entry = self.foreign.entries.remove(i);
            entry.handles.iter().for_each(|(_, h)| h.closed());
            self.foreign.list.remove_toplevel(&entry.listed);
        }

        for (surface, mut info) in now {
            // a window that is off the screens stays on the one it was on
            if info.minimized || self.parked.iter().any(|w| w.toplevel().is_some_and(|t| t.wl_surface() == &surface)) {
                let before = self.foreign.entries.iter().find(|e| e.surface == surface).and_then(|e| e.info.output.clone());
                if let Some(before) = before.filter(|b| self.space.outputs().any(|o| o == b)) {
                    info.output = Some(before);
                }
            }
            match self.foreign.entries.iter_mut().find(|e| e.surface == surface) {
                Some(entry) => {
                    if entry.info == info {
                        continue;
                    }
                    if entry.info.title != info.title || entry.info.app_id != info.app_id {
                        entry.listed.send_title(&info.title);
                        entry.listed.send_app_id(&info.app_id);
                        entry.listed.send_done();
                    }
                    entry.handles.iter().for_each(|(_, h)| describe(h, Some(&entry.info), &info));
                    entry.info = info;
                }
                None => {
                    let listed = self.foreign.list.new_toplevel::<State>(info.title.clone(), info.app_id.clone());
                    let handles = self
                        .foreign
                        .managers
                        .iter()
                        .filter_map(|m| Some((m.clone(), new_handle(&self.display_handle, m, &surface, &info)?)))
                        .collect();
                    self.foreign.entries.push(Entry { surface, info, listed, handles, button: None });
                }
            }
        }
    }
}

pub struct ManagerGlobal;
pub struct ManagerData;
pub struct HandleData(WlSurface);

impl GlobalDispatch2<ZwlrForeignToplevelManagerV1, State> for ManagerGlobal {
    fn bind(
        &self,
        state: &mut State,
        dh: &DisplayHandle,
        _client: &Client,
        resource: New<ZwlrForeignToplevelManagerV1>,
        data_init: &mut DataInit<'_, State>,
    ) {
        let made = data_init.init(resource, ManagerData);
        for entry in &mut state.foreign.entries {
            if let Some(h) = new_handle(dh, &made, &entry.surface, &entry.info) {
                entry.handles.push((made.clone(), h));
            }
        }
        state.foreign.managers.push(made);
    }

    fn can_view(&self, client: &Client) -> bool {
        crate::x11::may_use(client)
    }
}

impl Dispatch2<ZwlrForeignToplevelManagerV1, State> for ManagerData {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        resource: &ZwlrForeignToplevelManagerV1,
        request: manager::Request,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        if let manager::Request::Stop = request {
            // no new windows are announced; the objects already given out stay usable until the program drops them
            state.foreign.managers.retain(|m| m != resource);
            resource.finished();
        }
    }

    fn destroyed(&self, state: &mut State, _client: ClientId, resource: &ZwlrForeignToplevelManagerV1) {
        // its window objects stay: they are dropped one by one, when the program destroys them or goes
        state.foreign.managers.retain(|m| m != resource);
    }
}

impl Dispatch2<ZwlrForeignToplevelHandleV1, State> for HandleData {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        _resource: &ZwlrForeignToplevelHandleV1,
        request: handle::Request,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        // the window may be gone already
        let Some(window) = state.window_of(&self.0) else { return };
        match request {
            handle::Request::Activate { .. } | handle::Request::UnsetMinimized => state.focus_window(&window),
            handle::Request::SetMinimized => state.minimize(&window),
            handle::Request::SetMaximized => state.maximize(&window),
            handle::Request::UnsetMaximized => state.unmaximize(&window),
            handle::Request::SetFullscreen { output } => state.fullscreen(&window, output.as_ref().and_then(Output::from_resource)),
            handle::Request::UnsetFullscreen => state.unfullscreen(&window),
            handle::Request::Close => windows::close(&window),
            // where the taskbar shows the window: the minimise and restore animations go there
            handle::Request::SetRectangle { surface, x, y, width, height } => {
                let rect = button_rect(x, y, width, height);
                state.foreign.set_button(&self.0, &surface, rect);
            }
            handle::Request::Destroy => {}
            _ => {}
        }
    }

    fn destroyed(&self, state: &mut State, _client: ClientId, resource: &ZwlrForeignToplevelHandleV1) {
        state.foreign.entries.iter_mut().for_each(|e| e.handles.retain(|(_, h)| h != resource));
    }
}
