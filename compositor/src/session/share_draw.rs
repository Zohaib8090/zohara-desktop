//! Draws the pictures of the running shares (`share.rs`). Each share keeps the picture it drew last, so only what changed
//! is drawn again, and a picture is copied out and sent only when something changed. Behind the lock, and while nobody has
//! said yes (`Live::veiled`), the picture is plain black: neither the lock screen (a password shown with the eye would be
//! in it) nor what is behind it.
//! The frame round a shared part, on the screen itself, is drawn here too (`outline`).

use std::time::{Duration, Instant};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            Bind, Color32F, ExportMem, ImportAll, ImportMem, Offscreen,
            damage::OutputDamageTracker,
            element::{
                AsRenderElements, Id, Kind,
                solid::SolidColorRenderElement,
                surface::WaylandSurfaceRenderElement,
                utils::{Relocate, RelocateRenderElement, RescaleRenderElement},
            },
            gles::{GlesRenderbuffer, GlesRenderer},
            utils::CommitCounter,
        },
    },
    output::Output,
    utils::{Buffer as BufferCoords, Clock, Logical, Monotonic, Physical, Point, Rectangle, Size, Transform},
    reexports::wayland_protocols::ext::image_copy_capture::v1::server::ext_image_copy_capture_frame_v1::FailureReason,
};
use zohara_shm_write::write_picture;

use crate::{
    protocols::root_of,
    record, region,
    render::{self, Drawn, Elements, Screen, rounded},
    share::{Live, Target, fit},
    state::State,
};

/// The picture a share or a recording drew last, and what was in it.
pub struct Canvas {
    size: Size<i32, BufferCoords>,
    tracker: OutputDamageTracker,
    target: GlesRenderbuffer,
    /// Whether `target` holds a whole picture that can be drawn on.
    drawn: bool,
}

/// An unchanged picture is sent again after this long.
const AGAIN: Duration = Duration::from_millis(500);

/// The frame round a shared part, in points and colour.
const LINE: i32 = 3;
const AMBER: [f32; 4] = [0.95, 0.48, 0.05, 1.0];
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// The ring of a click in a recording: its radius from and to, and the side of its dots, in points.
const RING_FROM: f64 = 8.0;
const RING_TO: f64 = 24.0;
const RING_DOT: f64 = 4.0;

/// One part of a share's picture, fitted and moved into place.
type Placed = RelocateRenderElement<RescaleRenderElement<Elements<GlesRenderer>>>;

/// The parts drawn `factor` as large, from their top left corner, then moved `by`.
fn placed(elements: Drawn<GlesRenderer>, by: Point<i32, Physical>, factor: f64) -> Vec<Placed> {
    elements
        .into_iter()
        .map(|e| RelocateRenderElement::from_element(RescaleRenderElement::from_element(e, (0, 0).into(), factor), by, Relocate::Relative))
        .collect()
}

/// What a picture is made of: a share's (`share.rs`) or a recording's (`record.rs`).
pub struct View<'a> {
    pub target: &'a Target,
    pub size: Size<i32, Physical>,
    /// Whether the pointer is in it.
    pub pointer: bool,
    /// Plain black, or for a screen what the lock shows of it: nothing.
    pub dark: bool,
    pub over: bool,
    pub fitted: bool,
    pub beside: &'a [Id; 4],
    /// Upright, and cut to the picture's size (a recording), rather than as the screen is turned (a share of a screen).
    pub upright: bool,
}

/// What a share shows now.
struct Scene {
    elements: Vec<Placed>,
    /// A point of the desktop (in points) is at `(point - .0) * .1 + .2` in the picture.
    map: (Point<f64, Logical>, f64, Point<f64, Physical>),
    /// Smaller than it is, or not where it lies: the picture does not have the share's own size.
    fitted: bool,
    background: [f32; 4],
    transform: Transform,
    tracker: OutputDamageTracker,
}

impl State {
    /// Whether a share waits for a picture that can be made while this screen is drawn: its own, or a window's (which is
    /// drawn alone, with whichever screen comes first).
    pub fn share_waits(&self, output: &Output) -> bool {
        self.share.live.iter().any(|l| due(l) && self.drawn_with_screen(l, output))
    }

    fn drawn_with_screen(&self, live: &Live, output: &Output) -> bool {
        // its screen may be the thing that went: the black picture is made with whichever screen comes
        if live.over {
            return true;
        }
        match &live.target {
            Target::Screen(name) | Target::Area(name, _) => *name == output.name(),
            Target::Window(_) => true,
        }
    }

    /// Sends the shares that wait their next picture, where something changed. `shown` is the screen whose picture
    /// `output` has (another one on a mirror).
    pub fn serve_shares(&mut self, renderer: &mut GlesRenderer, output: &Output, shown: &Output) {
        let mut shares = std::mem::take(&mut self.share.live);
        for live in &mut shares {
            if !due(live) || !self.drawn_with_screen(live, output) {
                continue;
            }
            // the lock or the veil came or went, or what was shown did: the next picture is drawn whole
            let dark = self.lock.locked || live.veiled || live.over;
            if std::mem::replace(&mut live.dark, dark) != dark {
                live.canvas = None;
            }
            let view = View {
                target: &live.target,
                size: (live.size.w, live.size.h).into(),
                pointer: live.session.paint_cursor,
                dark,
                over: live.over,
                fitted: live.fitted,
                beside: &live.beside,
                upright: false,
            };
            let Some(scene) = self.scene_of(renderer, &view, output, shown) else { continue };
            // another way of drawing wants a new picture to draw on
            if std::mem::replace(&mut live.fitted, scene.fitted) != scene.fitted {
                live.canvas = None;
            }
            let transform = scene.transform;
            // the first is always sent; after it a black one (locked, not yet allowed, over) only when it changes
            let asked = live.frame.is_some();
            let again = live.sent.is_none_or(|at| !live.dark && at.elapsed() >= AGAIN);
            let drawn = draw(renderer, &mut live.canvas, live.size, scene, asked, again);
            if matches!(drawn, Ok(Some(_))) {
                live.sent = Some(Instant::now());
            }
            match drawn {
                // nothing changed: the picture stays asked for
                Ok(None) => {}
                Ok(Some((pixels, damage))) => {
                    let Some(frame) = live.frame.take() else { continue };
                    if write_picture(&frame.buffer(), live.size.w as usize, live.size.h as usize, &pixels) {
                        frame.success(live.size, transform, damage, Duration::from(Clock::<Monotonic>::new().now()));
                    } else {
                        live.canvas = None;
                        frame.fail(FailureReason::BufferConstraints);
                    }
                }
                Err(e) => {
                    eprintln!("zohara-session: could not draw what is shared: {e}");
                    live.canvas = None;
                    if let Some(frame) = live.frame.take() {
                        frame.fail(FailureReason::Unknown);
                    }
                }
            }
        }
        self.share.live = shares;
    }

    /// Sends the recordings that run their next picture, where something changed (`record.rs`). `shown` as above.
    pub fn draw_takes(&mut self, renderer: &mut GlesRenderer, output: &Output, shown: &Output) {
        let mut takes = std::mem::take(&mut self.record.takes);
        let first = self.space.outputs().next() == Some(output);
        for take in &mut takes {
            let here = match &take.target {
                Target::Screen(name) | Target::Area(name, _) => *name == output.name(),
                // a window is drawn alone, with whichever screen comes first
                Target::Window(_) => first,
            };
            if !here || !take.wants_frame() {
                continue;
            }
            let size: Size<i32, Physical> = (take.size.w, take.size.h).into();
            let view = View {
                target: &take.target,
                size,
                pointer: take.choices.pointer,
                dark: self.lock.locked,
                over: self.lock.locked,
                fitted: take.fitted,
                beside: &take.beside,
                upright: true,
            };
            let Some(mut scene) = self.scene_of(renderer, &view, output, shown) else { continue };
            if take.choices.clicks {
                let mut front = placed(self.rings(&scene), (0, 0).into(), 1.0);
                front.append(&mut scene.elements);
                scene.elements = front;
            }
            if std::mem::replace(&mut take.fitted, scene.fitted) != scene.fitted {
                take.canvas = None;
            }
            match draw(renderer, &mut take.canvas, take.size, scene, true, !take.sent) {
                Ok(Some((pixels, _))) => take.give(pixels),
                Ok(None) => {}
                Err(e) => {
                    eprintln!("zohara-session: could not draw what is recorded: {e}");
                    take.canvas = None;
                }
            }
        }
        takes.append(&mut self.record.takes);
        self.record.takes = takes;
    }

    /// A ring of dots where each click of a moment ago was, growing and fading, in the pixels of the picture.
    fn rings(&self, scene: &Scene) -> Drawn<GlesRenderer> {
        let (origin, k, shift) = scene.map;
        let mut out = Vec::new();
        for (at, when) in &self.record.clicks {
            let t = (when.elapsed().as_secs_f64() / record::RING.as_secs_f64()).min(1.0);
            let centre = ((at.x - origin.x) * k + shift.x, (at.y - origin.y) * k + shift.y);
            let alpha = (1.0 - t * t) as f32;
            let dot = (RING_DOT * k).round().max(2.0) as i32;
            for (x, y) in crate::locate::dots(centre, (RING_FROM + (RING_TO - RING_FROM) * t) * k, crate::locate::DOTS) {
                let place = Rectangle::<i32, Physical>::new((x.round() as i32 - dot / 2, y.round() as i32 - dot / 2).into(), (dot, dot).into());
                // premultiplied, as the renderer takes it
                let colour = Color32F::new(AMBER[0] * alpha, AMBER[1] * alpha, AMBER[2] * alpha, alpha);
                out.push(Elements::Solid(SolidColorRenderElement::new(Id::new(), place, CommitCounter::default(), colour, Kind::Unspecified)));
            }
        }
        out
    }

    fn scene_of(&self, renderer: &mut GlesRenderer, view: &View, output: &Output, shown: &Output) -> Option<Scene> {
        let with_pointer = view.pointer;
        let size = view.size;
        let plain = |scale: f64| OutputDamageTracker::new(size, scale, Transform::Normal);
        let dark = view.dark;
        let nowhere = (Point::from((0.0, 0.0)), 1.0, Point::from((0.0, 0.0)));
        // nothing of the screen or window is looked at: it may not be there any more
        if view.over || (dark && matches!(view.target, Target::Window(_))) {
            return Some(Scene { elements: Vec::new(), map: nowhere, fitted: view.fitted, background: BLACK, transform: Transform::Normal, tracker: plain(1.0) });
        }
        // where this screen's points are in a picture of its pixels
        let origin = self.space.output_geometry(output).map_or(Point::from((0.0, 0.0)), |g| g.loc.to_f64());
        let dense = output.current_scale().fractional_scale();
        let everything = |renderer: &mut GlesRenderer| if dark { Vec::new() } else { render::for_capture(renderer, self, shown, with_pointer) };
        let background = if dark { BLACK } else { render::background(self) };
        match view.target {
            // the screen at the size the share has: drawn as it is shown, turned and all
            Target::Screen(_) if !view.upright && output.current_mode().is_some_and(|m| (m.size.w, m.size.h) == (size.w, size.h)) => Some(Scene {
                elements: placed(everything(renderer), (0, 0).into(), 1.0),
                map: (origin, dense, Point::from((0.0, 0.0))),
                fitted: false,
                background,
                transform: output.current_transform(),
                tracker: OutputDamageTracker::from_mode_source(output),
            }),
            // otherwise upright, fitted in: the whole of a screen that changed, or the part that is shared
            Target::Screen(_) | Target::Area(..) => {
                let part = match view.target {
                    Target::Area(..) => self.share_part(view.target)?,
                    // a recording of a screen with an odd side leaves its last row out rather than shrink everything
                    _ => {
                        let whole = render::screen_pixels(output)?;
                        let cut = view.upright && whole.w >= size.w && whole.h >= size.h && whole.w - size.w < 2 && whole.h - size.h < 2;
                        Rectangle::from_size(if cut { size } else { whole })
                    }
                };
                let (at, factor) = fit(part.size, size);
                let corner = part.loc.to_f64().upscale(factor).to_i32_round::<i32>();
                let mut elements = placed(everything(renderer), at - corner, factor);
                // what lies beside the part is not in the picture, also where the picture is larger than the part
                let taken = Rectangle::new(at, part.size.to_f64().upscale(factor).to_i32_round());
                if taken.size != size {
                    let beside = region::around(logical(Rectangle::from_size(size)), Some(logical(taken)));
                    let bars = view.beside.iter().zip(beside).filter(|(_, r)| r.size.w > 0 && r.size.h > 0).map(|(id, r)| {
                        let place = Rectangle::<i32, Physical>::new((r.loc.x, r.loc.y).into(), (r.size.w, r.size.h).into());
                        Elements::Solid(SolidColorRenderElement::new(id.clone(), place, CommitCounter::default(), Color32F::from(BLACK), Kind::Unspecified))
                    });
                    let mut front = placed(bars.collect(), (0, 0).into(), 1.0);
                    front.append(&mut elements);
                    elements = front;
                }
                let map = (origin, dense * factor, (at - corner).to_f64());
                Some(Scene { elements, map, fitted: true, background, transform: Transform::Normal, tracker: plain(dense) })
            }
            Target::Window(ident) => {
                let surface = self.foreign.surface_of(ident)?;
                let (window, scale, now) = self.window_to_picture(&surface)?;
                // asked again here: a rule may have matched in this round
                if crate::windows::hidden_from_capture(&window) {
                    return None;
                }
                let mut elements: Drawn<GlesRenderer> = Vec::new();
                match self.space.element_geometry(&window) {
                    Some(place) => {
                        let over = self.surface_under(self.pointer_location).and_then(|(s, _)| self.window_of(&root_of(&s)));
                        if with_pointer && over.as_ref() == Some(&window) {
                            render::pointer_in(renderer, self, output, place, scale.x, &mut elements);
                        }
                    }
                    // off the screens nothing else tells it to go on drawing
                    None => window.send_frame(output, self.start_time.elapsed(), Some(Duration::ZERO), |_, _| Some(output.clone())),
                }
                let at = Point::<i32, Logical>::from((0, 0)) - window.geometry().loc;
                let parts: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
                    window.render_elements(renderer, at.to_physical_precise_round(scale), scale, 1.0);
                elements.extend(parts.into_iter().map(Elements::Surface));
                let (at, factor) = fit(now, size);
                let place = self.space.element_geometry(&window).map_or(Point::from((0.0, 0.0)), |g| g.loc.to_f64());
                let map = (place, scale.x * factor, at.to_f64());
                // a window of odd size has a row of black: that is not a window that changed
                let fitted = factor < 1.0 || now.w + 1 < size.w || now.h + 1 < size.h;
                Some(Scene { elements: placed(elements, at, factor), map, fitted, background: BLACK, transform: Transform::Normal, tracker: plain(scale.x) })
            }
        }
    }
}

/// The same rectangle for `region::around`, which counts in points; here the numbers are pixels.
fn logical(r: Rectangle<i32, Physical>) -> Rectangle<i32, Logical> {
    Rectangle::new((r.loc.x, r.loc.y).into(), (r.size.w, r.size.h).into())
}

/// The frame round each part of this screen that is shared, for the person: just outside the part, so never in it.
pub fn outline<R>(state: &State, screen: &Screen, out: &mut Drawn<R>)
where
    R: rounded::Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    for live in state.share.live.iter().filter(|l| !l.veiled && !l.over) {
        let Target::Area(name, _) = &live.target else { continue };
        if *name != screen.output.name() {
            continue;
        }
        let Some(part) = state.share_part(&live.target) else { continue };
        // in the screen's pixels, so that no rounding puts a line into the part
        let line = (f64::from(LINE) * screen.scale).round() as i32;
        let outer = Rectangle::<i32, Logical>::new((part.loc.x - line, part.loc.y - line).into(), (part.size.w + 2 * line, part.size.h + 2 * line).into());
        let hole = Rectangle::<i32, Logical>::new((part.loc.x, part.loc.y).into(), (part.size.w, part.size.h).into());
        for (id, side) in live.outline.iter().zip(region::around(outer, Some(hole))) {
            if side.size.w > 0 && side.size.h > 0 {
                let place = Rectangle::<i32, Physical>::new((side.loc.x, side.loc.y).into(), (side.size.w, side.size.h).into());
                out.push(Elements::Solid(SolidColorRenderElement::new(id.clone(), place, CommitCounter::default(), Color32F::from(AMBER), Kind::Unspecified)));
            }
        }
    }
}

/// Whether a share has something to draw: a picture is waited for, or it is new. A new one is drawn before anything is
/// asked for, so that its first picture only needs copying: the portal program allows that one a thirtieth of a second.
fn due(live: &Live) -> bool {
    live.frame.is_some() || (live.sent.is_none() && live.canvas.is_none())
}

type Drawing = (Vec<u8>, Vec<Rectangle<i32, BufferCoords>>);

/// Draws what changed since the last picture. `None`: nothing did (and it is not to be sent `again`), or nobody waits
/// for it yet (`asked`). Else the whole picture, and what changed.
fn draw(renderer: &mut GlesRenderer, kept: &mut Option<Canvas>, size: Size<i32, BufferCoords>, scene: Scene, asked: bool, again: bool) -> Result<Option<Drawing>, String> {
    if kept.as_ref().is_none_or(|c| c.size != size) {
        let target = renderer.create_buffer(Fourcc::Argb8888, size).map_err(|e| e.to_string())?;
        *kept = Some(Canvas { size, tracker: scene.tracker, target, drawn: false });
    }
    let Some(canvas) = kept.as_mut() else { return Ok(None) };
    let mut frame = renderer.bind(&mut canvas.target).map_err(|e| e.to_string())?;
    // taken back only once the picture is whole
    let age = usize::from(std::mem::replace(&mut canvas.drawn, false));
    let result = canvas.tracker.render_output(renderer, &mut frame, age, &scene.elements, scene.background).map_err(|e| format!("{e:?}"))?;
    // drawn ahead: nothing to copy yet
    if !asked {
        canvas.drawn = true;
        return Ok(None);
    }
    let damage = match result.damage.cloned() {
        Some(damage) => damage,
        None if again => Vec::new(),
        None => {
            canvas.drawn = age == 1;
            return Ok(None);
        }
    };
    let whole = Rectangle::from_size(size);
    let copy = renderer.copy_framebuffer(&frame, whole, Fourcc::Argb8888).map_err(|e| e.to_string())?;
    let pixels = renderer.map_texture(&copy).map_err(|e| e.to_string())?.to_vec();
    canvas.drawn = true;
    Ok(Some((pixels, changed(&damage, size, scene.transform))))
}

/// What changed, in the picture's pixels. On a turned screen the whole picture.
fn changed(damage: &[Rectangle<i32, Physical>], size: Size<i32, BufferCoords>, transform: Transform) -> Vec<Rectangle<i32, BufferCoords>> {
    let whole = Rectangle::from_size(size);
    if transform != Transform::Normal || damage.is_empty() {
        return vec![whole];
    }
    damage
        .iter()
        .filter_map(|r| Rectangle::new((r.loc.x, r.loc.y).into(), (r.size.w, r.size.h).into()).intersection(whole))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_changed_stays_inside_the_picture() {
        let size = Size::from((100, 50));
        let part = [Rectangle::<i32, Physical>::new((90, 40).into(), (20, 20).into())];
        assert_eq!(changed(&part, size, Transform::Normal), [Rectangle::new((90, 40).into(), (10, 10).into())]);
        assert_eq!(changed(&part, size, Transform::_90), [Rectangle::from_size(size)]);
        assert_eq!(changed(&[], size, Transform::Normal), [Rectangle::from_size(size)]);
    }
}
