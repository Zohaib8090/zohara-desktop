#!/usr/bin/env bash
# S1: layer-shell bar prototype with blur behind it on private KWin.
# Check: contrast of checkerboard visible behind the bar drops INSIDE the bar region
# and is unchanged OUTSIDE it.
#
# Sources tests/lib/guard.sh (temporary HOME/XDG/D-Bus) and tests/lib/host.sh.

set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

# shellcheck source=lib/guard.sh
source "$SCRIPT_DIR/lib/guard.sh"
# shellcheck source=lib/host.sh
source "$SCRIPT_DIR/lib/host.sh"

# ── build ──────────────────────────────────────────────────────────────────────
echo "[S1] Building shell-surface bar prototype..."
cargo build --manifest-path "$REPO_ROOT/Cargo.toml" -p shell-surface --bin zohara-bar-prototype

BAR_BIN="$REPO_ROOT/target/debug/zohara-bar-prototype"
if [[ ! -x "$BAR_BIN" ]]; then
    echo "FAIL: bar binary not built at $BAR_BIN" >&2
    exit 1
fi

echo "[S1] Building S1 test tools (checkerboard & pixel check)..."
cargo build --manifest-path "$SCRIPT_DIR/S1/Cargo.toml"

BG_BIN="$SCRIPT_DIR/S1/target/debug/zohara-s1-bg"
CHECK_BIN="$SCRIPT_DIR/S1/target/debug/zohara-s1-check"

# ── start private KWin with blur effect ───────────────────────────────────────
echo "[S1] Starting private KWin..."
host_start kwin 1
trap 'host_stop; zohara_cleanup' EXIT

sleep 1
qdbus6 org.kde.KWin /Effects org.kde.kwin.Effects.loadEffect blur 2>/dev/null || true

# ── launch background window and bar ─────────────────────────────────────────
echo "[S1] Launching checkerboard background window..."
"$BG_BIN" >"$ZOHARA_TEST_ROOT/bg.log" 2>&1 &
BG_PID=$!

sleep 1.5

echo "[S1] Launching layer-shell bar..."
GTK_A11Y=none LD_PRELOAD=/usr/lib/libgtk4-layer-shell.so.0 \
    "$BAR_BIN" >"$ZOHARA_TEST_ROOT/bar.log" 2>&1 &
BAR_PID=$!

sleep 2.0

# ── take screenshot ───────────────────────────────────────────────────────────
SHOT="$ZOHARA_TEST_ROOT/s1.png"
echo "[S1] Taking screenshot..."
host_screenshot "$SHOT"

# ── analyse contrast ──────────────────────────────────────────────────────────
echo "[S1] Analysing blur contrast..."
"$CHECK_BIN" "$SHOT"
RESULT=$?

kill "$BAR_PID" 2>/dev/null || true
kill "$BG_PID"  2>/dev/null || true
wait "$BAR_PID" 2>/dev/null || true
wait "$BG_PID"  2>/dev/null || true

exit "$RESULT"
