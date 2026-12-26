//! Draws the pictures of the running shares (`share.rs`). Each share keeps the picture it drew last, so only what changed
//! is drawn again, and a picture is copied out and sent only when something changed.

use std::time::Duration;

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            Bind, ExportMem, Offscreen,
            damage::OutputDamageTracker,
            element::{AsRenderElements, surface::WaylandSurfaceRenderElement},
            gles::{GlesRenderbuffer, GlesRenderer},
        },
    },
    output::Output,
    utils::{Buffer as BufferCoords, Clock, Logical, Monotonic, Physical, Point, Rectangle, Size, Transform},
    wayland::image_copy_capture::CaptureFailureReason,
};
use zohara_shm_write::write_picture;

use crate::{
    protocols::root_of,
    render::{self, Drawn, Elements},
    share::{Live, Target},
    state::State,
};

/// The picture a share drew last, and what was in it.
pub struct Canvas {
    size: Size<i32, BufferCoords>,
    tracker: OutputDamageTracker,
    target: GlesRenderbuffer,
    /// Whether `target` holds a whole picture that can be drawn on.
    drawn: bool,
}

/// What a share shows now.
struct Scene {
    elements: Drawn<GlesRenderer>,
    background: [f32; 4],
    transform: Transform,
    tracker: OutputDamageTracker,
}

impl State {
    /// Whether a share waits for a picture that can be made while this screen is drawn: its own, or a window's (which is
    /// drawn alone, with whichever screen comes first).
    pub fn share_waits(&self, output: &Output) -> bool {
        self.share.live.iter().any(|l| l.frame.is_some() && self.drawn_with_screen(l, output))
    }

    fn drawn_with_screen(&self, live: &Live, output: &Output) -> bool {
        // nothing is sent while the screen is locked, as for a screenshot (the lock screen can show the typed password):
        // the share waits
        !self.lock.locked
            && match &live.target {
                Target::Screen(name) => *name == output.name(),
                Target::Window(_) => true,
            }
    }

    /// Sends the shares that wait their next picture, where something changed. `shown` is the screen whose picture
    /// `output` has (another one on a mirror).
    pub fn serve_shares(&mut self, renderer: &mut GlesRenderer, output: &Output, shown: &Output) {
        let mut shares = std::mem::take(&mut self.share.live);
        for live in &mut shares {
            if live.frame.is_none() || !self.drawn_with_screen(live, output) {
                continue;
            }
            let Some(scene) = self.scene_of(renderer, live, output, shown) else { continue };
            let transform = scene.transform;
            match draw(renderer, live, scene) {
                // nothing changed: the picture stays asked for
                Ok(None) => {}
                Ok(Some((pixels, damage))) => {
                    let Some(frame) = live.frame.take() else { continue };
                    if write_picture(&frame.buffer(), live.size.w as usize, live.size.h as usize, &pixels) {
                        frame.success(transform, damage, Duration::from(Clock::<Monotonic>::new().now()));
                    } else {
                        live.canvas = None;
                        frame.fail(CaptureFailureReason::BufferConstraints);
                    }
                }
                Err(e) => {
                    eprintln!("zohara-session: could not draw what is shared: {e}");
                    live.canvas = None;
                    if let Some(frame) = live.frame.take() {
                        frame.fail(CaptureFailureReason::Unknown);
                    }
                }
            }
        }
        self.share.live = shares;
    }

    fn scene_of(&self, renderer: &mut GlesRenderer, live: &Live, output: &Output, shown: &Output) -> Option<Scene> {
        let with_pointer = live.session.draw_cursor();
        match &live.target {
            Target::Screen(_) => {
                let mode = output.current_mode()?.size;
                // between two modes: `sync_shares` gives the share its new size in a moment
                if (mode.w, mode.h) != (live.size.w, live.size.h) {
                    return None;
                }
                Some(Scene {
                    elements: render::for_capture(renderer, self, shown, with_pointer),
                    background: render::background(self),
                    transform: output.current_transform(),
                    tracker: OutputDamageTracker::from_mode_source(output),
                })
            }
            Target::Window(ident) => {
                let surface = self.foreign.surface_of(ident)?;
                let (window, scale, _) = self.window_to_picture(&surface)?;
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
                let size: Size<i32, Physical> = (live.size.w, live.size.h).into();
                Some(Scene {
                    elements,
                    background: [0.0, 0.0, 0.0, 1.0],
                    transform: Transform::Normal,
                    tracker: OutputDamageTracker::new(size, scale, Transform::Normal),
                })
            }
        }
    }
}

type Drawing = (Vec<u8>, Vec<Rectangle<i32, BufferCoords>>);

/// Draws what changed since the share's last picture. `None`: nothing did. Else the whole picture, and what changed.
fn draw(renderer: &mut GlesRenderer, live: &mut Live, scene: Scene) -> Result<Option<Drawing>, String> {
    let size = live.size;
    if live.canvas.as_ref().is_none_or(|c| c.size != size) {
        let target = renderer.create_buffer(Fourcc::Argb8888, size).map_err(|e| e.to_string())?;
        live.canvas = Some(Canvas { size, tracker: scene.tracker, target, drawn: false });
    }
    let Some(canvas) = live.canvas.as_mut() else { return Ok(None) };
    let mut frame = renderer.bind(&mut canvas.target).map_err(|e| e.to_string())?;
    // taken back only once the picture is whole
    let age = usize::from(std::mem::replace(&mut canvas.drawn, false));
    let result = canvas.tracker.render_output(renderer, &mut frame, age, &scene.elements, scene.background).map_err(|e| format!("{e:?}"))?;
    let Some(damage) = result.damage.cloned() else {
        canvas.drawn = age == 1;
        return Ok(None);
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
