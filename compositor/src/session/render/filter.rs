//! The colour filter of the whole screen (`colour.rs`). The screen is drawn into a picture of its own, and that picture
//! is drawn once more with a small shader that applies the filter's matrix to every pixel. The lock screen is filtered
//! too; a capture is not (it is made by `render::for_capture`, which never comes here).

use std::{
    cell::RefCell,
    collections::HashMap,
    sync::atomic::{AtomicBool, Ordering},
};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            Bind, ImportAll, ImportMem, Offscreen, Renderer, Texture,
            damage::OutputDamageTracker,
            element::{Element, Id, Kind, RenderElement},
            gles::{GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformName, UniformType},
            utils::{CommitCounter, DamageSet, OpaqueRegions},
        },
    },
    output::Output,
    utils::{Buffer as BufferCoords, Physical, Rectangle, Scale, Size, Transform, user_data::UserDataMap},
};

use super::{Drawn, Elements, Shade, background, elements, screen_pixels};
use crate::{colour::Filter, state::State};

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
// one row of the filter's matrix for each colour: the weights of red, green and blue, and a constant
uniform vec4 row_r;
uniform vec4 row_g;
uniform vec4 row_b;
void main() {
    vec4 color = texture2D(tex, v_coords);
    vec3 c = color.rgb;
    vec3 result = vec3(dot(row_r.xyz, c) + row_r.w, dot(row_g.xyz, c) + row_g.w, dot(row_b.xyz, c) + row_b.w);
    gl_FragColor = vec4(clamp(result, 0.0, 1.0), color.a) * alpha;
}
"#;

/// The shader, made once for each graphics context. None when it does not build: the screen is then drawn as it is.
fn program(renderer: &mut GlesRenderer) -> Option<GlesTexProgram> {
    struct Made(Option<GlesTexProgram>);
    if renderer.egl_context().user_data().get::<Made>().is_none() {
        let uniforms = [
            UniformName::new("row_r", UniformType::_4f),
            UniformName::new("row_g", UniformType::_4f),
            UniformName::new("row_b", UniformType::_4f),
        ];
        let made = renderer
            .compile_custom_texture_shader(SHADER, &uniforms)
            .inspect_err(|e| eprintln!("zohara-session: the colour filter cannot be drawn, the shader did not build: {e}"))
            .ok();
        renderer.egl_context().user_data().insert_if_missing(|| Made(made));
    }
    renderer.egl_context().user_data().get::<Made>().and_then(|m| m.0.clone())
}

/// The whole screen as one picture, drawn through the filter's shader.
pub struct Filtered<R> {
    texture: GlesTexture,
    program: GlesTexProgram,
    rows: [[f32; 4]; 3],
    size: Size<i32, Physical>,
    id: Id,
    commit: CommitCounter,
    marker: std::marker::PhantomData<R>,
}

/// A screen's picture, kept from one frame to the next: only what changed is drawn into it again, and when nothing did
/// the element says so, so that the screen can rest.
struct Kept {
    texture: GlesTexture,
    tracker: OutputDamageTracker,
    size: Size<i32, Physical>,
    scale: f64,
    filter: Filter,
    id: Id,
    commit: CommitCounter,
    /// Whether the texture holds the last frame.
    drawn: bool,
}

/// The kept pictures of one graphics context, by the screen's name.
#[derive(Default)]
struct Pictures(RefCell<HashMap<String, Kept>>);

/// Takes this screen's picture out, or makes a new one when there is none for this size.
fn take(renderer: &mut GlesRenderer, name: &str, size: Size<i32, Physical>, scale: f64) -> Result<Kept, String> {
    renderer.egl_context().user_data().insert_if_missing(Pictures::default);
    let kept = renderer.egl_context().user_data().get::<Pictures>().and_then(|p| p.0.borrow_mut().remove(name));
    if let Some(kept) = kept.filter(|k| k.size == size && k.scale == scale) {
        return Ok(kept);
    }
    let area: Size<i32, BufferCoords> = (size.w, size.h).into();
    let texture: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, area).map_err(|e| e.to_string())?;
    // the parts are made for the screen's interface size, and must be drawn at it
    let tracker = OutputDamageTracker::new(size, scale, Transform::Normal);
    Ok(Kept { texture, tracker, size, scale, filter: Filter::Off, id: Id::new(), commit: CommitCounter::default(), drawn: false })
}

impl<R: Renderer> Element for Filtered<R> {
    fn id(&self) -> &Id {
        &self.id
    }

    fn current_commit(&self) -> CommitCounter {
        self.commit
    }

    fn src(&self) -> Rectangle<f64, BufferCoords> {
        Rectangle::from_size(self.texture.size().to_f64())
    }

    fn geometry(&self, _scale: Scale<f64>) -> Rectangle<i32, Physical> {
        Rectangle::from_size(self.size)
    }

    /// Nothing when the picture is the one asked about, else the whole screen.
    fn damage_since(&self, _scale: Scale<f64>, commit: Option<CommitCounter>) -> DamageSet<i32, Physical> {
        if commit == Some(self.commit) {
            return DamageSet::default();
        }
        DamageSet::from_slice(&[Rectangle::from_size(self.size)])
    }

    fn opaque_regions(&self, _scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        OpaqueRegions::from_slice(&[Rectangle::from_size(self.size)])
    }

    fn kind(&self) -> Kind {
        Kind::Unspecified
    }
}

impl<R: Shade + ImportAll + ImportMem> RenderElement<R> for Filtered<R> {
    fn draw(
        &self,
        frame: &mut R::Frame<'_, '_>,
        src: Rectangle<f64, BufferCoords>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        _opaque_regions: &[Rectangle<i32, Physical>],
        _cache: Option<&UserDataMap>,
    ) -> Result<(), R::Error> {
        let uniforms: Vec<Uniform<'static>> = vec![
            Uniform::new("row_r", self.rows[0]),
            Uniform::new("row_g", self.rows[1]),
            Uniform::new("row_b", self.rows[2]),
        ];
        R::use_program(frame, Some((self.program.clone(), uniforms)));
        let drawn = R::draw_texture(frame, &self.texture, src, dst, damage, Transform::Normal, 1.0);
        R::use_program(frame, None);
        drawn
    }
}

/// Whether the filter's failure has been reported already: a failure is said once, not for every picture.
static SAID: AtomicBool = AtomicBool::new(false);

/// The screen drawn through `filter`, as the one element to show. Err when the picture or the shader cannot be made.
pub fn screen<R>(renderer: &mut R, state: &State, output: &Output, filter: Filter) -> Result<Drawn<R>, String>
where
    R: Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let size = screen_pixels(output).ok_or("the screen has no mode")?;
    let gles = renderer.gles();
    let program = program(gles).ok_or("the shader did not build")?;
    let name = output.name();
    let mut kept = take(gles, &name, size, output.current_scale().fractional_scale())?;
    {
        // the screen as it is, drawn into the picture (the pointer too)
        let inside = elements(gles, state, output, true);
        let mut target = gles.bind(&mut kept.texture).map_err(|e| e.to_string())?;
        // a picture that failed to draw is dropped by the return here, and never shown: it may hold what was there before
        let result = kept
            .tracker
            .render_output(gles, &mut target, usize::from(kept.drawn), &inside, background(state))
            .map_err(|e| format!("{e:?}"))?;
        if result.damage.is_some() || kept.filter != filter {
            kept.commit.increment();
        }
    }
    kept.drawn = true;
    kept.filter = filter;
    let filtered = Filtered { texture: kept.texture.clone(), program, rows: filter.rows(), size, id: kept.id.clone(), commit: kept.commit, marker: std::marker::PhantomData };
    if let Some(pictures) = gles.egl_context().user_data().get::<Pictures>() {
        pictures.0.borrow_mut().insert(name, kept);
    }
    Ok(vec![Elements::Filtered(filtered)])
}

/// `screen`, or the screen as it is when the filter cannot be drawn (said once).
pub fn or_plain<R>(renderer: &mut R, state: &State, output: &Output, filter: Filter) -> Drawn<R>
where
    R: Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    match screen(renderer, state, output, filter) {
        Ok(drawn) => drawn,
        Err(e) => {
            if !SAID.swap(true, Ordering::Relaxed) {
                eprintln!("zohara-session: colour filter not drawn: {e}");
            }
            elements(renderer, state, output, true)
        }
    }
}
