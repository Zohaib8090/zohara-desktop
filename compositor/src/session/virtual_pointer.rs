//! The mouse of Zohara Extensions: `wlr-virtual-pointer`, given only to the program the compositor started itself
//! (`extensions.rs`). A trackpad among its controls moves the pointer, and a button on the touch screen clicks.
//!
//! It works as a real mouse does, in games that hold the pointer too. Behind the lock it does nothing, and while the
//! password dialog or the picker of a screen share is open it cannot press: those are answered by a person only.

use std::collections::BTreeSet;

use smithay::{
    backend::input::{Axis, AxisSource, ButtonState, InputTime},
    input::pointer::AxisFrame,
    reexports::{
        wayland_protocols_wlr::virtual_pointer::v1::server::{
            zwlr_virtual_pointer_manager_v1::{self as manager, ZwlrVirtualPointerManagerV1},
            zwlr_virtual_pointer_v1::{self as pointer, ZwlrVirtualPointerV1},
        },
        wayland_server::{
            Client, DataInit, DisplayHandle, New, Resource, WEnum,
            backend::ClientId,
            protocol::wl_pointer::{Axis as WlAxis, ButtonState as WlButtonState},
        },
    },
    utils::Point,
    wayland::{Dispatch2, GlobalDispatch2},
};

use crate::state::{ClientState, State};

/// The farthest one movement or scroll goes: more is a mistake.
const FARTHEST: f64 = 10_000.0;

#[derive(Default)]
pub struct VirtualPointer {
    /// The buttons that are down, so that none stays down when the program goes.
    held: BTreeSet<u32>,
}

impl VirtualPointer {
    pub fn new(dh: &DisplayHandle) -> Self {
        dh.create_global::<State, ZwlrVirtualPointerManagerV1, _>(2, PointerGlobal);
        Self::default()
    }

    /// Whether this press or release changes anything, and notes it. `may_press`: letting go is always possible.
    fn takes(&mut self, button: u32, down: bool, may_press: bool) -> bool {
        // the buttons of a mouse, and nothing else that Linux counts as a button
        if !(0x110..=0x117).contains(&button) {
            return false;
        }
        if down { may_press && self.held.insert(button) } else { self.held.remove(&button) }
    }
}

/// A distance a program gave, or none when it is no sensible number.
fn sensible(v: f64) -> Option<f64> {
    (v.abs() <= FARTHEST).then_some(v)
}

struct PointerGlobal;

#[derive(Debug)]
pub struct ManagerData;

#[derive(Debug)]
pub struct PointerData;

impl GlobalDispatch2<ZwlrVirtualPointerManagerV1, State> for PointerGlobal {
    fn bind(&self, _state: &mut State, _dh: &DisplayHandle, _client: &Client, resource: New<ZwlrVirtualPointerManagerV1>, data_init: &mut DataInit<'_, State>) {
        data_init.init(resource, ManagerData);
    }

    fn can_view(&self, client: &Client) -> bool {
        crate::x11::may_use(client) && client.get_data::<ClientState>().is_some_and(|c| c.extensions)
    }
}

impl Dispatch2<ZwlrVirtualPointerManagerV1, State> for ManagerData {
    fn request(&self, _state: &mut State, _client: &Client, _resource: &ZwlrVirtualPointerManagerV1, request: manager::Request, _dh: &DisplayHandle, data_init: &mut DataInit<'_, State>) {
        // there is one seat, and the pointer goes over all screens as every mouse does
        if let manager::Request::CreateVirtualPointer { id, .. } | manager::Request::CreateVirtualPointerWithOutput { id, .. } = request {
            data_init.init(id, PointerData);
        }
    }
}

impl Dispatch2<ZwlrVirtualPointerV1, State> for PointerData {
    fn request(&self, state: &mut State, _client: &Client, _resource: &ZwlrVirtualPointerV1, request: pointer::Request, _dh: &DisplayHandle, _data_init: &mut DataInit<'_, State>) {
        match request {
            pointer::Request::Motion { dx, dy, .. } => {
                if let (Some(x), Some(y)) = (sensible(dx), sensible(dy)) {
                    state.virtual_motion(x, y);
                }
            }
            pointer::Request::Button { button, state: WEnum::Value(pressed), .. } => state.virtual_button(button, pressed == WlButtonState::Pressed),
            pointer::Request::AxisDiscrete { axis: WEnum::Value(axis), value, discrete, .. } => state.virtual_scroll(axis, value, Some(discrete)),
            pointer::Request::Axis { axis: WEnum::Value(axis), value, .. } => state.virtual_scroll(axis, value, None),
            // each of the others counts at once; a place on the screen (`motion_absolute`) is not something it needs
            _ => {}
        }
    }

    fn destroyed(&self, state: &mut State, _client: ClientId, _resource: &ZwlrVirtualPointerV1) {
        state.let_go_of_virtual_buttons();
    }
}

impl State {
    fn virtual_motion(&mut self, x: f64, y: f64) {
        if self.lock.locked {
            return;
        }
        self.someone_is_here();
        self.pointer_used();
        let delta = Point::from((x, y));
        self.mouse_moved_by(delta, delta, InputTime::now());
    }

    fn virtual_button(&mut self, button: u32, down: bool) {
        let may_press = !self.lock.locked && self.guarded_dialog().is_none();
        if !self.virtual_pointer.takes(button, down, may_press) {
            return;
        }
        self.someone_is_here();
        self.pointer_used();
        self.pointer_button(button, if down { ButtonState::Pressed } else { ButtonState::Released }, InputTime::now());
    }

    fn virtual_scroll(&mut self, axis: WlAxis, value: f64, steps: Option<i32>) {
        let Some(value) = sensible(value).filter(|_| !self.lock.locked) else { return };
        self.someone_is_here();
        self.keys_used();
        let axis = if axis == WlAxis::HorizontalScroll { Axis::Horizontal } else { Axis::Vertical };
        let mut frame = AxisFrame::new(InputTime::now()).source(AxisSource::Wheel).value(axis, value);
        if let Some(steps) = steps {
            frame = frame.v120(axis, steps.clamp(-100, 100) * 120);
        }
        let pointer = self.seat.get_pointer().unwrap();
        self.tell_modifiers();
        pointer.axis(self, frame);
        pointer.frame(self);
    }

    /// The program is gone, or the screen locks: no button stays down.
    pub fn let_go_of_virtual_buttons(&mut self) {
        for button in std::mem::take(&mut self.virtual_pointer.held) {
            self.pointer_button(button, ButtonState::Released, InputTime::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_button_goes_down_and_up_once() {
        let mut p = VirtualPointer::default();
        assert!(!p.takes(0x110, false, true), "it was not down");
        assert!(p.takes(0x110, true, true) && !p.takes(0x110, true, true));
        assert!(p.takes(0x110, false, false), "letting go works behind the lock too");
        assert!(!p.takes(0x111, true, false) && p.held.is_empty());
        assert!(!p.takes(57, true, true), "a key is no button");
    }

    #[test]
    fn only_sensible_distances() {
        assert_eq!((sensible(-3.5), sensible(f64::NAN), sensible(1e9)), (Some(-3.5), None, None));
    }
}
