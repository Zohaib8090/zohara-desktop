//! The two faces of the desktop cube. Each desktop is drawn into a picture of its own, and a shader shows that picture as
//! the side of a cube: for every point of the screen it follows the line from the eye to where it meets the face.

use std::{cell::RefCell, collections::HashMap, sync::atomic::{AtomicBool, Ordering}};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            Bind, ImportAll, ImportMem, Offscreen, Renderer, Texture,
            damage::OutputDamageTracker,
            element::{Element, Id, Kind, RenderElement, solid::SolidColorRenderElement},
            gles::{GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformName, UniformType},
            utils::{CommitCounter, DamageSet, OpaqueRegions},
            Color32F,
        },
    },
    desktop::Window,
    utils::{Buffer as BufferCoords, Logical, Physical, Point, Rectangle, Scale, Size, Transform, user_data::UserDataMap},
    wayland::shell::wlr_layer::Layer,
};

use super::{Drawn, Elements, Screen, Shade, desktop, wallpaper};
use crate::{animation, cube::pose, state::State};

const SHADER: &str = r#"#version 100
//_DEFINES_
#if defined(EXTERNAL)
#extension GL_OES_EGL_image_external : require
#endif
precision highp float;
#if defined(EXTERNAL)
uniform samplerExternalOES tex;
#else
uniform sampler2D tex;
#endif
uniform float alpha;
varying vec2 v_coords;
uniform float angle;
uniform float zoom;
// from the middle of the prism to the middle of a face two units wide: 1 for a cube
uniform float depth;
// how far down the eye looks, and where across the screen the cube is and how large
uniform float tilt;
uniform float shift;
uniform float scale;
void main() {
    float s = sin(angle);
    float c = cos(angle);
    vec2 p = (v_coords * 2.0 - 1.0 - vec2(shift, 0.0)) / scale * zoom;
    // the line from the eye through this point of the screen, and where it meets the face's plane
    // the eye stands where a face in front fills the screen, and goes up round the middle of that face
    float st = sin(tilt);
    float ct = cos(tilt);
    vec3 eye = vec3(0.0, -3.0 * st, depth + 3.0 * ct);
    vec3 way = vec3(p.x, p.y * ct + 3.0 * st, p.y * st - 3.0 * ct);
    float towards = way.x * s + way.z * c;
    if (eye.z * c <= depth || towards >= 0.0) discard;
    float t = (depth - eye.z * c) / towards;
    vec3 hit = eye + way * t;
    vec2 on_face = vec2(hit.x * c - hit.z * s, hit.y);
    if (abs(on_face.x) > 1.0 || abs(on_face.y) > 1.0) discard;
    vec4 color = texture2D(tex, on_face * 0.5 + 0.5);
    // a face turned away is darker
    gl_FragColor = vec4(color.rgb * (0.45 + 0.55 * c), color.a) * alpha;
}
"#;

fn program(renderer: &mut GlesRenderer) -> Option<GlesTexProgram> {
    struct Made(Option<GlesTexProgram>);
    if renderer.egl_context().user_data().get::<Made>().is_none() {
        let uniforms = [UniformName::new("angle", UniformType::_1f), UniformName::new("zoom", UniformType::_1f), UniformName::new("depth", UniformType::_1f), UniformName::new("tilt", UniformType::_1f), UniformName::new("shift", UniformType::_1f), UniformName::new("scale", UniformType::_1f)];
        let made = renderer
            .compile_custom_texture_shader(SHADER, &uniforms)
            .inspect_err(|e| eprintln!("zohara-session: the desktop cube cannot be drawn, the shader did not build: {e}"))
            .ok();
        renderer.egl_context().user_data().insert_if_missing(|| Made(made));
    }
    renderer.egl_context().user_data().get::<Made>().and_then(|m| m.0.clone())
}

/// One face, over the whole screen; what is outside it is left as it is.
pub struct Face<R> {
    texture: GlesTexture,
    program: GlesTexProgram,
    angle: f32,
    zoom: f32,
    depth: f32,
    tilt: f32,
    shift: f32,
    scale: f32,
    size: Size<i32, Physical>,
    id: Id,
    marker: std::marker::PhantomData<R>,
}

impl<R: Renderer> Element for Face<R> {
    fn id(&self) -> &Id {
        &self.id
    }

    fn current_commit(&self) -> CommitCounter {
        CommitCounter::default()
    }

    fn src(&self) -> Rectangle<f64, BufferCoords> {
        Rectangle::from_size(self.texture.size().to_f64())
    }

    fn geometry(&self, _scale: Scale<f64>) -> Rectangle<i32, Physical> {
        Rectangle::from_size(self.size)
    }

    fn damage_since(&self, _scale: Scale<f64>, _commit: Option<CommitCounter>) -> DamageSet<i32, Physical> {
        DamageSet::from_slice(&[Rectangle::from_size(self.size)])
    }

    fn opaque_regions(&self, _scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        OpaqueRegions::default()
    }

    fn kind(&self) -> Kind {
        Kind::Unspecified
    }
}

impl<R: Shade + ImportAll + ImportMem> RenderElement<R> for Face<R> {
    fn draw(
        &self,
        frame: &mut R::Frame<'_, '_>,
        src: Rectangle<f64, BufferCoords>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        _opaque_regions: &[Rectangle<i32, Physical>],
        _cache: Option<&UserDataMap>,
    ) -> Result<(), R::Error> {
        let uniforms: Vec<Uniform<'static>> = vec![Uniform::new("angle", self.angle), Uniform::new("zoom", self.zoom), Uniform::new("depth", self.depth), Uniform::new("tilt", self.tilt), Uniform::new("shift", self.shift), Uniform::new("scale", self.scale)];
        R::use_program(frame, Some((self.program.clone(), uniforms)));
        let drawn = R::draw_texture(frame, &self.texture, src, dst, damage, Transform::Normal, 1.0);
        R::use_program(frame, None);
        drawn
    }
}

/// The pictures of the faces, kept between frames: by the screen's name and which of the two.
#[derive(Default)]
struct Pictures(RefCell<HashMap<(String, usize), (Size<i32, Physical>, GlesTexture)>>);

fn picture(renderer: &mut GlesRenderer, key: (String, usize), size: Size<i32, Physical>) -> Result<GlesTexture, String> {
    renderer.egl_context().user_data().insert_if_missing(Pictures::default);
    let kept = renderer.egl_context().user_data().get::<Pictures>().and_then(|p| p.0.borrow().get(&key).cloned());
    if let Some((_, texture)) = kept.filter(|(s, _)| *s == size) {
        return Ok(texture);
    }
    let area: Size<i32, BufferCoords> = (size.w, size.h).into();
    let texture: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, area).map_err(|e| e.to_string())?;
    if let Some(pictures) = renderer.egl_context().user_data().get::<Pictures>() {
        pictures.0.borrow_mut().insert(key, (size, texture.clone()));
    }
    Ok(texture)
}

/// Draws one desktop (its windows, what lies under them and the wallpaper) into its picture.
fn face(renderer: &mut GlesRenderer, state: &State, screen: &Screen, which: usize, windows: &[(Window, Point<i32, Logical>)]) -> Result<GlesTexture, String> {
    let mut inside: Drawn<GlesRenderer> = Vec::new();
    for (window, at) in windows {
        let look = animation::Look { alpha: crate::windows::opacity_of(window), ..animation::Look::RESTING };
        desktop::push_away(renderer, state, window, screen, *at, look, &mut inside);
    }
    desktop::layers(renderer, state, screen, &[Layer::Bottom, Layer::Background], &mut inside);
    wallpaper::draw(renderer, state, screen, &mut inside);
    let mut texture = picture(renderer, (screen.output.name(), which), screen.pixels)?;
    let mut tracker = OutputDamageTracker::new(screen.pixels, screen.scale, Transform::Normal);
    {
        let mut target = renderer.bind(&mut texture).map_err(|e| e.to_string())?;
        tracker.render_output(renderer, &mut target, 0, &inside, super::background(state)).map_err(|e| format!("{e:?}"))?;
    }
    Ok(texture)
}

static SAID: AtomicBool = AtomicBool::new(false);

/// The cube of this moment, front to back. False when it cannot be drawn: the desktop is then drawn as usual.
pub fn draw<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>) -> bool
where
    R: Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let Some(view) = state.cube_view() else { return false };
    let pose = pose(view.progress, view.right);
    let gles = renderer.gles();
    let Some(program) = program(gles) else { return false };
    let mut faces = Vec::new();
    for (which, desktop, angle) in [(0, view.from, pose.left_face), (1, view.to, pose.coming_face)] {
        match face(gles, state, screen, which, &state.windows_on_face(desktop, screen.area)) {
            Ok(texture) => faces.push(Elements::Face(Face { texture, program: program.clone(), angle: angle as f32, zoom: pose.zoom as f32, depth: 1.0, tilt: 0.0, shift: 0.0, scale: 1.0, size: screen.pixels, id: Id::new(), marker: std::marker::PhantomData })),
            Err(e) => {
                if !SAID.swap(true, Ordering::Relaxed) {
                    eprintln!("zohara-session: desktop cube not drawn: {e}");
                }
                return false;
            }
        }
    }
    // the bars and notices stay where they are, in front
    desktop::layers(renderer, state, screen, &[Layer::Overlay, Layer::Top], out);
    out.extend(faces);
    // the room round the cube
    let id = screen.output.user_data().get_or_insert(|| Room(Id::new())).0.clone();
    out.push(Elements::Solid(SolidColorRenderElement::new(id, Rectangle::from_size(screen.pixels), CommitCounter::default(), Color32F::new(0.03, 0.035, 0.05, 1.0), Kind::Unspecified)));
    true
}

struct Room(Id);

/// The overview's cube, front to back: the bars and notices, the front desktop's name, the sides that can be seen, and the
/// wallpaper made darker behind them. False when it cannot be drawn: the overview is then drawn as usual.
pub fn browse<R>(renderer: &mut R, state: &State, screen: &Screen, out: &mut Drawn<R>) -> bool
where
    R: Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let Some(browse) = state.overview.as_ref().and_then(|o| o.cube.as_ref()) else { return false };
    let (pos, count, zoom) = (browse.pos(), browse.count, browse.zoom());
    let camera = state.cube_camera(screen.area);
    let depth = crate::cube::depth(count);
    let gles = renderer.gles();
    let Some(program) = program(gles) else { return false };
    let mut faces = Vec::new();
    // one picture a desktop, apart from the two of the turning cube
    for (desktop, angle) in crate::cube::sides(pos, count) {
        // turned away: not seen, and not worth a picture
        if !crate::cube::seen(angle, depth, camera.tilt) {
            continue;
        }
        match face(gles, state, screen, 2 + desktop, &state.windows_on_face(desktop, screen.area)) {
            Ok(texture) => faces.push(Elements::Face(Face { texture, program: program.clone(), angle: angle as f32, zoom: zoom as f32, depth: depth as f32, tilt: camera.tilt as f32, shift: camera.shift as f32, scale: camera.scale as f32, size: screen.pixels, id: Id::new(), marker: std::marker::PhantomData })),
            Err(e) => {
                if !SAID.swap(true, Ordering::Relaxed) {
                    eprintln!("zohara-session: desktop cube not drawn: {e}");
                }
                return false;
            }
        }
    }
    desktop::layers(renderer, state, screen, &[Layer::Overlay, Layer::Top], out);
    // the strip of desktops and the tray of windows, over the cube; gone while it comes forward
    if !browse.going() {
        crate::frame::draw_overview(renderer, state, screen, out);
    }
    out.extend(faces);
    let dim = screen.output.user_data().get_or_insert(|| Room(Id::new())).0.clone();
    // darker the further the cube stands back
    let shade = (0.6 * (zoom - 1.0) / (crate::cube::AWAY - 1.0)).clamp(0.0, 0.6) as f32;
    out.push(Elements::Solid(SolidColorRenderElement::new(dim, Rectangle::from_size(screen.pixels), CommitCounter::default(), Color32F::new(0.0, 0.0, 0.0, shade), Kind::Unspecified)));
    wallpaper::draw(renderer, state, screen, out);
    true
}
