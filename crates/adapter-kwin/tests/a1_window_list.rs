//! A1 integration test: KWin window list and actions via org_kde_plasma_window_management.
//!
//! Expects WAYLAND_DISPLAY to point at a private KWin with two test windows
//! already open ("ZoharaTestA1Alpha" and "ZoharaTestA1Beta").
//! Must be run from tests/A1.sh, never against the owner's real desktop.

use std::time::{Duration, Instant};

use adapter_kwin::KWinAdapter;
use shell_adapter::CompositorAdapter;
use shell_model::{WindowAction, WindowId, WindowInfo};

fn wait_until<F>(timeout: Duration, desc: &str, mut pred: F) -> WindowInfo
where
    F: FnMut() -> Option<WindowInfo>,
{
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(w) = pred() {
            return w;
        }
        if Instant::now() >= deadline {
            panic!("timeout waiting for: {desc}");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn find_by_title<'a>(windows: &'a [WindowInfo], needle: &str) -> Option<&'a WindowInfo> {
    windows.iter().find(|w| w.title.contains(needle))
}

#[test]
#[ignore = "requires private KWin host; run via tests/A1.sh"]
fn a1_window_list() {
    let display =
        std::env::var("WAYLAND_DISPLAY").expect("WAYLAND_DISPLAY not set; run from tests/A1.sh");
    println!("[a1] WAYLAND_DISPLAY={display}");

    let adapter =
        KWinAdapter::connect().unwrap_or_else(|e| panic!("KWinAdapter::connect failed: {e}"));

    println!("[a1] capabilities: {:?}", adapter.capabilities());
    assert!(
        adapter.capabilities().window_list,
        "window_list must be true"
    );
    assert!(
        adapter.capabilities().window_minimize,
        "window_minimize must be true"
    );
    assert!(
        adapter.capabilities().window_close,
        "window_close must be true"
    );

    // 1. Wait for both test windows to appear.
    let alpha = wait_until(Duration::from_secs(10), "ZoharaTestA1Alpha listed", || {
        let snap = adapter.snapshot();
        find_by_title(&snap.windows, "ZoharaTestA1Alpha").cloned()
    });
    let beta = wait_until(Duration::from_secs(10), "ZoharaTestA1Beta listed", || {
        let snap = adapter.snapshot();
        find_by_title(&snap.windows, "ZoharaTestA1Beta").cloned()
    });
    println!("[a1] listed alpha={:?} beta={:?}", alpha.id, beta.id);

    // 2. Activate Alpha, then Beta, verifying KWin reports the active state back.
    adapter
        .window(&alpha.id, WindowAction::Activate)
        .expect("activate alpha");
    wait_until(Duration::from_secs(5), "Alpha active", || {
        let snap = adapter.snapshot();
        find_by_title(&snap.windows, "ZoharaTestA1Alpha")
            .filter(|w| w.active)
            .cloned()
    });
    println!("[a1] alpha activated");

    adapter
        .window(&beta.id, WindowAction::Activate)
        .expect("activate beta");
    wait_until(Duration::from_secs(5), "Beta active", || {
        let snap = adapter.snapshot();
        find_by_title(&snap.windows, "ZoharaTestA1Beta")
            .filter(|w| w.active)
            .cloned()
    });
    println!("[a1] beta activated");

    // 3. Minimize Alpha and verify minimized state.
    adapter
        .window(&alpha.id, WindowAction::Minimize(true))
        .expect("minimize alpha");
    wait_until(Duration::from_secs(5), "Alpha minimized", || {
        let snap = adapter.snapshot();
        find_by_title(&snap.windows, "ZoharaTestA1Alpha")
            .filter(|w| w.minimized)
            .cloned()
    });
    println!("[a1] alpha minimized");

    // 4. Close Alpha and verify it unmaps from the snapshot.
    let alpha_id: WindowId = alpha.id.clone();
    adapter
        .window(&alpha_id, WindowAction::Close)
        .expect("close alpha");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let snap = adapter.snapshot();
        if snap.windows.iter().all(|w| w.id != alpha_id) {
            println!("[a1] alpha closed and unmapped");
            break;
        }
        if Instant::now() >= deadline {
            panic!("timeout waiting for Alpha to unmap after Close");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
