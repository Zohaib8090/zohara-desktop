//! What is drawn on one output. This is the main part: it works out what the screen is ([`Screen`]) and asks each
//! part, front to back, for what it shows there. Each part has a file of its own and knows nothing of the others:
//!
//! | part         | draws                                           | follows the interface size |
//! |--------------|-------------------------------------------------|----------------------------|
//! | `pointer`    | the pointer and what is being dragged           | yes                        |
//! | `lock`       | the lock program, instead of everything else    | yes                        |
//! | `fullscreen` | a full-screen window and what may lie over it   | yes                        |
//! | `desktop`    | the windows, their frames, bars, menus and dock | yes                        |
//! | `shadow`     | the shadow round a window's frame               | yes                        |
//! | `wallpaper`  | the picture behind everything                   | **no**: screen pixels      |

mod cube;
pub mod closing;
mod count;
mod desktop;
mod fullscreen;
pub mod filter;
mod locate;
mod lock;
mod pick;
pub mod touch_marks;
mod pointer;
pub mod rounded;
use rounded::Shade;
pub mod shadow;
mod wallpaper;
pub mod zoom;

use smithay::{
    backend::renderer::{
        ImportAll, ImportMem,
        element::{
            Element, Id, Kind, memory::MemoryRenderBufferRenderElement, solid::SolidColorRenderElement,
            surface::WaylandSurfaceRenderElement, texture::TextureRenderElement, utils::RescaleRenderElement,
        },
        utils::CommitCounter,
    },
    output::Output,
    utils::{Logical, Physical, Point, Rectangle, Scale, Size},
};

use crate::magnify;
use crate::state::State;

/// The colour behind everything; black behind the lock.
pub fn background(state: &State) -> [f32; 4] {
    if state.lock.locked { [0.0, 0.0, 0.0, 1.0] } else { [0.10, 0.11, 0.14, 1.0] }
}

smithay::backend::renderer::element::render_elements! {
    pub Elements<R> where R: ImportAll + ImportMem + Shade;
    // the pointer, button signs and window titles
    Picture=MemoryRenderBufferRenderElement<R>,
    // a program's icon, drawn from its own buffer (the overview)
    Icon=TextureRenderElement<R::TextureId>,
    Solid=SolidColorRenderElement,
    Surface=WaylandSurfaceRenderElement<R>,
    Rounded=rounded::Rounded<R>,
    Closing=closing::Closing,
    Shadow=shadow::Shadow,
    // the wallpaper, and the pictures of a window's frame while it stretches
    Wallpaper=RescaleRenderElement<MemoryRenderBufferRenderElement<R>>,
    // the other parts of a window while it stretches to a new size
    StretchedSolid=RescaleRenderElement<SolidColorRenderElement>,
    StretchedSurface=RescaleRenderElement<WaylandSurfaceRenderElement<R>>,
    StretchedRounded=RescaleRenderElement<rounded::Rounded<R>>,
    StretchedShadow=RescaleRenderElement<shadow::Shadow>,
    // the whole screen drawn through a colour filter (`filter`)
    Filtered=filter::Filtered<R>,
    // a side of the desktop cube (`cube`)
    Face=cube::Face<R>,
    // the parts above, drawn larger by the magnifier (`magnify`, `zoom`)
    ZoomPicture=zoom::Zoomed<MemoryRenderBufferRenderElement<R>>,
    ZoomIcon=zoom::Zoomed<TextureRenderElement<R::TextureId>>,
    ZoomSolid=zoom::Zoomed<SolidColorRenderElement>,
    ZoomSurface=zoom::Zoomed<WaylandSurfaceRenderElement<R>>,
    ZoomRounded=zoom::Zoomed<rounded::Rounded<R>>,
    ZoomClosing=zoom::Zoomed<closing::Closing>,
    ZoomShadow=zoom::Zoomed<shadow::Shadow>,
    ZoomWallpaper=zoom::Zoomed<RescaleRenderElement<MemoryRenderBufferRenderElement<R>>>,
    ZoomStretchedSolid=zoom::Zoomed<RescaleRenderElement<SolidColorRenderElement>>,
    ZoomStretchedSurface=zoom::Zoomed<RescaleRenderElement<WaylandSurfaceRenderElement<R>>>,
    ZoomStretchedRounded=zoom::Zoomed<RescaleRenderElement<rounded::Rounded<R>>>,
    ZoomStretchedShadow=zoom::Zoomed<RescaleRenderElement<shadow::Shadow>>,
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
    /// The picture is for a program (a screenshot or a recording), not for the person.
    pub capture: bool,
}

impl<'a> Screen<'a> {
    fn of(state: &State, output: &'a Output) -> Option<Self> {
        Some(Self {
            output,
            area: state.space.output_geometry(output)?,
            pixels: screen_pixels(output)?,
            scale: output.current_scale().fractional_scale(),
            capture: false,
        })
    }
}

/// What stands in a capture where a window is kept out of it.
const BLANK: [f32; 4] = [0.08, 0.08, 0.09, 1.0];

/// Turns everything drawn from `first` on (a window's surfaces, menus, frame and title) into plain dark areas of the
/// same size.
pub fn blank<R>(out: &mut Drawn<R>, first: usize, scale: f64)
where
    R: rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    for part in &mut out[first..] {
        let area = part.geometry(Scale::from(scale));
        *part = Elements::Solid(SolidColorRenderElement::new(Id::new(), area, CommitCounter::default(), BLANK, Kind::Unspecified));
    }
}

/// One part drawn `factor` times larger, from `origin` (see `magnify::rescale_origin`). A part that is already scaled gets
/// a second scale on top of its own.
fn zoom_part<R>(part: Elements<R>, origin: Point<i32, Physical>, factor: f64) -> Elements<R>
where
    R: rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    fn z<E: Element>(e: E, origin: Point<i32, Physical>, factor: f64) -> zoom::Zoomed<E> {
        zoom::Zoomed(RescaleRenderElement::from_element(e, origin, factor))
    }
    match part {
        Elements::Picture(e) => Elements::ZoomPicture(z(e, origin, factor)),
        Elements::Icon(e) => Elements::ZoomIcon(z(e, origin, factor)),
        Elements::Solid(e) => Elements::ZoomSolid(z(e, origin, factor)),
        Elements::Surface(e) => Elements::ZoomSurface(z(e, origin, factor)),
        Elements::Rounded(e) => Elements::ZoomRounded(z(e, origin, factor)),
        Elements::Closing(e) => Elements::ZoomClosing(z(e, origin, factor)),
        Elements::Shadow(e) => Elements::ZoomShadow(z(e, origin, factor)),
        Elements::Wallpaper(e) => Elements::ZoomWallpaper(z(e, origin, factor)),
        Elements::StretchedSolid(e) => Elements::ZoomStretchedSolid(z(e, origin, factor)),
        Elements::StretchedSurface(e) => Elements::ZoomStretchedSurface(z(e, origin, factor)),
        Elements::StretchedRounded(e) => Elements::ZoomStretchedRounded(z(e, origin, factor)),
        Elements::StretchedShadow(e) => Elements::ZoomStretchedShadow(z(e, origin, factor)),
        zoomed => zoomed,
    }
}

/// Everything to draw on `output` for the person, front to back.
pub fn elements<R>(renderer: &mut R, state: &State, output: &Output, with_pointer: bool) -> Drawn<R>
where
    R: rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    draw(renderer, state, output, with_pointer, false)
}

/// The same for a screenshot or a recording: windows kept out of captures are dark.
#[cfg(feature = "drm")]
pub fn for_capture<R>(renderer: &mut R, state: &State, output: &Output, with_pointer: bool) -> Drawn<R>
where
    R: rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    draw(renderer, state, output, with_pointer, true)
}

/// The pointer alone, for a program's picture of one window: `place` is where the window lies on the screens.
#[cfg(feature = "drm")]
pub fn pointer_in<R>(renderer: &mut R, state: &State, output: &Output, place: Rectangle<i32, Logical>, scale: f64, out: &mut Drawn<R>)
where
    R: rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let pixels = place.size.to_physical_precise_round(scale);
    pointer::draw(renderer, state, &Screen { output, area: place, pixels, scale, capture: true }, out);
}

fn draw<R>(renderer: &mut R, state: &State, output: &Output, with_pointer: bool, capture: bool) -> Drawn<R>
where
    R: rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let mut out = draw_scene(renderer, state, output, with_pointer, capture);
    // the dim cover is in front of everything, the lock screen included, and never in a capture
    if !capture {
        if let Some(cover) = crate::dim::cover(state, output) {
            out.insert(0, Elements::Solid(cover));
        }
    }
    out
}

fn draw_scene<R>(renderer: &mut R, state: &State, output: &Output, with_pointer: bool, capture: bool) -> Drawn<R>
where
    R: rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let (out, pointer) = parts(renderer, state, output, with_pointer, capture);
    // the magnifier and the shaken pointer: for the person alone, a capture is never changed by them
    let Some(screen) = Screen::of(state, output).filter(|_| !capture) else { return out };
    let size = if state.lock.locked { 1.0 } else { state.locate.pointer_size(std::time::Instant::now(), state.animations_on()) };
    // the magnifier: everything on the screen the view is on is drawn larger
    let (origin, factor) = state.magnified(output).map_or((Point::from((0, 0)), 1.0), |(view, factor)| {
        let at = (view - screen.area.loc.to_f64()).to_physical(Scale::from(screen.scale));
        (magnify::rescale_origin(at, factor), factor)
    });
    if factor <= 1.0 && size <= 1.0 {
        return out;
    }
    // the pointer grows about its tip, and is magnified with the rest
    let tip = (state.pointer_location - screen.area.loc.to_f64()).to_physical(Scale::from(screen.scale)).to_i32_round();
    let (tip_origin, tip_factor) = magnify::both(tip, size, origin, factor);
    out.into_iter()
        .enumerate()
        .map(|(i, part)| match i < pointer {
            true => zoom_part(part, tip_origin, tip_factor),
            false if factor > 1.0 => zoom_part(part, origin, factor),
            false => part,
        })
        .collect()
}

/// The parts of the picture, front to back, before the magnifier; and how many of the first are the pointer.
fn parts<R>(renderer: &mut R, state: &State, output: &Output, with_pointer: bool, capture: bool) -> (Drawn<R>, usize)
where
    R: rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let mut out = Vec::new();
    let mut pointer = 0;
    let Some(mut screen) = Screen::of(state, output) else { return (out, pointer) };
    screen.capture = capture;
    // kept to find a window's picture again when it closes
    state.drawn_with.replace(Some(renderer.drawn_with()));
    if with_pointer {
        pointer = pointer::draw(renderer, state, &screen, &mut out);
    }
    // the frame round a shared part of the screen, for the person alone
    #[cfg(feature = "drm")]
    if !state.lock.locked && !capture {
        crate::share_draw::outline(state, &screen, &mut out);
    }
    // the ring that finds the pointer: under the pointer, over the windows
    locate::draw(state, &screen, &mut out);
    touch_marks::draw(state, &screen, &mut out);
    // the shade and outline of a part of the screen being chosen
    if !state.lock.locked {
        pick::draw(renderer, state, &screen, &mut out);
    }
    // the count before a recording, for the person alone
    if !state.lock.locked && !capture {
        count::draw(renderer, state, &screen, &mut out);
    }
    // the size of a window being resized: not in a capture, and never while locked
    if !state.lock.locked && !capture {
        crate::frame::size_label::draw(renderer, state, &screen, &mut out);
    }
    // the window menu is above everything but the pointer (it is closed when the screen locks)
    if !state.lock.locked {
        crate::frame::draw_menu(renderer, state, &screen, &mut out);
        crate::frame::draw_desktop_menu(renderer, state, &screen, &mut out);
        crate::frame::draw_switcher(renderer, state, &screen, &mut out);
        crate::frame::draw_displays(renderer, state, &screen, &mut out);
        crate::frame::draw_layouts(renderer, state, &screen, &mut out);
    }
    // locked: the lock program and nothing else
    if state.lock.locked {
        lock::draw(renderer, state, &screen, &mut out);
        return (out, pointer);
    }
    // while the cube turns, nothing of the desktop is drawn flat
    if state.overview.is_none() && cube::draw(renderer, state, &screen, &mut out) {
        return (out, pointer);
    }
    if cube::browse(renderer, state, &screen, &mut out) {
        return (out, pointer);
    }
    // a full-screen window covers the desktop and the wallpaper; the open overview is drawn over it, with the desktop
    // desktops under the fingers slide with their full-screen window too
    // one that is still growing to the full screen is drawn with the desktop, where it has got to
    if let Some(window) = state.fullscreen_on(output).filter(|w| state.overview.is_none() && !state.desktops_held() && state.stretching(w).is_none()) {
        fullscreen::draw(renderer, state, &screen, &window, &mut out);
        return (out, pointer);
    }
    desktop::draw(renderer, state, &screen, &mut out);
    wallpaper::draw(renderer, state, &screen, &mut out);
    (out, pointer)
}
