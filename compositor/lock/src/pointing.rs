//! A finger or the mouse on the lock screen. A press is looked up on the picture and acts there; nothing is drawn for it
//! (no key shows a press), and no key or position is logged.

use smithay_client_toolkit::{
    dispatch2::Dispatch2,
    reexports::client::{
        Connection, QueueHandle, WEnum,
        protocol::{
            wl_pointer::{self, ButtonState, WlPointer},
            wl_surface::WlSurface,
            wl_touch::{self, WlTouch},
        },
    },
};

use crate::App;

/// The left button of a mouse.
const BTN_LEFT: u32 = 0x110;

/// Marks a touch object as handled here.
pub struct Touches;

/// Marks a pointer object as handled here.
pub struct Pointers;

impl Dispatch2<WlTouch, App> for Touches {
    fn event(&self, app: &mut App, _: &WlTouch, event: wl_touch::Event, _: &Connection, _: &QueueHandle<App>) {
        match event {
            wl_touch::Event::Down { surface, x, y, id, .. } => app.touch_down(&surface, x, y, id),
            wl_touch::Event::Up { id, .. } => app.touch_up(id),
            wl_touch::Event::Cancel => app.reveal_off(),
            _ => {}
        }
    }
}

impl Dispatch2<WlPointer, App> for Pointers {
    fn event(&self, app: &mut App, _: &WlPointer, event: wl_pointer::Event, _: &Connection, _: &QueueHandle<App>) {
        match event {
            wl_pointer::Event::Enter { surface, surface_x, surface_y, .. } => app.pointer_moved(Some(surface), surface_x, surface_y),
            wl_pointer::Event::Motion { surface_x, surface_y, .. } => app.pointer_moved(None, surface_x, surface_y),
            wl_pointer::Event::Leave { .. } => app.pointer_left(),
            wl_pointer::Event::Button { button, state: WEnum::Value(ButtonState::Pressed), .. } if button == BTN_LEFT => {
                app.pointer_pressed();
            }
            wl_pointer::Event::Button { button, state: WEnum::Value(ButtonState::Released), .. } if button == BTN_LEFT => {
                app.pointer_released();
            }
            _ => {}
        }
    }
}

/// Where the pointer is: the surface it is on and the place in it (in points).
#[derive(Clone)]
pub struct Pointer {
    pub surface: WlSurface,
    pub x: f64,
    pub y: f64,
}
