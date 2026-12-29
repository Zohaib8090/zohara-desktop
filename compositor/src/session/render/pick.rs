//! What shows while something is chosen for a picture (Super+Shift+S): the rest of the screen is darkened and the choice
//! outlined; a drawn area has its handles and its size; the toolbar and the count of a delay are drawn too. A capture gets
//! the shade alone: the toolbar and the count are never in a picture.

use smithay::{
    backend::renderer::{
        Color32F, ImportAll, ImportMem,
        element::{Kind, memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement}, solid::SolidColorRenderElement},
    },
    utils::{Logical, Point, Rectangle, Scale, Size},
};

use super::{Drawn, Elements, Screen, rounded};
use crate::{
    colour_picker,
    frame::size_label,
    region::{self, Source},
    state::State,
};

/// The toolbar boxes: the words' box colour, and the one of the chosen buttons.
const CHOSEN: [u8; 3] = [44, 96, 196];
/// Record, once there is something to record.
const RECORD: [u8; 3] = [190, 38, 48];
/// Side of a handle's square, in points.
const HANDLE: i32 = 8;

fn colour(c: [u8; 3], alpha: f32) -> Color32F {
    Color32F::new(f32::from(c[0]) / 255.0, f32::from(c[1]) / 255.0, f32::from(c[2]) / 255.0, alpha)
}

/// Puts a picture with its top-left corner at `at` (in the layout), on this screen.
fn push_picture<R>(renderer: &mut R, out: &mut Drawn<R>, picture: &MemoryRenderBuffer, at: Point<i32, Logical>, screen: &Screen)
where
    R: rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let place = Point::<f64, Logical>::from((f64::from(at.x - screen.area.loc.x), f64::from(at.y - screen.area.loc.y))).to_physical(screen.scale);
    if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(renderer, place, picture, Some(1.0), None, None, Kind::Unspecified) {
        out.push(Elements::Picture(e));
    }
}

/// The colour picker's magnifier, centred on the pointer, or above a finger, with the colour's text under it. Never in
/// a capture: what it shows is read from one.
fn loupe<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let Some(picker) = state.colour_picker.as_ref().filter(|_| !screen.capture) else { return };
    let Some(loupe) = picker.loupe.as_ref() else { return };
    let side = (colour_picker::SAMPLE * colour_picker::CELL) as i32;
    let at: Point<i32, Logical> = picker.at.to_i32_round();
    let above = if picker.finger.is_some() { side } else { 0 };
    let corner = at - Point::from((side / 2, side / 2 + above));
    if let Some((label, size)) = &loupe.label {
        push_picture(renderer, out, label, Point::from((at.x - size.w / 2, corner.y + side + 4)), screen);
    }
    push_picture(renderer, out, &loupe.picture, corner, screen);
}

pub fn draw<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    loupe(renderer, state, screen, out);
    let Some(pick) = state.pick.as_ref() else { return };
    let scale = Scale::from(screen.scale);
    let area = screen.area;
    let place = |r: Rectangle<i32, Logical>| Rectangle::new(r.loc - area.loc, r.size).to_physical_precise_round(scale);
    let solid = |out: &mut Drawn<R>, index: usize, rect: Rectangle<i32, Logical>, colour: Color32F| {
        out.push(Elements::Solid(SolidColorRenderElement::new(pick.ids[index].clone(), place(rect), pick.commit, colour, Kind::Unspecified)));
    };
    let chosen = pick.chosen().filter(|r| r.size.w > 0 && r.size.h > 0);
    // everything is listed front to back: what is pushed first is on top. The words, boxes and handles come first, so
    // that the shade lies under them and darkens none of them. None of them is in a capture
    if !screen.capture {
        let font = size_label::font(state);
        // a picture of words, made once and kept
        let mut words = |out: &mut Drawn<R>, words: &str, box_colour: [u8; 3], at: &dyn Fn(Size<i32, Logical>) -> Point<i32, Logical>| {
            if let Some(font) = font {
                let (picture, size) = pick.words(words, box_colour, || size_label::picture(font, words, box_colour, size_label::WORDS));
                push_picture(renderer, out, &picture, at(size), screen);
            }
        };
        let middle = |rect: Rectangle<i32, Logical>, size: Size<i32, Logical>| rect.loc + Point::from(((rect.size.w - size.w) / 2, (rect.size.h - size.h) / 2));
        if let Some(left) = pick.left {
            words(out, &left.to_string(), size_label::LABEL, &|size| middle(area, size));
        } else {
            // a toolbar on every screen: a finger may be on another one than the pointer
            let buttons = region::toolbar(area, pick.tools());
            let below = buttons.iter().map(|(_, r)| r.loc.y + r.size.h).max().unwrap_or(area.loc.y);
            for (i, (button, rect)) in buttons.into_iter().enumerate() {
                // sharing's and recording's own light up once there is something to take
                let box_colour = match (pick.lit(button), button) {
                    (true, region::Button::Record) => RECORD,
                    (true, _) => CHOSEN,
                    (false, _) => size_label::LABEL,
                };
                words(out, pick.label(button), box_colour, &|size| middle(rect, size));
                solid(out, 16 + i, rect, colour(box_colour, 1.0));
            }
            // under the buttons, not in the middle: the pointer is often there
            if let Some(hint) = pick.hint() {
                words(out, hint, size_label::LABEL, &|size| Point::from((area.loc.x + (area.size.w - size.w) / 2, below + 10)));
            }
            if let Some(a) = pick.area.filter(|r| pick.source == Source::Area && r.size.w > 0 && r.size.h > 0) {
                // above the top-left corner, or inside it when there is no room above; in the pixels of the screen it starts on
                let dense = state.space.output_under(a.loc.to_f64()).next().map_or(screen.scale, |o| o.current_scale().fractional_scale());
                words(out, &size_label::text(region::in_pixels(a.size, dense)), size_label::LABEL, &|size| {
                    let above = a.loc.y - size.h - 4;
                    Point::from((a.loc.x, if above >= area.loc.y { above } else { a.loc.y + 4 }))
                });
                for (i, h) in region::HANDLES.into_iter().enumerate() {
                    let s = h.spot(a);
                    let square = Rectangle::new(((s.x.round() as i32) - HANDLE / 2, (s.y.round() as i32) - HANDLE / 2).into(), (HANDLE, HANDLE).into());
                    solid(out, 8 + i, square, Color32F::new(1.0, 1.0, 1.0, 1.0));
                }
            }
        }
    }
    // the outline is just outside the choice, so it hides none of it
    if let Some(chosen) = chosen {
        let outer = Rectangle::new((chosen.loc.x - 1, chosen.loc.y - 1).into(), (chosen.size.w + 2, chosen.size.h + 2).into());
        for (i, side) in region::around(outer, Some(chosen)).into_iter().enumerate() {
            if let Some(side) = side.intersection(area) {
                solid(out, 4 + i, side, Color32F::new(1.0, 1.0, 1.0, 1.0));
            }
        }
    }
    // no shade while a delay counts: the screen is in use then
    if !pick.counting() {
        for (i, part) in region::around(area, chosen).into_iter().enumerate() {
            if part.size.w > 0 && part.size.h > 0 {
                solid(out, i, part, Color32F::new(0.0, 0.0, 0.0, 0.4));
            }
        }
    }
}
