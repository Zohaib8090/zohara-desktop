//! The picture behind everything. It was made to the screen's own pixels (see `crate::wallpaper`) and is shown on
//! exactly those: the interface size never makes it larger, smaller or softer.

use smithay::{
    backend::renderer::{
        ImportAll, ImportMem,
        element::{Element, Kind, memory::MemoryRenderBufferRenderElement, utils::RescaleRenderElement},
    },
    utils::{Physical, Point, Rectangle, Scale},
};

use super::{Drawn, Screen};
use crate::state::State;

pub fn draw<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: crate::render::rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let (w, h) = (screen.pixels.w, screen.pixels.h);
    let Some((_, picture)) = state.wallpaper.ready.iter().find(|(size, _)| *size == (w, h)) else { return };
    let at: Point<f64, Physical> = (0.0, 0.0).into();
    // the whole picture: without this only the corner as large as the screen in points would be taken
    let whole = Rectangle::from_size((f64::from(w), f64::from(h)).into());
    let size = Some(screen.area.size);
    let Ok(element) = MemoryRenderBufferRenderElement::from_buffer(renderer, at, picture, None, Some(whole), size, Kind::Unspecified) else { return };
    // Its size can only be given in whole points, which often do not come back to the screen's pixels (1280 wide at
    // 150 per cent is 853 and a third): put it on exactly those pixels, or the picture is stretched and blurred.
    let drawn = element.geometry(Scale::from(screen.scale)).size;
    if drawn.w <= 0 || drawn.h <= 0 {
        return;
    }
    let exact: Scale<f64> = (f64::from(w) / f64::from(drawn.w), f64::from(h) / f64::from(drawn.h)).into();
    out.push(RescaleRenderElement::from_element(element, (0, 0).into(), exact).into());
}
