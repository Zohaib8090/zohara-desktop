#!/usr/bin/env bash
# A2: Virtual desktops and screens via org_kde_plasma_virtual_desktop_management and wl_output.
# Check proves: switch, add, remove virtual desktops; unplug a virtual screen; model follows.
# Never touches the owner's real running desktop.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

# shellcheck source=tests/lib/guard.sh
source "$SCRIPT_DIR/lib/guard.sh"
# shellcheck source=tests/lib/host.sh
source "$SCRIPT_DIR/lib/host.sh"

echo "[A2] Starting private KWin host with 2 virtual outputs..."
host_start kwin 2

cleanup() {
    host_stop
    zohara_cleanup
}
trap cleanup EXIT

echo "[A2] Running adapter-kwin A2 integration test..."
cd "$ROOT"
cargo test \
    --package adapter-kwin \
    --test a2_desktops_screens \
    -- --ignored --nocapture 2>&1

echo "[A2] PASS"
