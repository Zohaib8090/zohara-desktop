// Adapted from Smithay's anvil example (https://github.com/Smithay/smithay, rev 840be4e6, anvil/src/shell/grabs.rs).
// MIT licence, (c) 2017 Victor Berger and Victoria Brekenfeld. See THIRD-PARTY-LICENSES.md.
//! Moving a window with a finger: the window follows the finger that touched its title bar.

use smithay::{
    desktop::Window,
    input::{
        SeatHandler,
        touch::{DownEvent, GrabStartData, MotionEvent, OrientationEvent, ShapeEvent, TouchGrab, TouchInnerHandle, UpEvent},
    },
    utils::{Logical, Point},
};

use crate::{state::State, windows};

pub struct TouchMoveSurfaceGrab {
    pub start_data: GrabStartData<State>,
    pub window: Window,
    pub initial_window_location: Point<i32, Logical>,
    /// Where the finger was seen last.
    pub last: Point<f64, Logical>,
}

impl TouchGrab<State> for TouchMoveSurfaceGrab {
    // other fingers are ignored while the window is being moved
    fn down(&mut self, _data: &mut State, _handle: &mut TouchInnerHandle<'_, State>, _focus: Option<(<State as SeatHandler>::TouchFocus, Point<f64, Logical>)>, _event: &DownEvent) {}

    fn up(&mut self, data: &mut State, handle: &mut TouchInnerHandle<'_, State>, event: &UpEvent) {
        // every lifted finger is reported, or the program would think it is still down
        handle.up(data, event);
        if event.slot == self.start_data.slot {
            handle.unset_grab(self, data);
            data.dropped_window(&self.window, self.start_data.location, self.last, true);
        }
    }

    fn motion(&mut self, data: &mut State, _handle: &mut TouchInnerHandle<'_, State>, _focus: Option<(<State as SeatHandler>::TouchFocus, Point<f64, Logical>)>, event: &MotionEvent) {
        if event.slot != self.start_data.slot {
            return;
        }
        // the window may have been closed, minimised or maximised meanwhile
        if data.space.element_location(&self.window).is_none() || windows::mode(&self.window) != windows::Mode::Normal {
            return;
        }
        self.last = event.location;
        let delta = event.location - self.start_data.location;
        let new_location = self.initial_window_location.to_f64() + delta;
        data.space.map_element(self.window.clone(), new_location.to_i32_round(), true);
        data.show_drop(&self.window, self.start_data.location, event.location, true);
        data.edge_flip(&self.window, self.start_data.location, event.location, true);
        crate::frame::size_label::show_moving(data, &self.window);
    }

    fn frame(&mut self, _data: &mut State, _handle: &mut TouchInnerHandle<'_, State>) {}

    fn cancel(&mut self, data: &mut State, handle: &mut TouchInnerHandle<'_, State>) {
        handle.cancel(data);
        handle.unset_grab(self, data);
    }

    fn shape(&mut self, data: &mut State, handle: &mut TouchInnerHandle<'_, State>, event: &ShapeEvent) {
        handle.shape(data, event);
    }

    fn orientation(&mut self, data: &mut State, handle: &mut TouchInnerHandle<'_, State>, event: &OrientationEvent) {
        handle.orientation(data, event);
    }

    fn start_data(&self) -> &GrabStartData<State> {
        &self.start_data
    }

    fn unset(&mut self, data: &mut State) {
        // not left where it cannot be taken hold of again
        data.keep_reachable(&self.window);
        data.snap_hint.set(None);
        data.layout_bar = None;
        data.size_label = None;
        data.edge_watch.cancel();
    }
}
