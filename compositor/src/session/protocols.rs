// Parts adapted from Smithay's anvil example (https://github.com/Smithay/smithay, rev 840be4e6, anvil/src/state.rs and
// input_handler.rs). MIT licence, (c) 2017 Victor Berger and Victoria Brekenfeld. See THIRD-PARTY-LICENSES.md.
//! The protocols programs expect besides windows: copy and paste, drag and drop, cursor shapes, asking to come to the
//! front, scaling, and holding or locking the pointer for games and drawing.

use smithay::{
    desktop::utils::send_frames_surface_tree,
    input::{
        Seat,
        dnd::{DnDGrab, DndGrabHandler, DndTarget, GrabType, Source},
        tablet::TabletSeatHandler,
        pointer::{CursorImageStatus, CursorImageSurfaceData, Focus, PointerHandle},
    },
    output::Output,
    reexports::wayland_server::{DisplayHandle, Resource, protocol::wl_surface::WlSurface},
    utils::{Logical, Point, Serial},
    backend::{allocator::dmabuf::Dmabuf, input::TouchSlot},
    wayland::{
        compositor::{SurfaceAttributes, get_parent, with_states},
        dmabuf::{DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier},
        cursor_shape::CursorShapeManagerState,
        fractional_scale::{FractionalScaleHandler, FractionalScaleManagerState, with_fractional_scale},
        pointer_constraints::{PointerConstraint, PointerConstraintsHandler, PointerConstraintsState, with_pointer_constraint},
        relative_pointer::RelativePointerManagerState,
        selection::{
            SelectionHandler,
            data_device::{DataDeviceHandler, DataDeviceState, WaylandDndGrabHandler, set_data_device_focus},
            ext_data_control,
            primary_selection::{PrimarySelectionHandler, PrimarySelectionState, set_primary_focus},
            wlr_data_control,
        },
        viewporter::ViewporterState,
        xdg_activation::{XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData},
    },
};

#[cfg(feature = "drm")]
use smithay::wayland::dmabuf::DmabufFeedback;

use crate::state::State;

pub struct Protocols {
    pub data_device: DataDeviceState,
    primary: PrimarySelectionState,
    wlr_control: wlr_data_control::DataControlState,
    ext_control: ext_data_control::DataControlState,
    dmabuf: DmabufState,
    dmabuf_global: Option<DmabufGlobal>,
    activation: XdgActivationState,
    // kept so that what they announce stays announced
    _viewporter: ViewporterState,
    _fractional: FractionalScaleManagerState,
    _cursor_shape: CursorShapeManagerState,
    _relative: RelativePointerManagerState,
    _constraints: PointerConstraintsState,
}

impl Protocols {
    pub fn new(dh: &DisplayHandle) -> Self {
        let primary = PrimarySelectionState::new::<State>(dh);
        let wlr_control = wlr_data_control::DataControlState::new::<State, _>(dh, Some(&primary), crate::x11::may_use);
        let ext_control = ext_data_control::DataControlState::new::<State, _>(dh, Some(&primary), crate::x11::may_use);
        Self {
            data_device: DataDeviceState::new::<State>(dh),
            primary,
            wlr_control,
            ext_control,
            activation: XdgActivationState::new::<State>(dh),
            dmabuf: DmabufState::new(),
            dmabuf_global: None,
            _viewporter: ViewporterState::new::<State>(dh),
            _fractional: FractionalScaleManagerState::new::<State>(dh),
            _cursor_shape: CursorShapeManagerState::new::<State>(dh),
            _relative: RelativePointerManagerState::new::<State>(dh),
            _constraints: PointerConstraintsState::new::<State>(dh),
        }
    }
}

#[cfg(feature = "drm")]
impl Protocols {
    pub fn offers_gpu_buffers(&self) -> bool {
        self.dmabuf_global.is_some()
    }

    pub fn offer_gpu_buffers(&mut self, dh: &DisplayHandle, feedback: &DmabufFeedback) {
        self.dmabuf_global = Some(self.dmabuf.create_global_with_default_feedback::<State>(dh, feedback));
    }
}

impl DmabufHandler for State {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.protocols.dmabuf
    }

    fn dmabuf_imported(&mut self, _global: &DmabufGlobal, buffer: Dmabuf, notifier: ImportNotifier) {
        #[cfg(feature = "drm")]
        let ok = self.import_gpu_buffer(&buffer);
        // inside a window on another desktop only shared memory is offered
        #[cfg(not(feature = "drm"))]
        let ok = {
            let _ = buffer;
            false
        };
        if ok {
            let _ = notifier.successful::<State>();
        } else {
            notifier.failed();
        }
    }
}

/// The keyboard moved to another program: it may now read what was copied and selected.
pub fn selection_follows_focus(dh: &DisplayHandle, seat: &Seat<State>, surface: Option<&WlSurface>) {
    let client = surface.and_then(|s| dh.get_client(s.id()).ok());
    set_data_device_focus(dh, seat, client.clone());
    set_primary_focus(dh, seat, client);
}

impl SelectionHandler for State {
    type SelectionUserData = ();
}

impl DataDeviceHandler for State {
    fn data_device_state(&mut self) -> &mut DataDeviceState {
        &mut self.protocols.data_device
    }
}

impl PrimarySelectionHandler for State {
    fn primary_selection_state(&mut self) -> &mut PrimarySelectionState {
        &mut self.protocols.primary
    }
}

impl wlr_data_control::DataControlHandler for State {
    fn data_control_state(&mut self) -> &mut wlr_data_control::DataControlState {
        &mut self.protocols.wlr_control
    }
}

impl ext_data_control::DataControlHandler for State {
    fn data_control_state(&mut self) -> &mut ext_data_control::DataControlState {
        &mut self.protocols.ext_control
    }
}

/// The picture a program shows under the pointer or finger while something is dragged.
pub struct DragIcon {
    pub surface: WlSurface,
    pub offset: Point<i32, Logical>,
    /// Where it is, and which finger carries it (none: the pointer).
    pub at: Point<f64, Logical>,
    pub finger: Option<TouchSlot>,
}

impl WaylandDndGrabHandler for State {
    fn dnd_requested<S: Source>(&mut self, source: S, icon: Option<WlSurface>, seat: Seat<Self>, serial: Serial, type_: GrabType) {
        if self.lock.locked {
            source.cancel();
            return;
        }
        match type_ {
            GrabType::Pointer => {
                let pointer = seat.get_pointer().unwrap();
                let Some(start_data) = pointer.grab_start_data() else {
                    source.cancel();
                    return;
                };
                let at = pointer.current_location();
                let grab = DnDGrab::new_pointer(&self.display_handle, start_data, source, seat);
                pointer.set_grab(self, grab, serial, Focus::Keep);
                // after the new hold: replacing an older drag cancels that one, which clears its picture
                self.drag_icon = icon.map(|surface| DragIcon { surface, offset: Default::default(), at, finger: None });
            }
            GrabType::Touch => {
                let touch = seat.get_touch().unwrap();
                let Some(start_data) = touch.grab_start_data() else {
                    source.cancel();
                    return;
                };
                let (at, finger) = (start_data.location, Some(start_data.slot));
                let grab = DnDGrab::new_touch(&self.display_handle, start_data, source, seat);
                touch.set_grab(self, grab, serial);
                self.drag_icon = icon.map(|surface| DragIcon { surface, offset: Default::default(), at, finger });
            }
        }
    }
}

impl DndGrabHandler for State {
    fn dropped(&mut self, _target: Option<DndTarget<'_, Self>>, _validated: bool, _seat: Seat<Self>, _location: Point<f64, Logical>) {
        self.drag_icon = None;
    }

    fn cancelled(&mut self, _seat: Seat<Self>, _location: Point<f64, Logical>) {
        self.drag_icon = None;
    }
}

impl XdgActivationHandler for State {
    fn activation_state(&mut self) -> &mut XdgActivationState {
        &mut self.protocols.activation
    }

    /// Only the program being typed into may ask for a window to come to the front, and only about something the
    /// person did since it got the keyboard. Without the first rule any program could claim a recent number.
    fn token_created(&mut self, _token: XdgActivationToken, data: XdgActivationTokenData) -> bool {
        let Some((serial, seat)) = data.serial else { return false };
        if Seat::from_resource(&seat) != Some(self.seat.clone()) {
            return false;
        }
        let Some(keyboard) = self.seat.get_keyboard() else { return false };
        let typed_into = keyboard.current_focus().and_then(|s| self.display_handle.get_client(s.id()).ok()).map(|c| c.id());
        if typed_into.is_none() || data.client_id != typed_into {
            return false;
        }
        keyboard.last_enter().is_some_and(|enter| serial.is_no_older_than(&enter))
    }

    fn request_activation(&mut self, token: XdgActivationToken, data: XdgActivationTokenData, surface: WlSurface) {
        // a token works once, and not for long
        self.protocols.activation.remove_token(&token);
        if data.timestamp.elapsed().as_secs() < 10 {
            if let Some(window) = self.window_of(&surface) {
                self.focus_window(&window);
            }
        }
    }
}

impl FractionalScaleHandler for State {
    fn new_fractional_scale(&mut self, surface: WlSurface) {
        // the size of the screen its window or bar is on
        let root = root_of(&surface);
        let output = self.window_of(&root).and_then(|w| self.output_for(&w)).or_else(|| {
            self.space
                .outputs()
                .find(|o| smithay::desktop::layer_map_for_output(o).layer_for_surface(&root, smithay::desktop::WindowSurfaceType::TOPLEVEL).is_some())
                .cloned()
        });
        let scale = output.or_else(|| self.space.outputs().next().cloned()).map(|o| o.current_scale().fractional_scale()).unwrap_or(1.0);
        with_states(&surface, |states| with_fractional_scale(states, |f| f.set_preferred_scale(scale)));
    }
}

// asked for by the cursor-shape protocol; drawing tablets are not wired up yet
impl TabletSeatHandler for State {
    type ToolFocus = WlSurface;
}

impl PointerConstraintsHandler for State {
    fn new_constraint(&mut self, _surface: &WlSurface, _pointer: &PointerHandle<Self>) {
        self.start_pointer_hold();
    }
}

impl State {
    /// Tells every window and bar the size of the screen it is on. Cheap when nothing changed: a program is only told
    /// a size it has not been told.
    pub fn tell_scales(&self) {
        let tell = |scale: f64| {
            move |_: &WlSurface, states: &smithay::wayland::compositor::SurfaceData| {
                with_fractional_scale(states, |f| f.set_preferred_scale(scale));
            }
        };
        for window in self.space.elements() {
            let Some(output) = self.output_for(window) else { continue };
            window.with_surfaces(tell(output.current_scale().fractional_scale()));
        }
        for output in self.space.outputs() {
            for layer in smithay::desktop::layer_map_for_output(output).layers() {
                layer.with_surfaces(tell(output.current_scale().fractional_scale()));
            }
        }
    }

    /// With screens of different sizes a window dragged across must be told the new one.
    pub fn sync_scales(&self) {
        let mut sizes = self.space.outputs().map(|o| o.current_scale().fractional_scale());
        let Some(first) = sizes.next() else { return };
        if sizes.any(|s| s != first) {
            self.tell_scales();
        }
    }
}

/// What a program's hold on the pointer says about moving it from where it is to `to`.
pub enum Hold {
    Free,
    /// The pointer stays where it is; only the relative movement is reported.
    Stays,
}

pub fn root_of(surface: &WlSurface) -> WlSurface {
    let mut root = surface.clone();
    while let Some(parent) = get_parent(&root) {
        root = parent;
    }
    root
}

impl State {
    /// Whether the keyboard is with the window or bar this surface belongs to.
    fn has_keyboard(&self, surface: &WlSurface) -> bool {
        let root = root_of(surface);
        match &self.popup_grab {
            Some((menu_of, _)) => menu_of == &root,
            None => self.seat.get_keyboard().and_then(|k| k.current_focus()).as_ref() == Some(&root),
        }
    }

    pub fn pointer_hold(&self, to: Point<f64, Logical>) -> Hold {
        let Some((surface, origin)) = self.surface_under(self.pointer_location) else { return Hold::Free };
        // a program the person has switched away from cannot keep the pointer
        if !self.has_keyboard(&surface) {
            return Hold::Free;
        }
        let pointer = self.seat.get_pointer().unwrap();
        // looked up before the hold is read: reading it locks the surface, and this walks the same surfaces
        let there = self.surface_under(to).map(|(s, _)| s);
        with_pointer_constraint(&surface, &pointer, |c| {
            let Some(c) = c else { return Hold::Free };
            let from = (self.pointer_location - origin).to_i32_round();
            if !c.is_active() || !c.region().is_none_or(|r| r.contains(from)) {
                return Hold::Free;
            }
            match &*c {
                PointerConstraint::Locked(_) => Hold::Stays,
                PointerConstraint::Confined(confine) => {
                    let same = there.as_ref() == Some(&surface);
                    let inside = confine.region().is_none_or(|r| r.contains((to - origin).to_i32_round()));
                    if same && inside { Hold::Free } else { Hold::Stays }
                }
            }
        })
    }

    /// A hold the program asked for begins once the pointer is over it and the keyboard is with it.
    pub fn start_pointer_hold(&self) {
        let Some((surface, origin)) = self.surface_under(self.pointer_location) else { return };
        let pointer = self.seat.get_pointer().unwrap();
        if pointer.current_focus().as_ref() != Some(&surface) || !self.has_keyboard(&surface) {
            return;
        }
        let at = (self.pointer_location - origin).to_i32_round();
        with_pointer_constraint(&surface, &pointer, |c| {
            if let Some(c) = c {
                if !c.is_active() && c.region().is_none_or(|r| r.contains(at)) {
                    c.activate();
                }
            }
        });
    }

    /// A hold on the pointer ends once the keyboard has left the program that asked for it.
    pub fn end_stale_pointer_hold(&self) {
        let Some(pointer) = self.seat.get_pointer() else { return };
        let Some(surface) = pointer.current_focus() else { return };
        if self.has_keyboard(&surface) {
            return;
        }
        with_pointer_constraint(&surface, &pointer, |c| {
            if let Some(c) = c {
                if c.is_active() {
                    c.deactivate();
                }
            }
        });
    }

    /// A cursor or drag picture drew anew: it may have moved relative to the pointer.
    pub fn commit_pointer_pictures(&mut self, surface: &WlSurface) {
        let delta = || {
            with_states(surface, |s| s.cached_state.get::<SurfaceAttributes>().current().buffer_delta.take()).unwrap_or_default()
        };
        if matches!(&self.cursor_status, CursorImageStatus::Surface(s) if s == surface) {
            let moved = delta();
            with_states(surface, |s| {
                if let Some(a) = s.data_map.get::<CursorImageSurfaceData>() {
                    a.lock().unwrap().hotspot -= moved;
                }
            });
        } else if self.drag_icon.as_ref().is_some_and(|i| &i.surface == surface) {
            let moved = delta();
            if let Some(icon) = self.drag_icon.as_mut() {
                icon.offset += moved;
            }
        }
    }

    pub fn forget_dead_pictures(&mut self) {
        if matches!(&self.cursor_status, CursorImageStatus::Surface(s) if !s.is_alive()) {
            self.cursor_status = CursorImageStatus::default_named();
        }
        if self.drag_icon.as_ref().is_some_and(|i| !i.surface.is_alive()) {
            self.drag_icon = None;
        }
    }

    /// Animated cursors and drag pictures draw their next frame.
    pub fn send_picture_frames(&self, output: &Output) {
        let time = self.start_time.elapsed();
        let cursor = match &self.cursor_status {
            CursorImageStatus::Surface(s) => Some(s),
            _ => None,
        };
        for surface in cursor.into_iter().chain(self.drag_icon.as_ref().map(|i| &i.surface)) {
            send_frames_surface_tree(surface, output, time, Some(std::time::Duration::ZERO), |_, _| Some(output.clone()));
        }
    }
}
