//! The one piece of unsafe code of the compositor: writing a captured picture into a program's shared memory.
//!
//! The program owns the memory and Smithay gives it to us as a raw pointer. Every size comes from the program, so each
//! row is checked against the length of the pool before it is written.

use smithay::{
    reexports::wayland_server::protocol::{wl_buffer::WlBuffer, wl_shm},
    wayland::shm::with_buffer_contents_mut,
};

/// Copies `picture` (rows of `width` 4-byte pixels, top row first, no gaps) into `buffer`.
/// Returns false, having possibly written nothing, when the buffer is not exactly that size and a plain 32-bit format.
pub fn write_picture(buffer: &WlBuffer, width: usize, height: usize, picture: &[u8]) -> bool {
    let Some(row) = width.checked_mul(4) else { return false };
    if row == 0 || row.checked_mul(height).is_none_or(|all| picture.len() < all) {
        return false;
    }
    with_buffer_contents_mut(buffer, |pool, pool_len, data| {
        let (Ok(offset), Ok(stride), Ok(w), Ok(h)) =
            (usize::try_from(data.offset), usize::try_from(data.stride), usize::try_from(data.width), usize::try_from(data.height))
        else {
            return false;
        };
        let plain = matches!(data.format, wl_shm::Format::Argb8888 | wl_shm::Format::Xrgb8888);
        if w != width || h != height || stride < row || !plain {
            return false;
        }
        // the whole picture must fit before anything is written
        let last_end = height
            .checked_sub(1)
            .and_then(|last| last.checked_mul(stride))
            .and_then(|at| at.checked_add(offset))
            .and_then(|at| at.checked_add(row));
        if last_end.is_none_or(|end| end > pool_len) {
            return false;
        }
        for y in 0..height {
            let source = &picture[y * row..(y + 1) * row];
            // SAFETY: `pool` is valid for `pool_len` bytes while this closure runs (Smithay holds the pool and guards
            // against the program shrinking the file). The row starts at offset + y * stride and ends at most at
            // `last_end`, which was checked to be inside the pool. `source` is `row` bytes of our own memory, so the
            // two cannot overlap.
            unsafe { std::ptr::copy_nonoverlapping(source.as_ptr(), pool.add(offset + y * stride), row) };
        }
        true
    })
    .unwrap_or(false)
}
