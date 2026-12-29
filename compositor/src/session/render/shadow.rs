//! The shadow round a window that the compositor frames: soft, a little below the window, and only outside it, so that a
//! see-through window is not darkened from behind. A small shader works out each pixel from how far it is from the
//! frame. Maximised, snapped and full-screen windows have none; programs that draw their own frame draw their own.

use smithay::{
    backend::renderer::{
        ImportAll, ImportMem,
        element::{Element, Id, Kind, RenderElement},
        gles::{GlesPixelProgram, GlesRenderer, Uniform, UniformName, UniformType},
        utils::CommitCounter,
    },
    desktop::Window,
    utils::{Buffer as BufferCoords, Logical, Physical, Point, Rectangle, Scale, user_data::UserDataMap},
};

use super::{Drawn, Elements, Screen, rounded::Shade};
use crate::{animation, config::Appearance, frame, state::State, windows};

/// The furthest a shadow may reach, in points.
const MOST_SIZE: u8 = 64;

const SHADER: &str = r#"
precision highp float;

uniform vec2 size;
uniform float alpha;
varying vec2 v_coords;
// the window with its frame: where it is in this picture and how large, and the radius of its corners
uniform vec4 body;
uniform float radius;
// how far the shadow reaches and how much lower than the window it is
uniform float reach;
uniform float lower;
// multiplied by how solid it is
uniform vec4 colour;

#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

// how far a point is outside a rectangle with round corners; below 0 inside
float outside(vec2 p, vec4 rect) {
    vec2 q = abs(p - rect.xy - rect.zw * 0.5) - rect.zw * 0.5 + radius;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radius;
}

void main() {
    vec2 p = v_coords * size;
    float away = clamp(outside(p - vec2(0.0, lower), body) / reach, 0.0, 1.0);
    float beside = clamp(outside(p, body) + 0.5, 0.0, 1.0);
    vec4 color = colour * ((1.0 - away) * (1.0 - away) * beside * alpha);

#if defined(DEBUG_FLAGS)
    if (tint == 1.0)
        color = vec4(0.0, 0.2, 0.0, 0.2) + color * 0.8;
#endif

    gl_FragColor = color;
}
"#;

struct Program(Option<GlesPixelProgram>);

/// The shader, made once for each graphics context. `None` if it cannot be made: windows then have no shadow.
fn program(renderer: &mut GlesRenderer) -> Option<GlesPixelProgram> {
    if renderer.egl_context().user_data().get::<Program>().is_none() {
        let uniforms = [
            UniformName::new("body", UniformType::_4f),
            UniformName::new("radius", UniformType::_1f),
            UniformName::new("reach", UniformType::_1f),
            UniformName::new("lower", UniformType::_1f),
            UniformName::new("colour", UniformType::_4f),
        ];
        let made = renderer
            .compile_custom_pixel_shader(SHADER, &uniforms)
            .inspect_err(|e| eprintln!("zohara-session: windows have no shadow, the shader did not build: {e}"))
            .ok();
        renderer.egl_context().user_data().insert_if_missing(|| Program(made));
    }
    renderer.egl_context().user_data().get::<Program>().and_then(|p| p.0.clone())
}

/// A colour written `#rrggbb`.
fn colour(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#').filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

/// Says what is wrong with the settings of the shadow.
pub fn check(settings: &Appearance) -> Result<(), String> {
    if settings.shadow_size.is_some_and(|s| s > MOST_SIZE) {
        return Err(format!("appearance.shadow_size must be 0 to {MOST_SIZE} points"));
    }
    if settings.shadow_strength.is_some_and(|s| !(0.0..=1.0).contains(&s)) {
        return Err("appearance.shadow_strength must be 0 to 1".into());
    }
    if settings.shadow_colour.as_deref().is_some_and(|c| colour(c).is_none()) {
        return Err("appearance.shadow_colour is a colour such as \"#000000\"".into());
    }
    Ok(())
}

/// How a shadow looks.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Style {
    /// In points.
    size: u8,
    strength: f32,
    colour: [u8; 3],
}

impl Style {
    /// `rule` is what a window rule says about this window: it wins over the switch in the settings. `None`: no shadow.
    fn of(settings: &Appearance, rule: Option<bool>) -> Option<Self> {
        let style = Self {
            size: settings.shadow_size.unwrap_or(24),
            strength: settings.shadow_strength.unwrap_or(0.35) as f32,
            colour: settings.shadow_colour.as_deref().and_then(colour).unwrap_or([0, 0, 0]),
        };
        (rule.or(settings.shadow).unwrap_or(true) && style.size > 0 && style.strength > 0.0).then_some(style)
    }

    /// A number that changes when the look does, to notice that it must be drawn again.
    fn stamp(&self, radius: f32) -> CommitCounter {
        let [r, g, b] = self.colour.map(usize::from);
        let strength = (self.strength * 1000.0).round() as usize;
        CommitCounter::from(((((strength << 8 | r) << 8 | g) << 8 | b) << 10) | (radius.round() as usize).min(1023))
    }
}

/// Where a shadow is drawn, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Place {
    /// All that it covers, on the screen.
    area: Rectangle<i32, Physical>,
    /// The window with its frame, from the corner of `area`. Nothing is drawn there.
    body: Rectangle<i32, Physical>,
    radius: f32,
    reach: i32,
    lower: i32,
}

impl Place {
    /// `outer` is the window with its frame on the screen.
    fn round(outer: Rectangle<i32, Physical>, radius: f64, size: u8, scale: f64) -> Option<Self> {
        let reach = (f64::from(size) * scale).round() as i32;
        if reach <= 0 || outer.size.w <= 0 || outer.size.h <= 0 {
            return None;
        }
        // as if the light came from a little above
        let lower = reach / 4;
        let radius = radius.min(f64::from(outer.size.w) / 2.0).min(f64::from(outer.size.h) / 2.0).max(0.0) as f32;
        let above = reach - lower;
        Some(Self {
            area: Rectangle::new((outer.loc.x - reach, outer.loc.y - above).into(), (outer.size.w + 2 * reach, outer.size.h + 2 * reach).into()),
            body: Rectangle::new((reach, above).into(), outer.size),
            radius,
            reach,
            lower,
        })
    }
}

pub struct Shadow {
    id: Id,
    program: GlesPixelProgram,
    place: Place,
    style: Style,
    alpha: f32,
}

impl Element for Shadow {
    fn id(&self) -> &Id {
        &self.id
    }

    fn current_commit(&self) -> CommitCounter {
        self.style.stamp(self.place.radius)
    }

    fn src(&self) -> Rectangle<f64, BufferCoords> {
        Rectangle::from_size((f64::from(self.place.area.size.w), f64::from(self.place.area.size.h)).into())
    }

    fn geometry(&self, _scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.place.area
    }

    fn alpha(&self) -> f32 {
        self.alpha
    }

    fn kind(&self) -> Kind {
        Kind::Unspecified
    }
}

impl<R: Shade> RenderElement<R> for Shadow {
    fn draw(
        &self,
        frame: &mut R::Frame<'_, '_>,
        _src: Rectangle<f64, BufferCoords>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        _opaque_regions: &[Rectangle<i32, Physical>],
        _cache: Option<&UserDataMap>,
    ) -> Result<(), R::Error> {
        let Place { area, body, radius, reach, lower } = self.place;
        let solid = self.style.strength;
        let [r, g, b] = self.style.colour.map(|c| f32::from(c) / 255.0 * solid);
        let uniforms = [
            Uniform::new("body", [body.loc.x as f32, body.loc.y as f32, body.size.w as f32, body.size.h as f32]),
            Uniform::new("radius", radius),
            Uniform::new("reach", reach as f32),
            Uniform::new("lower", lower as f32),
            Uniform::new("colour", [r, g, b, solid]),
        ];
        R::draw_shader(frame, &self.program, (area.size.w, area.size.h).into(), dst, damage, self.alpha, &uniforms)
    }
}

/// Kept for each window, so that only what changes is drawn again.
struct Kept(Id);

/// The shadow of a window framed as `layout`. Drawn after the window and its frame: it lies behind both.
pub fn draw<R>(renderer: &mut R, state: &State, window: &Window, screen: &Screen, layout: Option<&frame::Layout>, look: animation::Look, out: &mut Drawn<R>)
where
    R: Shade + ImportAll + ImportMem,
    R::TextureId: Clone + Send + 'static,
{
    let Some(layout) = layout.filter(|_| windows::mode(window) == windows::Mode::Normal) else { return };
    let Some(style) = Style::of(&state.config.appearance, windows::shadow_of(window)) else { return };
    // both corners are rounded to pixels on their own, as the frame's are
    let pixel = |x: i32, y: i32| -> Point<i32, Physical> {
        let at = Point::<i32, Logical>::from((x + look.across - screen.area.loc.x, y + look.down - screen.area.loc.y));
        at.to_f64().to_physical(screen.scale).to_i32_round()
    };
    let (title, client, border) = (layout.title, layout.client, layout.border);
    let from = pixel(title.loc.x - border, title.loc.y - border);
    let to = pixel(title.loc.x + title.size.w + border, client.loc.y + client.size.h + border);
    let outer = Rectangle::new(from, (to.x - from.x, to.y - from.y).into());
    let radius = f64::from(state.corner_radius(window, layout)) * screen.scale;
    let Some(place) = Place::round(outer, radius, style.size, screen.scale) else { return };
    let Some(program) = program(renderer.gles()) else { return };
    let kept = window.user_data().get_or_insert(|| Kept(Id::new()));
    out.push(Elements::Shadow(Shadow { id: kept.0.clone(), program, place, style, alpha: look.alpha }));
}

#[cfg(test)]
mod tests {
    use smithay::{
        backend::{
            allocator::Fourcc,
            renderer::{Bind, Color32F, ExportMem, Frame, Offscreen, Renderer, gles::GlesTexture},
        },
        utils::{Size, Transform},
    };

    use super::*;

    fn set(shadow: Option<bool>) -> Appearance {
        Appearance { shadow, ..Appearance::default() }
    }

    #[test]
    fn a_rule_wins_over_the_switch_and_nothing_is_drawn_for_none() {
        assert!(Style::of(&set(None), None).is_some(), "on unless set");
        assert!(Style::of(&set(Some(false)), None).is_none());
        assert!(Style::of(&set(None), Some(false)).is_none(), "shadow = false in a rule");
        assert!(Style::of(&set(Some(false)), Some(true)).is_some());
        assert!(Style::of(&Appearance { shadow_size: Some(0), ..set(None) }, None).is_none());
        assert!(Style::of(&Appearance { shadow_strength: Some(0.0), ..set(None) }, None).is_none());
    }

    #[test]
    fn the_settings_are_read_and_wrong_ones_named() {
        let look = Appearance { shadow_size: Some(10), shadow_strength: Some(1.0), shadow_colour: Some("#0a80FF".into()), ..set(None) };
        assert!(check(&look).is_ok());
        assert_eq!(Style::of(&look, None), Some(Style { size: 10, strength: 1.0, colour: [10, 128, 255] }));
        for bad in ["", "#", "#fff", "000000", "#00000g", "#+00000", "#0000000"] {
            assert!(check(&Appearance { shadow_colour: Some(bad.into()), ..set(None) }).is_err(), "{bad}");
        }
        assert!(check(&Appearance { shadow_size: Some(65), ..set(None) }).is_err());
        assert!(check(&Appearance { shadow_strength: Some(-0.1), ..set(None) }).is_err());
        assert!(check(&Appearance { shadow_strength: Some(f64::NAN), ..set(None) }).is_err());
    }

    #[test]
    fn a_changed_look_is_drawn_again() {
        let style = Style { size: 24, strength: 0.35, colour: [0, 0, 0] };
        let stamp = style.stamp(8.0);
        assert_eq!(stamp, style.stamp(8.0));
        for other in [Style { strength: 0.4, ..style }, Style { colour: [0, 0, 1], ..style }, Style { colour: [1, 0, 0], ..style }] {
            assert_ne!(stamp, other.stamp(8.0), "{other:?}");
        }
        assert_ne!(stamp, style.stamp(9.0));
    }

    #[test]
    fn it_reaches_further_below_than_above_and_starts_at_the_frame() {
        let outer = Rectangle::<i32, Physical>::new((100, 50).into(), (300, 200).into());
        for (scale, reach, lower) in [(1.0, 24, 6), (1.25, 30, 7), (2.0, 48, 12)] {
            let place = Place::round(outer, 8.0 * scale, 24, scale).unwrap();
            assert_eq!((place.reach, place.lower), (reach, lower));
            assert_eq!(place.body.loc + place.area.loc, outer.loc);
            assert_eq!(place.body.size, outer.size);
            assert_eq!(outer.loc.y - place.area.loc.y, reach - lower, "above");
            assert_eq!(place.area.loc.y + place.area.size.h - outer.loc.y - outer.size.h, reach + lower, "below");
            assert_eq!(outer.loc.x - place.area.loc.x, reach, "beside");
        }
        assert_eq!(Place::round(Rectangle::new((0, 0).into(), (10, 0).into()), 8.0, 24, 1.0), None);
        assert_eq!(Place::round(outer, 500.0, 24, 1.0).unwrap().radius, 100.0, "never more than half the window");
    }

    /// How dark the middle of a pixel of the picture should be: the shader's sum, done again here.
    fn expected(place: &Place, strength: f32, x: i32, y: i32) -> f32 {
        let outside = |px: f32, py: f32| {
            let (w, h) = (place.body.size.w as f32 / 2.0, place.body.size.h as f32 / 2.0);
            let qx = (px - place.body.loc.x as f32 - w).abs() - w + place.radius;
            let qy = (py - place.body.loc.y as f32 - h).abs() - h + place.radius;
            qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - place.radius
        };
        let (px, py) = ((x - place.area.loc.x) as f32 + 0.5, (y - place.area.loc.y) as f32 + 0.5);
        let away = (outside(px, py - place.lower as f32) / place.reach as f32).clamp(0.0, 1.0);
        (1.0 - away).powi(2) * (outside(px, py) + 0.5).clamp(0.0, 1.0) * strength
    }

    /// Draws a shadow over white with OpenGL in software, without a graphics card or a screen, and looks at the pixels.
    #[test]
    fn the_shader_draws_it_round_the_window_and_not_under_it() {
        let mut renderer = match zohara_gl_probe::software_renderer() {
            Ok(renderer) => renderer,
            Err(why) => {
                // on the build server it must be there, or nothing would be tested
                assert!(std::env::var_os("CI").is_none(), "no OpenGL in software: {why}");
                eprintln!("not tested, no OpenGL in software: {why}");
                return;
            }
        };
        let program = program(&mut renderer).expect("the shader builds");
        let (w, h) = (200, 160);
        let window = Rectangle::<i32, Physical>::new((50, 40).into(), (100, 60).into());
        let place = Place::round(window, 8.0, 24, 1.0).unwrap();
        let shadow = Shadow { id: Id::new(), program, place, style: Style { size: 24, strength: 0.5, colour: [0, 0, 0] }, alpha: 1.0 };

        let mut target: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, (w, h).into()).expect("a picture to draw into");
        let mut fb = renderer.bind(&mut target).expect("bind");
        let screen = Size::<i32, Physical>::from((w, h));
        {
            let mut frame = renderer.render(&mut fb, screen, Transform::Normal).expect("render");
            frame.clear(Color32F::new(1.0, 1.0, 1.0, 1.0), &[Rectangle::from_size(screen)]).expect("clear");
            let dst = shadow.geometry(Scale::from(1.0));
            RenderElement::<GlesRenderer>::draw(&shadow, &mut frame, shadow.src(), dst, &[Rectangle::from_size(dst.size)], &[], None).expect("draw");
            let _ = frame.finish().expect("finish").wait();
        }
        let mapping = renderer.copy_framebuffer(&fb, Rectangle::from_size((w, h).into()), Fourcc::Abgr8888).expect("copy");
        let pixels = renderer.map_texture(&mapping).expect("map").to_vec();
        let light = |x: i32, y: i32| pixels[((y * w + x) * 4) as usize];

        assert_eq!(light(100, 70), 255, "nothing under the window");
        assert_eq!((light(0, 0), light(w - 1, 0), light(100, 0)), (255, 255, 255), "nothing further away");
        assert!(light(100, 101) < 140, "dark just below the window: {}", light(100, 101));
        assert!(light(100, 38) > light(100, 101), "lighter above it than below");
        assert!(light(51, 98) < 255, "it shows in the round corner");
        for y in 0..h {
            for x in 0..w {
                let wanted = 255.0 * (1.0 - expected(&place, 0.5, x, y));
                assert!((f32::from(light(x, y)) - wanted).abs() <= 3.0, "at {x}, {y}: {} and not {wanted}", light(x, y));
            }
        }
    }
}
