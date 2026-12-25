//! A closed window's last picture, fading out where it was. The program and its surface are gone by now: only the
//! texture already on the graphics card is left, so it is drawn by the renderer underneath.

use smithay::{
    backend::renderer::{
        element::{Element, Id, Kind, RenderElement},
        gles::GlesTexture,
        utils::CommitCounter,
    },
    utils::{Buffer as BufferCoords, Physical, Rectangle, Scale, Transform, user_data::UserDataMap},
};

use super::rounded::Shade;

pub struct Closing {
    pub id: Id,
    pub texture: GlesTexture,
    /// The part of the texture that was shown.
    pub src: Rectangle<f64, BufferCoords>,
    /// In pixels of the screen.
    pub at: Rectangle<i32, Physical>,
    pub transform: Transform,
    pub alpha: f32,
}

impl Element for Closing {
    fn id(&self) -> &Id {
        &self.id
    }

    fn current_commit(&self) -> CommitCounter {
        CommitCounter::default()
    }

    fn src(&self) -> Rectangle<f64, BufferCoords> {
        self.src
    }

    fn geometry(&self, _scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.at
    }

    fn transform(&self) -> Transform {
        self.transform
    }

    fn alpha(&self) -> f32 {
        self.alpha
    }

    fn kind(&self) -> Kind {
        Kind::Unspecified
    }
}

impl<R: Shade> RenderElement<R> for Closing {
    fn draw(
        &self,
        frame: &mut R::Frame<'_, '_>,
        src: Rectangle<f64, BufferCoords>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        _opaque_regions: &[Rectangle<i32, Physical>],
        _cache: Option<&UserDataMap>,
    ) -> Result<(), R::Error> {
        R::draw_texture(frame, &self.texture, src, dst, damage, self.transform, self.alpha)
    }
}
