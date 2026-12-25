//! Rounds the two bottom corners of a framed window's picture (the frame rounds its own). A small change to the
//! texture shader makes the corner pixels see-through.

#[cfg(feature = "drm")]
use smithay::backend::renderer::{
    gles::GlesFrame,
    multigpu::{MultiRenderer, MultiTexture, gbm::GbmGlesBackend},
};
use smithay::{
    backend::renderer::{
        ContextId, ImportAll, ImportMem, Renderer, Texture,
        utils::RendererSurfaceState,
        element::{Element, Id, Kind, RenderElement, surface::{WaylandSurfaceRenderElement, WaylandSurfaceTexture}},
        gles::{GlesPixelProgram, GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformName, UniformType},
        utils::{CommitCounter, DamageSet, OpaqueRegions},
    },
    utils::{Buffer as BufferCoords, Physical, Rectangle, Scale, Size, Transform, user_data::UserDataMap},
};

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
// the part of the texture that is drawn (where it starts, how much), the size on screen, and the corner's radius
uniform vec4 part;
uniform vec2 size;
uniform float radius;

#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

void main() {
    vec4 color = texture2D(tex, v_coords);

#if defined(NO_ALPHA)
    color = vec4(color.rgb, 1.0) * alpha;
#else
    color = color * alpha;
#endif

    vec2 p = (v_coords - part.xy) / part.zw * size;
    vec2 centre = vec2(clamp(p.x, radius, size.x - radius), size.y - radius);
    if (p.y > centre.y) {
        color *= clamp(radius - distance(p, centre) + 0.5, 0.0, 1.0);
    }

#if defined(DEBUG_FLAGS)
    if (tint == 1.0)
        color = vec4(0.0, 0.2, 0.0, 0.2) + color * 0.8;
#endif

    gl_FragColor = color;
}
"#;

/// Where a surface's picture is kept after it was drawn: under which renderer.
#[derive(Clone)]
pub enum DrawnWith {
    Gles(ContextId<GlesTexture>),
    /// The renderer for several graphics cards keeps its own textures, each holding one for each card.
    #[cfg(feature = "drm")]
    Multi(ContextId<MultiTexture>, ContextId<GlesTexture>),
}

impl DrawnWith {
    pub fn texture(&self, surface: &RendererSurfaceState) -> Option<GlesTexture> {
        match self {
            DrawnWith::Gles(context) => surface.texture::<GlesTexture>(context.clone()).cloned(),
            #[cfg(feature = "drm")]
            DrawnWith::Multi(context, under) => surface.texture::<MultiTexture>(context.clone())?.get::<Api>(under),
        }
    }
}

/// What rounding needs of a renderer: the one underneath that knows shaders.
pub trait Shade: Renderer {
    fn gles(&mut self) -> &mut GlesRenderer;
    fn drawn_with(&mut self) -> DrawnWith;
    fn use_program(frame: &mut Self::Frame<'_, '_>, program: Option<(GlesTexProgram, Vec<Uniform<'static>>)>);
    /// Draws a texture of the renderer underneath.
    fn draw_texture(frame: &mut Self::Frame<'_, '_>, texture: &GlesTexture, src: Rectangle<f64, BufferCoords>, dst: Rectangle<i32, Physical>, damage: &[Rectangle<i32, Physical>], transform: Transform, alpha: f32) -> Result<(), Self::Error>;
    /// Fills `dst` with what a shader works out for each pixel; `size` is what the shader is told it is.
    fn draw_shader(frame: &mut Self::Frame<'_, '_>, program: &GlesPixelProgram, size: Size<i32, BufferCoords>, dst: Rectangle<i32, Physical>, damage: &[Rectangle<i32, Physical>], alpha: f32, uniforms: &[Uniform<'static>]) -> Result<(), Self::Error>;
}

impl Shade for GlesRenderer {
    fn gles(&mut self) -> &mut GlesRenderer {
        self
    }

    fn drawn_with(&mut self) -> DrawnWith {
        DrawnWith::Gles(self.context_id())
    }

    fn use_program(frame: &mut Self::Frame<'_, '_>, program: Option<(GlesTexProgram, Vec<Uniform<'static>>)>) {
        match program {
            Some((program, uniforms)) => frame.override_default_tex_program(program, uniforms),
            None => frame.clear_tex_program_override(),
        }
    }

    fn draw_texture(frame: &mut Self::Frame<'_, '_>, texture: &GlesTexture, src: Rectangle<f64, BufferCoords>, dst: Rectangle<i32, Physical>, damage: &[Rectangle<i32, Physical>], transform: Transform, alpha: f32) -> Result<(), Self::Error> {
        frame.render_texture_from_to(texture, src, dst, damage, &[], transform, alpha, None, &[])
    }

    fn draw_shader(frame: &mut Self::Frame<'_, '_>, program: &GlesPixelProgram, size: Size<i32, BufferCoords>, dst: Rectangle<i32, Physical>, damage: &[Rectangle<i32, Physical>], alpha: f32, uniforms: &[Uniform<'static>]) -> Result<(), Self::Error> {
        frame.render_pixel_shader_to(program, Rectangle::from_size(size.to_f64()), dst, size, Some(damage), alpha, uniforms)
    }
}

#[cfg(feature = "drm")]
type Api = GbmGlesBackend<GlesRenderer, smithay::backend::drm::DrmDeviceFd>;

#[cfg(feature = "drm")]
impl<'a> Shade for MultiRenderer<'a, 'a, Api, Api> {
    fn gles(&mut self) -> &mut GlesRenderer {
        self.as_mut()
    }

    fn drawn_with(&mut self) -> DrawnWith {
        DrawnWith::Multi(self.context_id(), self.as_mut().context_id())
    }

    fn use_program(frame: &mut Self::Frame<'_, '_>, program: Option<(GlesTexProgram, Vec<Uniform<'static>>)>) {
        let frame: &mut GlesFrame<'_, '_> = frame.as_mut();
        match program {
            Some((program, uniforms)) => frame.override_default_tex_program(program, uniforms),
            None => frame.clear_tex_program_override(),
        }
    }

    fn draw_texture(frame: &mut Self::Frame<'_, '_>, texture: &GlesTexture, src: Rectangle<f64, BufferCoords>, dst: Rectangle<i32, Physical>, damage: &[Rectangle<i32, Physical>], transform: Transform, alpha: f32) -> Result<(), Self::Error> {
        let frame: &mut GlesFrame<'_, '_> = frame.as_mut();
        frame.render_texture_from_to(texture, src, dst, damage, &[], transform, alpha, None, &[]).map_err(smithay::backend::renderer::multigpu::Error::Render)
    }

    fn draw_shader(frame: &mut Self::Frame<'_, '_>, program: &GlesPixelProgram, size: Size<i32, BufferCoords>, dst: Rectangle<i32, Physical>, damage: &[Rectangle<i32, Physical>], alpha: f32, uniforms: &[Uniform<'static>]) -> Result<(), Self::Error> {
        let frame: &mut GlesFrame<'_, '_> = frame.as_mut();
        frame.render_pixel_shader_to(program, Rectangle::from_size(size.to_f64()), dst, size, Some(damage), alpha, uniforms).map_err(smithay::backend::renderer::multigpu::Error::Render)
    }
}

struct Program(Option<GlesTexProgram>);

/// The shader, made once for each graphics context. `None` if it cannot be made: corners then stay square.
pub fn program(renderer: &mut GlesRenderer) -> Option<GlesTexProgram> {
    if renderer.egl_context().user_data().get::<Program>().is_none() {
        let uniforms = [UniformName::new("part", UniformType::_4f), UniformName::new("size", UniformType::_2f), UniformName::new("radius", UniformType::_1f)];
        let made = renderer
            .compile_custom_texture_shader(SHADER, &uniforms)
            .inspect_err(|e| eprintln!("zohara-session: corners stay square, the shader did not build: {e}"))
            .ok();
        renderer.egl_context().user_data().insert_if_missing(|| Program(made));
    }
    renderer.egl_context().user_data().get::<Program>().and_then(|p| p.0.clone())
}

/// A surface's picture with rounded bottom corners.
pub struct Rounded<R: Renderer> {
    pub inner: WaylandSurfaceRenderElement<R>,
    pub program: GlesTexProgram,
    /// In pixels of the screen.
    pub radius: i32,
}

impl<R> Element for Rounded<R>
where
    R: Renderer + ImportAll + ImportMem,
    R::TextureId: 'static,
{
    fn id(&self) -> &Id {
        self.inner.id()
    }

    fn current_commit(&self) -> CommitCounter {
        self.inner.current_commit()
    }

    fn src(&self) -> Rectangle<f64, BufferCoords> {
        self.inner.src()
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.inner.geometry(scale)
    }

    fn transform(&self) -> Transform {
        self.inner.transform()
    }

    fn damage_since(&self, scale: Scale<f64>, commit: Option<CommitCounter>) -> DamageSet<i32, Physical> {
        self.inner.damage_since(scale, commit)
    }

    /// The corners let what is behind show through, so they are not counted as covering it.
    fn opaque_regions(&self, scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        let size = self.geometry(scale).size;
        let r = self.radius.min(size.w / 2).min(size.h);
        let corner = |x| Rectangle::<i32, Physical>::new((x, size.h - r).into(), (r, r).into());
        let corners = [corner(0), corner(size.w - r)];
        self.inner.opaque_regions(scale).iter().flat_map(|rect| rect.subtract_rects(corners)).collect()
    }

    fn alpha(&self) -> f32 {
        self.inner.alpha()
    }

    fn kind(&self) -> Kind {
        self.inner.kind()
    }
}

impl<R> RenderElement<R> for Rounded<R>
where
    R: Shade + ImportAll + ImportMem,
    R::TextureId: 'static,
{
    fn draw(
        &self,
        frame: &mut R::Frame<'_, '_>,
        src: Rectangle<f64, BufferCoords>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        cache: Option<&UserDataMap>,
    ) -> Result<(), R::Error> {
        // a turned picture would be rounded at the wrong edge: it is drawn as it is
        let whole = match self.inner.texture() {
            WaylandSurfaceTexture::Texture(texture) if self.inner.transform() == Transform::Normal => Some(texture.size()),
            _ => None,
        };
        if let Some(whole) = whole.filter(|w| w.w > 0 && w.h > 0) {
            let (w, h) = (f64::from(whole.w), f64::from(whole.h));
            let part = [src.loc.x / w, src.loc.y / h, src.size.w / w, src.size.h / h].map(|v| v as f32);
            let uniforms = vec![
                Uniform::new("part", part),
                Uniform::new("size", [dst.size.w as f32, dst.size.h as f32]),
                Uniform::new("radius", self.radius.min(dst.size.w / 2).min(dst.size.h) as f32),
            ];
            R::use_program(frame, Some((self.program.clone(), uniforms)));
        }
        let drawn = self.inner.draw(frame, src, dst, damage, opaque_regions, cache);
        R::use_program(frame, None);
        drawn
    }
}
