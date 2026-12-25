// Adapted from Smithay's smallvil example (https://github.com/Smithay/smithay, rev 840be4e6, smallvil/src/grabs/resize_grab.rs).
// MIT licence, (c) 2017 Victor Berger and Victoria Brekenfeld. See THIRD-PARTY-LICENSES.md.
//! Resize grab is the state of a composer during which the client window is being resized.
//!
//! eg. Usually whenever a user clicks on the app's border and starts dragging, the compositors
//! enters a ResizeSurfaceGrab state.

use crate::{state::State, windows};
use smithay::{
    desktop::{Space, Window},
    input::pointer::{
        AxisFrame, ButtonEvent, GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent,
        GesturePinchEndEvent, GesturePinchUpdateEvent, GestureSwipeBeginEvent, GestureSwipeEndEvent,
        GestureSwipeUpdateEvent, GrabStartData as PointerGrabStartData, MotionEvent, PointerGrab,
        PointerInnerHandle, RelativeMotionEvent,
    },
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel, wayland_server::protocol::wl_surface::WlSurface,
    },
    utils::{Logical, Point, Rectangle, Size},
    wayland::{compositor, shell::xdg::SurfaceCachedState},
};
use std::cell::RefCell;

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct ResizeEdge: u32 {
        const TOP          = 0b0001;
        const BOTTOM       = 0b0010;
        const LEFT         = 0b0100;
        const RIGHT        = 0b1000;

        const TOP_LEFT     = Self::TOP.bits() | Self::LEFT.bits();
        const BOTTOM_LEFT  = Self::BOTTOM.bits() | Self::LEFT.bits();

        const TOP_RIGHT    = Self::TOP.bits() | Self::RIGHT.bits();
        const BOTTOM_RIGHT = Self::BOTTOM.bits() | Self::RIGHT.bits();

        /// Not an edge: the window grows and shrinks about its middle (Ctrl or Alt held when the resize begins).
        const CENTRE       = 0b1_0000;
    }
}

impl From<xdg_toplevel::ResizeEdge> for ResizeEdge {
    #[inline]
    fn from(x: xdg_toplevel::ResizeEdge) -> Self {
        Self::from_bits(x as u32).unwrap()
    }
}

/// One window being resized, by the pointer or by a finger.
pub struct Resize {
    pub(super) window: Window,
    edges: ResizeEdge,
    initial_rect: Rectangle<i32, Logical>,
    pub(super) last_window_size: Size<i32, Logical>,
    done: bool,
}

impl Resize {
    /// Makes the resize keep the middle of the window (`[windows]`: Ctrl or Alt held when it begins).
    pub fn centred(mut self, on: bool) -> Self {
        self.edges.set(ResizeEdge::CENTRE, on);
        let edges = self.edges;
        let surface = self.window.toplevel().unwrap().wl_surface().clone();
        ResizeSurfaceState::with(&surface, |state| {
            if let ResizeSurfaceState::Resizing { edges: kept, .. } = state {
                *kept = edges;
            }
        });
        self
    }

    pub fn begin(window: Window, edges: xdg_toplevel::ResizeEdge, initial_rect: Rectangle<i32, Logical>) -> Self {
        let edges = ResizeEdge::from(edges);
        // resized by hand, however it began: a stretch ends
        windows::forget_stretch(&window);
        let toplevel = window.toplevel().unwrap();
        ResizeSurfaceState::with(toplevel.wl_surface(), |state| {
            *state = ResizeSurfaceState::Resizing { edges, initial_rect };
        });
        toplevel.with_pending_state(|state| {
            state.states.set(xdg_toplevel::State::Resizing);
        });
        toplevel.send_pending_configure();
        Self { window, edges, initial_rect, last_window_size: initial_rect.size, done: false }
    }

    /// `delta` is how far the pointer or finger has moved since the start. Shift keeps the proportions (and a rule's
    /// `keep_aspect` always does); a centred resize moves each side by as much as the edge does.
    pub fn drag(&mut self, data: &State, mut delta: Point<f64, Logical>) {
        // the window may have been closed, minimised or maximised meanwhile
        if data.space.element_location(&self.window).is_none() || windows::mode(&self.window) != windows::Mode::Normal {
            return;
        }
        let grow = if self.edges.contains(ResizeEdge::CENTRE) { 2.0 } else { 1.0 };
        let mut new_window_width = self.initial_rect.size.w;
        let mut new_window_height = self.initial_rect.size.h;

        if self.edges.intersects(ResizeEdge::LEFT | ResizeEdge::RIGHT) {
            if self.edges.intersects(ResizeEdge::LEFT) {
                delta.x = -delta.x;
            }
            new_window_width = (self.initial_rect.size.w as f64 + grow * delta.x) as i32;
        }

        if self.edges.intersects(ResizeEdge::TOP | ResizeEdge::BOTTOM) {
            if self.edges.intersects(ResizeEdge::TOP) {
                delta.y = -delta.y;
            }
            new_window_height = (self.initial_rect.size.h as f64 + grow * delta.y) as i32;
        }

        let (min_size, max_size) = compositor::with_states(self.window.toplevel().unwrap().wl_surface(), |states| {
            let mut guard = states.cached_state.get::<SurfaceCachedState>();
            let data = guard.current();
            (data.min_size, data.max_size)
        });

        let min_width = min_size.w.max(1);
        let min_height = min_size.h.max(1);
        let max_width = if max_size.w == 0 { i32::MAX } else { max_size.w };
        let max_height = if max_size.h == 0 { i32::MAX } else { max_size.h };

        // about the middle a window grows upwards too: not so far that its title bar leaves the screen
        let mut max_height = max_height;
        if self.edges.contains(ResizeEdge::CENTRE) {
            if let Some(output) = data.output_for(&self.window) {
                let area = data.insets(&self.window, windows::Mode::Normal).inside(data.usable(&output));
                max_height = max_height.min(centred_most(self.initial_rect.size.h, self.initial_rect.loc.y, area.loc.y));
            }
        }
        let keep = data.shift_held || windows::keeps_aspect(&self.window);
        self.last_window_size = if keep {
            let initial = (self.initial_rect.size.w, self.initial_rect.size.h);
            let (w, h) = keep_ratio(initial, (new_window_width, new_window_height), (min_width, min_height), (max_width, max_height));
            Size::from((w, h))
        } else {
            Size::from((
                new_window_width.min(max_width).max(min_width),
                new_window_height.min(max_height).max(min_height),
            ))
        };

        let xdg = self.window.toplevel().unwrap();
        xdg.with_pending_state(|state| {
            state.states.set(xdg_toplevel::State::Resizing);
            state.size = Some(self.last_window_size);
        });
        xdg.send_pending_configure();
    }

    pub fn finish(&mut self) {
        if std::mem::replace(&mut self.done, true) {
            return;
        }
        let xdg = self.window.toplevel().unwrap();
        if !xdg.alive() {
            return;
        }
        let normal = windows::mode(&self.window) == windows::Mode::Normal;
        xdg.with_pending_state(|state| {
            state.states.unset(xdg_toplevel::State::Resizing);
            if normal {
                state.size = Some(self.last_window_size);
            }
        });
        xdg.send_pending_configure();
        ResizeSurfaceState::with(xdg.wl_surface(), |state| {
            *state = if normal {
                ResizeSurfaceState::WaitingForLastCommit { edges: self.edges, initial_rect: self.initial_rect }
            } else {
                ResizeSurfaceState::Idle
            };
        });
    }
}

pub struct ResizeSurfaceGrab {
    pub start_data: PointerGrabStartData<State>,
    pub resize: Resize,
}

impl PointerGrab<State> for ResizeSurfaceGrab {
    fn motion(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        _focus: Option<(WlSurface, Point<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        // While the grab is active, no client has pointer focus
        handle.motion(data, None, event);
        self.resize.drag(data, event.location - self.start_data.location);
        let size = self.resize.last_window_size;
        crate::frame::size_label::show(data, &self.resize.window, size);
    }

    fn relative_motion(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        focus: Option<(WlSurface, Point<f64, Logical>)>,
        event: &RelativeMotionEvent,
    ) {
        handle.relative_motion(data, focus, event);
    }

    fn button(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        event: &ButtonEvent,
    ) {
        handle.button(data, event);

        // the button that began this: the left one, or the right one for a resize with Super held
        if !handle.current_pressed().contains(&self.start_data.button) {
            // it is no longer pressed, release the grab.
            handle.unset_grab(self, data, event.serial, event.time, true);
        }
    }

    fn axis(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        details: AxisFrame,
    ) {
        handle.axis(data, details)
    }

    fn frame(&mut self, data: &mut State, handle: &mut PointerInnerHandle<'_, State>) {
        handle.frame(data);
    }

    fn gesture_swipe_begin(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        event: &GestureSwipeBeginEvent,
    ) {
        handle.gesture_swipe_begin(data, event)
    }

    fn gesture_swipe_update(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        event: &GestureSwipeUpdateEvent,
    ) {
        handle.gesture_swipe_update(data, event)
    }

    fn gesture_swipe_end(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        event: &GestureSwipeEndEvent,
    ) {
        handle.gesture_swipe_end(data, event)
    }

    fn gesture_pinch_begin(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        event: &GesturePinchBeginEvent,
    ) {
        handle.gesture_pinch_begin(data, event)
    }

    fn gesture_pinch_update(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        event: &GesturePinchUpdateEvent,
    ) {
        handle.gesture_pinch_update(data, event)
    }

    fn gesture_pinch_end(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        event: &GesturePinchEndEvent,
    ) {
        handle.gesture_pinch_end(data, event)
    }

    fn gesture_hold_begin(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        event: &GestureHoldBeginEvent,
    ) {
        handle.gesture_hold_begin(data, event)
    }

    fn gesture_hold_end(
        &mut self,
        data: &mut State,
        handle: &mut PointerInnerHandle<'_, State>,
        event: &GestureHoldEndEvent,
    ) {
        handle.gesture_hold_end(data, event)
    }

    fn start_data(&self) -> &PointerGrabStartData<State> {
        &self.start_data
    }

    fn unset(&mut self, data: &mut State) {
        self.resize.finish();
        data.size_label = None;
    }
}

/// State of the resize operation.
///
/// It is stored inside of WlSurface,
/// and can be accessed using [`ResizeSurfaceState::with`]
#[derive(Debug, Clone, Copy, Eq, PartialEq, Default)]
enum ResizeSurfaceState {
    #[default]
    Idle,
    Resizing {
        edges: ResizeEdge,
        /// The initial window size and location.
        initial_rect: Rectangle<i32, Logical>,
    },
    /// Resize is done, we are now waiting for last commit, to do the final move
    WaitingForLastCommit {
        edges: ResizeEdge,
        /// The initial window size and location.
        initial_rect: Rectangle<i32, Logical>,
    },
}

impl ResizeSurfaceState {
    fn with<F, T>(surface: &WlSurface, cb: F) -> T
    where
        F: FnOnce(&mut Self) -> T,
    {
        compositor::with_states(surface, |states| {
            states.data_map.insert_if_missing(RefCell::<Self>::default);
            let state = states.data_map.get::<RefCell<Self>>().unwrap();

            cb(&mut state.borrow_mut())
        })
    }

    fn commit(&mut self) -> Option<(ResizeEdge, Rectangle<i32, Logical>)> {
        match *self {
            Self::Resizing { edges, initial_rect } => Some((edges, initial_rect)),
            Self::WaitingForLastCommit { edges, initial_rect } => {
                // The resize is done, let's go back to idle
                *self = Self::Idle;

                Some((edges, initial_rect))
            }
            Self::Idle => None,
        }
    }
}

/// Should be called on `WlSurface::commit`
pub fn handle_commit(space: &mut Space<Window>, surface: &WlSurface) -> Option<()> {
    let window = space
        .elements()
        .find(|w| w.toplevel().unwrap().wl_surface() == surface)
        .cloned()?;

    // maximised or made full screen during the resize: the screen decides its place now
    if windows::mode(&window) != windows::Mode::Normal {
        ResizeSurfaceState::with(surface, |state| *state = ResizeSurfaceState::Idle);
        return Some(());
    }

    let mut window_loc = space.element_location(&window)?;
    let geometry = window.geometry();

    let new_loc: Point<Option<i32>, Logical> = ResizeSurfaceState::with(surface, |state| {
        state
            .commit()
            .and_then(|(edges, initial_rect)| {
                // a centred resize keeps the middle of the window where it was
                if edges.contains(ResizeEdge::CENTRE) {
                    let x = initial_rect.loc.x + (initial_rect.size.w - geometry.size.w) / 2;
                    let y = initial_rect.loc.y + (initial_rect.size.h - geometry.size.h) / 2;
                    return Some((Some(x), Some(y)).into());
                }
                // If the window is being resized by top or left, its location must be adjusted
                // accordingly.
                edges.intersects(ResizeEdge::TOP_LEFT).then(|| {
                    let new_x = edges
                        .intersects(ResizeEdge::LEFT)
                        .then_some(initial_rect.loc.x + (initial_rect.size.w - geometry.size.w));

                    let new_y = edges
                        .intersects(ResizeEdge::TOP)
                        .then_some(initial_rect.loc.y + (initial_rect.size.h - geometry.size.h));

                    (new_x, new_y).into()
                })
            })
            .unwrap_or_default()
    });

    if let Some(new_x) = new_loc.x {
        window_loc.x = new_x;
    }
    if let Some(new_y) = new_loc.y {
        window_loc.y = new_y;
    }

    if new_loc.x.is_some() || new_loc.y.is_some() {
        // If TOP or LEFT side of the window got resized, we have to move it
        space.relocate_element(&window, window_loc);
    }

    Some(())
}

/// The most height a window `height` tall with its top at `top` may take about its middle, with `limit` the highest
/// its top may go.
pub fn centred_most(height: i32, top: i32, limit: i32) -> i32 {
    height.saturating_add((top - limit).max(0).saturating_mul(2))
}

/// The size of a window kept in its proportions, for a size the pointer asks for: the side that the pointer moved
/// further along decides, and the others follow it. `least` and `most` are the program's limits (0: no most); the
/// least wins where both cannot be kept.
pub fn keep_ratio(initial: (i32, i32), wanted: (i32, i32), least: (i32, i32), most: (i32, i32)) -> (i32, i32) {
    let (w0, h0) = (f64::from(initial.0.max(1)), f64::from(initial.1.max(1)));
    let (fw, fh) = (f64::from(wanted.0) / w0, f64::from(wanted.1) / h0);
    let factor = if (fw - 1.0).abs() >= (fh - 1.0).abs() { fw } else { fh };
    // the factors that keep both sides within the program's limits
    let low = (f64::from(least.0.max(1)) / w0).max(f64::from(least.1.max(1)) / h0);
    let high = [(most.0 > 0).then(|| f64::from(most.0) / w0), (most.1 > 0).then(|| f64::from(most.1) / h0)]
        .into_iter()
        .flatten()
        .fold(f64::INFINITY, f64::min);
    let factor = if low > high { low } else { factor.clamp(low, high) };
    ((w0 * factor).round().max(1.0) as i32, (h0 * factor).round().max(1.0) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proportions_follow_the_side_moved_further() {
        assert_eq!(keep_ratio((800, 500), (1200, 500), (1, 1), (0, 0)), (1200, 750), "the width moved more");
        assert_eq!(keep_ratio((800, 500), (800, 1000), (1, 1), (0, 0)), (1600, 1000), "the height moved more");
        assert_eq!(keep_ratio((800, 500), (800, 500), (1, 1), (0, 0)), (800, 500));
    }

    #[test]
    fn a_centred_window_does_not_grow_over_the_top() {
        assert_eq!(centred_most(300, 100, 40), 420);
        assert_eq!(centred_most(300, 40, 40), 300);
        assert_eq!(centred_most(300, 10, 40), 300, "already over it: no more");
    }

    #[test]
    fn limits_are_kept_and_the_least_wins_when_they_clash() {
        // the program's most width is 1000: the ratio is kept by making it shorter as well
        assert_eq!(keep_ratio((800, 500), (1400, 875), (1, 1), (1000, 0)), (1000, 625));
        // a least height of 600 forces the width up to keep the ratio
        assert_eq!(keep_ratio((800, 500), (400, 300), (1, 600), (0, 0)), (960, 600));
        // least and most cannot both hold: the least wins
        assert_eq!(keep_ratio((800, 500), (800, 500), (900, 1), (600, 0)), (900, 563));
    }
}
