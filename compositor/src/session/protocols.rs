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
        alpha_modifier::AlphaModifierState,
        compositor::{SurfaceAttributes, get_parent, with_states},
        content_type::ContentTypeState,
        keyboard_shortcuts_inhibit::{KeyboardShortcutsInhibitHandler, KeyboardShortcutsInhibitState, KeyboardShortcutsInhibitor, KeyboardShortcutsInhibitorSeat},
        pointer_gestures::PointerGesturesState,
        single_pixel_buffer::SinglePixelBufferState,
        shell::xdg::dialog::{ToplevelDialogHint, XdgDialogHandler, XdgDialogState},
        xdg_foreign::{XdgForeignHandler, XdgForeignState},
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
        xdg_system_bell::XdgSystemBellState,
        xdg_toplevel_icon::XdgToplevelIconManager,
        fifo::FifoManagerState,
        commit_timing::CommitTimingManagerState,
        presentation::PresentationState,
        xdg_activation::{XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData},
    },
};

#[cfg(feature = "drm")]
use smithay::wayland::dmabuf::DmabufFeedback;

use crate::config::Action;
use crate::state::State;
use std::time::Duration;
use std::collections::HashSet;
use smithay::desktop::Window;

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
    _single_pixel: SinglePixelBufferState,
    _content_type: ContentTypeState,
    _alpha: AlphaModifierState,
    _gestures: PointerGesturesState,
    _foreign: XdgForeignState,
    _dialog: XdgDialogState,
    _bell: XdgSystemBellState,
    _icons: XdgToplevelIconManager,
    _fifo: FifoManagerState,
    _commit_timing: CommitTimingManagerState,
    _presentation: PresentationState,
    keyboard_inhibit: KeyboardShortcutsInhibitState,
    /// The programs that asked to have the shortcuts left alone; only the one in use gets them.
    inhibitors: Vec<KeyboardShortcutsInhibitor>,
    /// The program Super+Escape took the shortcuts back from, until the keyboard goes to another program.
    given_back: Option<smithay::reexports::wayland_server::backend::ClientId>,
    /// Activation tokens made by the program in use: only these may bring a window to the front.
    granted: HashSet<String>,
    /// Windows that asked for attention without the right to take the keyboard, until they are used.
    pub attention: Vec<Window>,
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
            _single_pixel: SinglePixelBufferState::new::<State>(dh),
            _content_type: ContentTypeState::new::<State>(dh),
            _alpha: AlphaModifierState::new::<State>(dh),
            _gestures: PointerGesturesState::new::<State>(dh),
            _foreign: XdgForeignState::new::<State>(dh),
            _dialog: XdgDialogState::new::<State>(dh),
            _bell: XdgSystemBellState::new::<State>(dh),
            _icons: crate::toplevel_icon::manager(dh),
            _fifo: FifoManagerState::new::<State>(dh),
            _commit_timing: CommitTimingManagerState::new::<State>(dh),
            _presentation: PresentationState::new::<State>(dh, crate::frame_timing::CLOCK),
            keyboard_inhibit: KeyboardShortcutsInhibitState::new::<State>(dh),
            inhibitors: Vec::new(),
            given_back: None,
            granted: HashSet::new(),
            attention: Vec::new(),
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
    /// Every program gets a token. One made by the program in use is granted the right to bring its window forward;
    /// any other token only asks for attention (`request_activation`).
    fn token_created(&mut self, token: XdgActivationToken, data: XdgActivationTokenData) -> bool {
        self.prune_tokens();
        if self.typed_into(&data) {
            self.protocols.granted.insert(String::from(token));
        }
        true
    }

    fn request_activation(&mut self, token: XdgActivationToken, data: XdgActivationTokenData, surface: WlSurface) {
        // a token works once, and not for long
        let granted = self.protocols.granted.remove(&String::from(token.clone()));
        self.protocols.activation.remove_token(&token);
        let Some(window) = self.window_of(&surface) else { return };
        if granted && data.timestamp.elapsed().as_secs() < 10 {
            self.focus_window(&window);
        } else {
            self.mark_attention(&window);
        }
    }
}

// a modal dialog is kept on its surface: the parent gives the keyboard to it (`focus_window`)
impl XdgDialogHandler for State {
    fn dialog_hint_changed(&mut self, toplevel: smithay::wayland::shell::xdg::ToplevelSurface, hint: ToplevelDialogHint) {
        crate::windows::set_modal(toplevel.wl_surface(), hint == ToplevelDialogHint::Modal);
    }
}

impl XdgForeignHandler for State {
    fn xdg_foreign_state(&mut self) -> &mut XdgForeignState {
        &mut self.protocols._foreign
    }
}

/// Whether a program's shortcut inhibitor is on: only for the window in use, never while the screen is locked, and
/// only for programs the compositor lets have it (the ones `x11::may_use` refuses do not).
pub fn inhibit_wanted(locked: bool, in_use: bool, allowed: bool, given_back: bool) -> bool {
    !locked && in_use && allowed && !given_back
}

/// Keys no program can take: the console keys, Ctrl+Alt (quit) and the key that locks the screen.
pub fn always_ours(console: bool, ctrl_alt: bool, action: Option<Action>) -> bool {
    console || ctrl_alt || action == Some(Action::Lock)
}

/// Whether an activation token is still worth keeping. Every program may make them, so they age out, and past a number
/// only the granted ones are kept.
pub fn keeps_token(age: Duration, granted: bool, held: usize) -> bool {
    age < Duration::from_secs(60) && (granted || held < 256)
}

/// Super+Escape gives the shortcuts back, whatever the program asks for.
pub fn gives_back(escape: bool, logo: bool) -> bool {
    escape && logo
}

impl KeyboardShortcutsInhibitHandler for State {
    fn keyboard_shortcuts_inhibit_state(&mut self) -> &mut KeyboardShortcutsInhibitState {
        &mut self.protocols.keyboard_inhibit
    }

    fn new_inhibitor(&mut self, inhibitor: KeyboardShortcutsInhibitor) {
        self.protocols.inhibitors.push(inhibitor);
        self.refresh_shortcut_inhibitors_now();
    }

    fn inhibitor_destroyed(&mut self, inhibitor: KeyboardShortcutsInhibitor) {
        self.protocols.inhibitors.retain(|i| i != &inhibitor);
        self.refresh_shortcut_inhibitors_now();
    }
}

impl State {
    /// Whether the keyboard is with the program that asked for a token, and the key press or the pointer press that
    /// started it is recent enough to count.
    fn typed_into(&self, data: &XdgActivationTokenData) -> bool {
        let Some((serial, seat)) = data.serial.as_ref() else { return false };
        if Seat::from_resource(seat) != Some(self.seat.clone()) {
            return false;
        }
        let Some(keyboard) = self.seat.get_keyboard() else { return false };
        let typed_into = keyboard.current_focus().and_then(|s| self.display_handle.get_client(s.id()).ok()).map(|c| c.id());
        if typed_into.is_none() || data.client_id != typed_into {
            return false;
        }
        keyboard.last_enter().is_some_and(|enter| serial.is_no_older_than(&enter))
    }

    /// A window asked for attention and is not in front: it is noted until the person goes to it. The taskbar reads the
    /// list from the attention file (`sync_attention_file`).
    pub fn mark_attention(&mut self, window: &Window) {
        if self.focused_window().as_ref() == Some(window) || self.protocols.attention.contains(window) {
            return;
        }
        eprintln!("attention: a window asked for attention without the keyboard");
        self.protocols.attention.push(window.clone());
    }

    fn prune_tokens(&mut self) {
        let granted = &self.protocols.granted;
        let mut held = 0;
        self.protocols.activation.retain_tokens(|token, data| {
            let keep = keeps_token(data.timestamp.elapsed(), granted.contains(token.as_str()), held);
            held += usize::from(keep);
            keep
        });
        let activation = &self.protocols.activation;
        self.protocols.granted.retain(|t| activation.data_for_token(&XdgActivationToken::from(t.clone())).is_some());
    }

    /// As `refresh_shortcut_inhibitors`, asking the keyboard where it is. Never from `focus_changed`.
    pub fn refresh_shortcut_inhibitors_now(&mut self) {
        if self.protocols.inhibitors.is_empty() {
            return;
        }
        let focused = self.seat.get_keyboard().and_then(|k| k.current_focus());
        self.refresh_shortcut_inhibitors(focused.as_ref());
    }

    /// Turns each program's shortcut inhibitor on or off to match where the keyboard is. The caller says where: this
    /// runs from `focus_changed`, where the keyboard is locked and asking it would hang the compositor.
    pub fn refresh_shortcut_inhibitors(&mut self, focused: Option<&WlSurface>) {
        let program = focused.and_then(|s| s.client()).map(|c| c.id());
        if program.is_some() && program != self.protocols.given_back {
            self.protocols.given_back = None;
        }
        for inhibitor in &self.protocols.inhibitors {
            let surface = inhibitor.wl_surface();
            let client = self.display_handle.get_client(surface.id()).ok();
            let allowed = client.as_ref().is_some_and(crate::x11::may_use);
            let given_back = client.is_some_and(|c| Some(c.id()) == self.protocols.given_back);
            let wanted = inhibit_wanted(self.lock.locked, focused == Some(surface), allowed, given_back);
            if wanted && !inhibitor.is_active() {
                eprintln!("shortcuts: off for a program that asked");
                inhibitor.activate();
            } else if !wanted && inhibitor.is_active() {
                eprintln!("shortcuts: back");
                inhibitor.inactivate();
            }
        }
    }

    /// The shortcuts come back, and stay, until the keyboard goes to another program. Asking again does not help.
    pub fn give_back_shortcuts(&mut self) {
        let focused = self.seat.get_keyboard().and_then(|k| k.current_focus());
        self.protocols.given_back = focused.and_then(|s| s.client()).map(|c| c.id());
        for inhibitor in &self.protocols.inhibitors {
            if inhibitor.is_active() {
                eprintln!("shortcuts: back (Super+Escape)");
                inhibitor.inactivate();
            }
        }
    }

    /// Whether the window in use has the shortcuts off. Never on the lock screen, nor while a panel of ours takes
    /// keys. Asked of the window with the keyboard: with none, an inhibitor left active counts for nothing.
    pub fn shortcuts_inhibited(&self) -> bool {
        if self.lock.locked || self.pick.is_some() || self.window_menu.is_some() || self.key_move.is_some() || self.switcher.is_some() || self.overview.is_some() {
            return false;
        }
        let focused = self.seat.get_keyboard().and_then(|k| k.current_focus());
        focused.and_then(|s| self.seat.keyboard_shortcuts_inhibitor_for_surface(&s)).is_some_and(|i| i.is_active())
    }
}

#[cfg(test)]
mod tests {
    use super::{always_ours, gives_back, inhibit_wanted, keeps_token};
    use crate::config::Action;
    use std::time::Duration;

    #[test]
    fn shortcuts_are_off_only_for_the_program_in_use() {
        assert!(inhibit_wanted(false, true, true, false));
        assert!(!inhibit_wanted(false, false, true, false), "a program not in use keeps the shortcuts");
        assert!(!inhibit_wanted(false, true, false, false), "a program the compositor holds back does not get them");
        assert!(!inhibit_wanted(true, true, true, false), "never while the screen is locked");
        assert!(!inhibit_wanted(false, true, true, true), "asking again after Super+Escape does not help");
    }

    #[test]
    fn the_lock_quit_and_console_keys_are_never_a_programs() {
        assert!(always_ours(false, false, Some(Action::Lock)));
        assert!(always_ours(true, false, None));
        assert!(always_ours(false, true, None));
        assert!(!always_ours(false, false, Some(Action::Close)));
        assert!(!always_ours(false, false, None));
    }

    #[test]
    fn activation_tokens_do_not_pile_up() {
        assert!(keeps_token(Duration::from_secs(5), false, 0));
        assert!(!keeps_token(Duration::from_secs(61), true, 0));
        assert!(!keeps_token(Duration::from_secs(5), false, 256));
        assert!(keeps_token(Duration::from_secs(5), true, 256));
    }

    #[test]
    fn super_escape_gives_the_shortcuts_back() {
        assert!(gives_back(true, true));
        assert!(!gives_back(true, false));
        assert!(!gives_back(false, true));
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

    /// Whether the program under the pointer holds it now, locked or confined.
    pub fn pointer_held(&self) -> bool {
        let Some((surface, _)) = self.surface_under(self.pointer_location) else { return false };
        if !self.has_keyboard(&surface) {
            return false;
        }
        let Some(pointer) = self.seat.get_pointer() else { return false };
        with_pointer_constraint(&surface, &pointer, |c| c.is_some_and(|c| c.is_active()))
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
