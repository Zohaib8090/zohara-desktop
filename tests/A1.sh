#!/usr/bin/env bash
# A1: KWin window list and actions via org_kde_plasma_window_management.
# Check proves: permission desktop file exists with X-KDE-Wayland-Interfaces;
#   two test windows are listed, activated, minimised, closed; KWin agrees.
# Never touches the owner's real running desktop.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

# shellcheck source=tests/lib/guard.sh
source "$SCRIPT_DIR/lib/guard.sh"
# shellcheck source=tests/lib/host.sh
source "$SCRIPT_DIR/lib/host.sh"

DESKTOP_FILE="$ROOT/packaging/org.zohara.Shell.desktop"
if [[ ! -f "$DESKTOP_FILE" ]]; then
    echo "[A1] FAIL: missing permission desktop file $DESKTOP_FILE" >&2
    exit 1
fi
if ! grep -q "X-KDE-Wayland-Interfaces=.*org_kde_plasma_window_management" "$DESKTOP_FILE"; then
    echo "[A1] FAIL: $DESKTOP_FILE missing X-KDE-Wayland-Interfaces=org_kde_plasma_window_management" >&2
    exit 1
fi

echo "[A1] Building GTK4 test window helper..."
cargo build --manifest-path "$SCRIPT_DIR/A1/Cargo.toml" >/dev/null
TEST_WIN_BIN="$SCRIPT_DIR/A1/target/debug/zohara-test-window"

echo "[A1] Starting private KWin host..."
host_start kwin

WINDOW_A_PID=""
WINDOW_B_PID=""

cleanup() {
    [[ -n "${WINDOW_A_PID:-}" ]] && kill "$WINDOW_A_PID" 2>/dev/null || true
    [[ -n "${WINDOW_B_PID:-}" ]] && kill "$WINDOW_B_PID" 2>/dev/null || true
    host_stop
    zohara_cleanup
}
trap cleanup EXIT

echo "[A1] Launching two GTK4 test windows..."
"$TEST_WIN_BIN" "ZoharaTestA1Alpha" 60 &
WINDOW_A_PID=$!
"$TEST_WIN_BIN" "ZoharaTestA1Beta" 60 &
WINDOW_B_PID=$!

# Give windows time to map on the private KWin.
sleep 2

echo "[A1] Running adapter-kwin integration test..."
cd "$ROOT"
cargo test \
    --package adapter-kwin \
    --test a1_window_list \
    -- --ignored --nocapture 2>&1

# Verify KWin actually closed Alpha (its process should exit).
for _ in $(seq 1 20); do
    if ! kill -0 "$WINDOW_A_PID" 2>/dev/null; then
        echo "[A1] Confirmed ZoharaTestA1Alpha process exited after KWin close."
        WINDOW_A_PID=""
        break
    fi
    sleep 0.1
done
if [[ -n "${WINDOW_A_PID:-}" ]]; then
    echo "[A1] FAIL: ZoharaTestA1Alpha process ($WINDOW_A_PID) still running after Close" >&2
    exit 1
fi

echo "[A1] PASS"
