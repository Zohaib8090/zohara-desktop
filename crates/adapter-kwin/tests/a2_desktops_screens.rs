//! A2 integration test: virtual desktops and screens on private KWin.
//!
//! Expects WAYLAND_DISPLAY to point at a private KWin started with 2 virtual outputs.
//! Must be run from tests/A2.sh, never against the owner's real desktop.

use std::process::Command;
use std::time::{Duration, Instant};

use adapter_kwin::KWinAdapter;
use shell_adapter::CompositorAdapter;
use shell_model::{Event, Snapshot, WorkspaceAction};

fn wait_snapshot<F>(adapter: &KWinAdapter, timeout: Duration, desc: &str, mut pred: F) -> Snapshot
where
    F: FnMut(&Snapshot) -> bool,
{
    let deadline = Instant::now() + timeout;
    loop {
        let snap = adapter.snapshot();
        if pred(&snap) {
            return snap;
        }
        if Instant::now() >= deadline {
            panic!(
                "timeout waiting for {desc}; last snapshot outputs={:?} workspaces={:?}",
                snap.outputs, snap.workspaces
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
#[ignore = "requires private KWin host; run via tests/A2.sh"]
fn a2_desktops_screens() {
    let display =
        std::env::var("WAYLAND_DISPLAY").expect("WAYLAND_DISPLAY not set; run from tests/A2.sh");
    println!("[a2] WAYLAND_DISPLAY={display}");

    let adapter =
        KWinAdapter::connect().unwrap_or_else(|e| panic!("KWinAdapter::connect failed: {e}"));
    assert!(adapter.capabilities().workspaces, "workspaces must be true");

    let rx = adapter.subscribe();

    // 1. Verify 2 virtual outputs and at least 1 virtual desktop initially.
    let snap = wait_snapshot(
        &adapter,
        Duration::from_secs(5),
        "2 outputs & >=1 desktop",
        |s| s.outputs.len() == 2 && !s.workspaces.is_empty(),
    );
    println!(
        "[a2] initial outputs={} workspaces={}",
        snap.outputs.len(),
        snap.workspaces.len()
    );
    let initial_ws_count = snap.workspaces.len();

    // 2. Add a virtual desktop.
    adapter
        .workspace(WorkspaceAction::Add {
            name: "ZoharaDesk2".to_owned(),
        })
        .expect("add virtual desktop");

    let snap = wait_snapshot(&adapter, Duration::from_secs(5), "ZoharaDesk2 added", |s| {
        s.workspaces.len() == initial_ws_count + 1
            && s.workspaces.iter().any(|w| w.name == "ZoharaDesk2")
    });
    let added_ws = snap
        .workspaces
        .iter()
        .find(|w| w.name == "ZoharaDesk2")
        .expect("ZoharaDesk2 present")
        .clone();
    println!("[a2] added desktop {:?}", added_ws.id);

    // 3. Switch to the new virtual desktop.
    adapter
        .workspace(WorkspaceAction::Activate(added_ws.id.clone()))
        .expect("activate ZoharaDesk2");

    wait_snapshot(
        &adapter,
        Duration::from_secs(5),
        "ZoharaDesk2 active",
        |s| s.workspaces.iter().any(|w| w.id == added_ws.id && w.active),
    );
    println!("[a2] activated desktop {:?}", added_ws.id);

    // 4. Remove the added virtual desktop.
    adapter
        .workspace(WorkspaceAction::Remove(added_ws.id.clone()))
        .expect("remove ZoharaDesk2");

    wait_snapshot(
        &adapter,
        Duration::from_secs(5),
        "ZoharaDesk2 removed",
        |s| {
            s.workspaces.len() == initial_ws_count
                && s.workspaces.iter().all(|w| w.id != added_ws.id)
        },
    );
    println!("[a2] removed desktop {:?}", added_ws.id);

    // 5. Unplug one virtual screen (Virtual-1) via kscreen-doctor and verify model follows.
    let out = Command::new("kscreen-doctor")
        .arg("output.Virtual-1.disable")
        .output()
        .expect("run kscreen-doctor");
    assert!(
        out.status.success(),
        "kscreen-doctor failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let snap = wait_snapshot(
        &adapter,
        Duration::from_secs(5),
        "1 output remaining",
        |s| s.outputs.len() == 1,
    );
    println!("[a2] after unplug, outputs={:?}", snap.outputs);

    // Also confirm OutputRemoved event was delivered to subscriber.
    let mut saw_output_removed = false;
    while let Ok(evt) = rx.try_recv() {
        if matches!(evt, Event::OutputRemoved { .. }) {
            saw_output_removed = true;
            break;
        }
    }
    assert!(
        saw_output_removed,
        "expected Event::OutputRemoved after unplugging Virtual-1"
    );
    println!("[a2] saw OutputRemoved event");
}
