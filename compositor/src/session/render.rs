//! What is drawn on one output. This is the main part: it works out what the screen is ([`Screen`]) and asks each
//! part, front to back, for what it shows there. Each part has a file of its own and knows nothing of the others:
//!
//! | part         | draws                                           | follows the interface size |
//! |--------------|-------------------------------------------------|----------------------------|
//! | `pointer`    | the pointer and what is being dragged           | yes                        |
//! | `lock`       | the lock program, instead of everything else    | yes                        |
//! | `fullscreen` | a full-screen window and what may lie over it   | yes                        |
//! | `desktop`    | the windows, their frames, bars, menus and dock | yes                        |
//! | `wallpaper`  | the picture behind everything                   | **no**: screen pixels      |

mod desktop;
mod fullscreen;
mod lock;
mod pick;
mod pointer;
pub mod rounded;
use rounded::Shade;
mod wallpaper;

use smithay::{
    backend::renderer::{
        ImportAll, ImportMem,
        element::{
            memory::MemoryRenderBufferRenderElement, solid::SolidColorRenderElement, surface::WaylandSurfaceRenderElement,
            utils::RescaleRenderElement,
        },
    },
    output::Output,
    utils::{Logical, Physical, Rectangle, Size},
};

use crate::state::State;

/// The colour behind everything; black behind the lock.
pub fn background(state: &State) -> [f32; 4] {
    if state.lock.locked { [0.0, 0.0, 0.0, 1.0] } else { [0.10, 0.11, 0.14, 1.0] }
}

smithay::backend::renderer::element::render_elements! {
    pub Elements<R> where R: ImportAll + ImportMem + Shade;
    // the pointer, button signs and window titles
    Picture=MemoryRenderBufferRenderElement<R>,
    Solid=SolidColorRenderElement,
    Surface=WaylandSurfaceRenderElement<R>,
    Rounded=rounded::Rounded<R>,
    Wallpaper=RescaleRenderElement<MemoryRenderBufferRenderElement<R>>,
}

/// What the parts fill, front to back.
pub type Drawn<R> = Vec<Elements<R>>;

/// A screen's own pixels, as it is turned. The interface size never changes them.
pub fn screen_pixels(output: &Output) -> Option<Size<i32, Physical>> {
    output.current_mode().map(|mode| output.current_transform().transform_size(mode.size))
}

/// What the parts need to know about the screen they draw on, worked out once here.
pub struct Screen<'a> {
    pub output: &'a Output,
    /// Where it lies among the screens, in points. The larger the interface, the fewer points it has.
    pub area: Rectangle<i32, Logical>,
    /// Its own pixels.
    pub pixels: Size<i32, Physical>,
    /// The interface size: how many pixels make one point.
    pub scale: f64,
}

impl<'a> Screen<'a> {
    fn of(state: &State, output: &'a Output) -> Option<Self> {
        Some(Self {
            output,
            area: state.space.output_geometry(output)?,
            pixels: screen_pixels(output)?,
            scale: output.current_scale().fractional_scale(),
        })
    }
}

/// Everything to draw on `output`, front to back.
pub fn elements<R>(renderer: &mut R, state: &State, output: &Output, with_pointer: bool) -> Drawn<R>
where
    R: rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let mut out = Vec::new();
    let Some(screen) = Screen::of(state, output) else { return out };
    if with_pointer {
        pointer::draw(renderer, state, &screen, &mut out);
    }
    // the shade and outline of a part of the screen being chosen
    if !state.lock.locked {
        pick::draw(state, &screen, &mut out);
    }
    // the window menu is above everything but the pointer (it is closed when the screen locks)
    if !state.lock.locked {
        crate::frame::draw_menu(renderer, state, &screen, &mut out);
    }
    // locked: the lock program and nothing else
    if state.lock.locked {
        lock::draw(renderer, state, &screen, &mut out);
        return out;
    }
    // a full-screen window covers the desktop and the wallpaper
    if let Some(window) = state.fullscreen_on(output) {
        fullscreen::draw(renderer, state, &screen, &window, &mut out);
        return out;
    }
    desktop::draw(renderer, state, &screen, &mut out);
    wallpaper::draw(renderer, state, &screen, &mut out);
    out
}
