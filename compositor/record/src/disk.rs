//! How much room is left where a file goes.

use std::path::Path;

pub const MIB: u64 = 1024 * 1024;

/// Bytes free for this program where `path` is (or its folder, when it is not there yet).
pub fn free(path: &Path) -> Option<u64> {
    let found = rustix::fs::statvfs(path).or_else(|_| rustix::fs::statvfs(path.parent().unwrap_or(path))).ok()?;
    Some(found.f_bavail.saturating_mul(found.f_frsize))
}

/// Whether `free` bytes are fewer than `min_mib`. Unknown room is not called low: the write itself will say.
pub fn low(free: Option<u64>, min_mib: u64) -> bool {
    free.is_some_and(|free| free < min_mib.saturating_mul(MIB))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_is_low_under_the_limit_only() {
        assert!(low(Some(499 * MIB), 500));
        assert!(!low(Some(500 * MIB), 500));
        assert!(!low(None, 500));
        assert!(free(Path::new("/")).is_some());
        assert!(free(Path::new("/tmp/zohara-not-there.mp4")).is_some(), "the folder is asked");
    }
}
