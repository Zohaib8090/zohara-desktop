//! Resizing a window with a finger on its edge.

use smithay::{
    input::{
        SeatHandler,
        touch::{DownEvent, GrabStartData, MotionEvent, OrientationEvent, ShapeEvent, TouchGrab, TouchInnerHandle, UpEvent},
    },
    utils::{Logical, Point},
};

use super::Resize;
use crate::state::State;

pub struct TouchResizeSurfaceGrab {
    pub start_data: GrabStartData<State>,
    pub resize: Resize,
}

impl TouchGrab<State> for TouchResizeSurfaceGrab {
    // other fingers are ignored while the window is being resized
    fn down(&mut self, _data: &mut State, _handle: &mut TouchInnerHandle<'_, State>, _focus: Option<(<State as SeatHandler>::TouchFocus, Point<f64, Logical>)>, _event: &DownEvent) {}

    fn up(&mut self, data: &mut State, handle: &mut TouchInnerHandle<'_, State>, event: &UpEvent) {
        // every lifted finger is reported, or the program would think it is still down
        handle.up(data, event);
        if event.slot == self.start_data.slot {
            handle.unset_grab(self, data);
        }
    }

    fn motion(&mut self, data: &mut State, _handle: &mut TouchInnerHandle<'_, State>, _focus: Option<(<State as SeatHandler>::TouchFocus, Point<f64, Logical>)>, event: &MotionEvent) {
        if event.slot != self.start_data.slot {
            return;
        }
        self.resize.drag(data, event.location - self.start_data.location);
        let size = self.resize.last_window_size;
        crate::frame::size_label::show(data, &self.resize.window, size);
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
        data.size_label = None;
        self.resize.finish();
    }
}
