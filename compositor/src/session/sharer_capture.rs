//! The picture protocol (`ext-image-copy-capture`) as the screen sharing program alone is spoken to. Everything else that
//! takes pictures (screenshots, thumbnails) uses Smithay's own (`capture.rs`).
//!
//! It is here because of that program. `xdg-desktop-portal-wlr` 0.8.4 starts a capture from two places as a stream begins
//! and does not look whether one is on its way: now and then it asks for a new picture (`create_frame`) while the one
//! before is neither answered nor destroyed. The protocol calls that an error, Smithay ends the connection for it, and
//! with it every share: about one share in five failed like this on a slow machine. Here the older request is forgotten
//! instead. It is never answered: the program no longer looks for it, and a "failed" for it would end its stream.
//!
//! The same reason rules what is said when a request is let go of: nothing. `failed` is sent only where `share.rs` asks.

use std::{sync::Mutex, time::Duration};

use smithay::{
    reexports::{
        wayland_protocols::ext::image_copy_capture::v1::server::{
            ext_image_copy_capture_cursor_session_v1::{self as cursor, ExtImageCopyCaptureCursorSessionV1},
            ext_image_copy_capture_frame_v1::{self as frame, ExtImageCopyCaptureFrameV1, FailureReason},
            ext_image_copy_capture_manager_v1::{self as manager, ExtImageCopyCaptureManagerV1},
            ext_image_copy_capture_session_v1::{self as session, ExtImageCopyCaptureSessionV1},
        },
        wayland_server::{
            Client, DataInit, DisplayHandle, New, Resource, WEnum,
            backend::ClientId,
            protocol::{wl_buffer::WlBuffer, wl_output},
        },
    },
    utils::{Buffer as BufferCoords, Rectangle, Size, Transform},
    wayland::{
        Dispatch2, GlobalDispatch2,
        image_capture_source::ImageCaptureSource,
        image_copy_capture::{BufferConstraints, ImageCopyCaptureHandler},
    },
};

use crate::state::{ClientState, State};

/// The global the sharing program binds. No other program sees it.
pub fn advertise(dh: &DisplayHandle) {
    dh.create_global::<State, ExtImageCopyCaptureManagerV1, _>(1, ManagerGlobal);
}

pub fn is_sharer(client: &Client) -> bool {
    client.get_data::<ClientState>().is_some_and(|c| c.sharer)
}

/// What a share sends its pictures to. Letting go of it tells the program the share is over.
pub struct Session {
    pub object: ExtImageCopyCaptureSessionV1,
    pub source: ImageCaptureSource,
    pub paint_cursor: bool,
}

impl Session {
    pub fn update_constraints(&self, constraints: &BufferConstraints) {
        send_constraints(&self.object, constraints);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.object.is_alive() {
            self.object.stopped();
        }
    }
}

fn send_constraints(object: &ExtImageCopyCaptureSessionV1, constraints: &BufferConstraints) {
    object.buffer_size(constraints.size.w as u32, constraints.size.h as u32);
    for format in &constraints.shm {
        object.shm_format(*format);
    }
    object.done();
}

/// A picture the program asked for, with the buffer it wants it in.
pub struct Frame {
    object: ExtImageCopyCaptureFrameV1,
    buffer: WlBuffer,
}

impl Frame {
    pub fn buffer(&self) -> WlBuffer {
        self.buffer.clone()
    }

    pub fn is(&self, object: &ExtImageCopyCaptureFrameV1) -> bool {
        self.object == *object
    }

    /// The picture is in the buffer. `damage`: what changed since the last one (nothing named: all of it).
    pub fn success(self, size: Size<i32, BufferCoords>, transform: Transform, damage: Vec<Rectangle<i32, BufferCoords>>, at: Duration) {
        self.object.transform(wl_output::Transform::from(transform));
        let damage = if damage.is_empty() { vec![Rectangle::from_size(size)] } else { damage };
        for part in damage {
            self.object.damage(part.loc.x, part.loc.y, part.size.w, part.size.h);
        }
        let seconds = at.as_secs();
        self.object.presentation_time((seconds >> 32) as u32, seconds as u32, at.subsec_nanos());
        self.object.ready();
    }

    pub fn fail(self, reason: FailureReason) {
        self.object.failed(reason);
    }
}

struct ManagerGlobal;
struct ManagerData;

struct SessionData {
    source: Option<ImageCaptureSource>,
}

struct FrameData {
    session: ExtImageCopyCaptureSessionV1,
    state: Mutex<Asked>,
}

#[derive(Default)]
struct Asked {
    buffer: Option<WlBuffer>,
    captured: bool,
}

impl GlobalDispatch2<ExtImageCopyCaptureManagerV1, State> for ManagerGlobal {
    fn bind(&self, _state: &mut State, _dh: &DisplayHandle, _client: &Client, resource: New<ExtImageCopyCaptureManagerV1>, data_init: &mut DataInit<'_, State>) {
        data_init.init(resource, ManagerData);
    }

    fn can_view(&self, client: &Client) -> bool {
        is_sharer(client)
    }
}

impl Dispatch2<ExtImageCopyCaptureManagerV1, State> for ManagerData {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        _resource: &ExtImageCopyCaptureManagerV1,
        request: manager::Request,
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        match request {
            manager::Request::CreateSession { session, source, options } => {
                let source = ImageCaptureSource::from_resource(&source);
                let object = data_init.init(session, SessionData { source: source.clone() });
                let paint_cursor = matches!(options, WEnum::Value(o) if o.contains(manager::Options::PaintCursors));
                let found = source.and_then(|s| ImageCopyCaptureHandler::capture_constraints(state, &s).map(|c| (s, c)));
                let Some((source, constraints)) = found else {
                    object.stopped();
                    return;
                };
                send_constraints(&object, &constraints);
                // one that is not taken is let go of, which says `stopped`
                state.begin_share(Session { object, source, paint_cursor }, constraints.size);
            }
            // the pointer's own pictures are not offered: the object is there and says nothing
            manager::Request::CreatePointerCursorSession { session, .. } => {
                data_init.init(session, CursorData);
            }
            _ => {}
        }
    }
}

impl Dispatch2<ExtImageCopyCaptureSessionV1, State> for SessionData {
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        resource: &ExtImageCopyCaptureSessionV1,
        request: session::Request,
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        // a second request while one is on its way is not an error here (see the top of the file)
        if let session::Request::CreateFrame { frame } = request {
            data_init.init(frame, FrameData { session: resource.clone(), state: Mutex::default() });
        }
    }

    fn destroyed(&self, state: &mut State, _client: ClientId, resource: &ExtImageCopyCaptureSessionV1) {
        if self.source.is_some() {
            state.end_share(resource);
        }
    }
}

impl Dispatch2<ExtImageCopyCaptureFrameV1, State> for FrameData {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        resource: &ExtImageCopyCaptureFrameV1,
        request: frame::Request,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        let Ok(mut asked) = self.state.lock() else { return };
        match request {
            frame::Request::AttachBuffer { buffer } if !asked.captured => asked.buffer = Some(buffer),
            frame::Request::DamageBuffer { x, y, width, height } if x < 0 || y < 0 || width <= 0 || height <= 0 => {
                resource.post_error(frame::Error::InvalidBufferDamage, "damage outside the buffer");
            }
            frame::Request::Capture => {
                if std::mem::replace(&mut asked.captured, true) {
                    return resource.post_error(frame::Error::AlreadyCaptured, "captured twice");
                }
                let Some(buffer) = asked.buffer.clone() else {
                    return resource.post_error(frame::Error::NoBuffer, "no buffer attached");
                };
                drop(asked);
                state.share_frame(&self.session, Frame { object: resource.clone(), buffer });
            }
            _ => {}
        }
    }

    fn destroyed(&self, state: &mut State, _client: ClientId, resource: &ExtImageCopyCaptureFrameV1) {
        state.forget_share_frame(resource);
    }
}

struct CursorData;

impl Dispatch2<ExtImageCopyCaptureCursorSessionV1, State> for CursorData {
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        _resource: &ExtImageCopyCaptureCursorSessionV1,
        request: cursor::Request,
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        if let cursor::Request::GetCaptureSession { session } = request {
            data_init.init(session, SessionData { source: None }).stopped();
        }
    }
}
