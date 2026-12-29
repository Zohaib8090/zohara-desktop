//! Helpers for the compositor's GPU tests. `software_renderer` gives a renderer that needs no graphics card.
//! `copy_image` copies one OpenGL texture into another with `glCopyImageSubData`, on the graphics card's own side, so that a picture can go from one card's memory into a buffer another card made without
//! passing through the processor's memory. Used only by tests; see `../UNSAFE.md`.

use smithay::backend::{
    egl::{EGLContext, EGLDevice, EGLDisplay},
    renderer::gles::{
        GlesRenderer,
        ffi::{self, Gles2},
    },
};

/// The OpenGL targets a texture can have here.
pub const TEXTURE_2D: u32 = ffi::TEXTURE_2D;
pub const TEXTURE_EXTERNAL: u32 = ffi::TEXTURE_EXTERNAL_OES;

/// Copies the first `width` x `height` pixels of `src` into `dst` (level 0, whole picture) and waits until the card
/// has finished. `Err` holds the first OpenGL error code (`GL_INVALID_ENUM` is 0x500, `GL_INVALID_OPERATION` 0x502,
/// `GL_INVALID_VALUE` 0x501) or, for an error that is not a code, 0.
///
/// Both names must be textures of the context that is current, and `width` and `height` must not be larger than
/// either texture: the caller (a test) gets them from textures it has just made.
pub fn copy_image(
    gl: &Gles2,
    src: (u32, u32),
    dst: (u32, u32),
    width: i32,
    height: i32,
) -> Result<(), u32> {
    // SAFETY: the function pointers in `gl` were loaded for the current context. The names come from live textures of
    // this context, the copy touches only level 0 inside `width` x `height`, which the caller keeps inside both
    // textures, and no pointer is passed in or out.
    unsafe {
        // forget errors an earlier call left behind
        while gl.GetError() != ffi::NO_ERROR {}
        gl.CopyImageSubData(
            src.0, src.1, 0, 0, 0, 0, dst.0, dst.1, 0, 0, 0, 0, width, height, 1,
        );
        let error = gl.GetError();
        gl.Finish();
        if error == ffi::NO_ERROR {
            Ok(())
        } else {
            Err(error)
        }
    }
}

/// A renderer that draws in software (Mesa's llvmpipe), without a graphics card, a seat or a screen: for tests of what
/// a shader draws. `Err` says what is missing.
pub fn software_renderer() -> Result<GlesRenderer, String> {
    let device = EGLDevice::enumerate()
        .map_err(|e| format!("no list of devices: {e}"))?
        .find(EGLDevice::is_software)
        .ok_or("no software device")?;
    // SAFETY: the device comes from EGL's own list, which is what this call needs a valid native display for.
    let display = unsafe { EGLDisplay::new(device) }.map_err(|e| format!("no display: {e}"))?;
    let context = EGLContext::new(&display).map_err(|e| format!("no context: {e}"))?;
    // SAFETY: the context was made on this line's thread a moment ago and is given away here: no other thread has it.
    unsafe { GlesRenderer::new(context) }.map_err(|e| format!("no renderer: {e}"))
}
