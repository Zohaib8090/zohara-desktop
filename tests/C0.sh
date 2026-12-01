#!/usr/bin/env bash
# C0: Compositor skeleton with our own headless backend and test-only control interface.
# Check proves:
#   1. Headless start creates a Wayland socket inside XDG_RUNTIME_DIR and exits cleanly.
#   2. Refuses a display socket outside its temporary XDG_RUNTIME_DIR.
#   3. Test-only control interface is compiled out of release builds.
# Never touches the owner's real running desktop.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

# shellcheck source=tests/lib/guard.sh
source "$SCRIPT_DIR/lib/guard.sh"
zohara_guard_check

echo "[C0] Building compositor (debug with test-ctl)..."
cargo build --manifest-path "$ROOT/compositor/Cargo.toml" --features test-ctl

BIN="$ROOT/compositor/target/debug/zohara-compositor"
if [[ ! -x "$BIN" ]]; then
    echo "[C0] FAIL: compositor binary not found at $BIN" >&2
    exit 1
fi

echo "[C0] 1. Testing refusal of display socket outside XDG_RUNTIME_DIR..."
OUTSIDE_SOCK="/tmp/zohara-outside-c0-$$"
rm -f "$OUTSIDE_SOCK"
if "$BIN" --headless --socket "$OUTSIDE_SOCK" >/dev/null 2>&1; then
    echo "[C0] FAIL: compositor accepted socket path outside XDG_RUNTIME_DIR ($OUTSIDE_SOCK)" >&2
    rm -f "$OUTSIDE_SOCK"
    exit 1
fi
if [[ -S "$OUTSIDE_SOCK" ]]; then
    echo "[C0] FAIL: compositor created socket outside XDG_RUNTIME_DIR ($OUTSIDE_SOCK)" >&2
    rm -f "$OUTSIDE_SOCK"
    exit 1
fi

# Also refuse relative escape like ../escape
if "$BIN" --headless --socket "../escape-$$" >/dev/null 2>&1; then
    echo "[C0] FAIL: compositor accepted relative path escape socket" >&2
    exit 1
fi

echo "[C0] 2. Testing headless start and clean exit via test-only control socket..."
SOCK_NAME="zohara-c0-wayland-$$"
CTL_SOCK="$XDG_RUNTIME_DIR/zohara-c0-ctl-$$.sock"
"$BIN" --headless --socket "$SOCK_NAME" --test-ctl "$CTL_SOCK" >"$ZOHARA_TEST_ROOT/compositor.log" 2>&1 &
COMP_PID=$!

cleanup() {
    if kill -0 "$COMP_PID" 2>/dev/null; then
        kill "$COMP_PID" 2>/dev/null || true
        wait "$COMP_PID" 2>/dev/null || true
    fi
    zohara_cleanup
}
trap cleanup EXIT

for _ in $(seq 1 40); do
    if [[ -S "$XDG_RUNTIME_DIR/$SOCK_NAME" && -S "$CTL_SOCK" ]]; then
        break
    fi
    if ! kill -0 "$COMP_PID" 2>/dev/null; then
        echo "[C0] FAIL: compositor exited early" >&2
        cat "$ZOHARA_TEST_ROOT/compositor.log" >&2 || true
        exit 1
    fi
    sleep 0.1
done

if [[ ! -S "$XDG_RUNTIME_DIR/$SOCK_NAME" ]]; then
    echo "[C0] FAIL: Wayland socket $XDG_RUNTIME_DIR/$SOCK_NAME not created" >&2
    exit 1
fi

# Send 'quit' over the test-only control socket and expect clean exit (0).
env -u PYTHONHOME -u PYTHONPATH python3 - "$CTL_SOCK" <<'PY'
import socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.connect(sys.argv[1])
s.sendall(b"quit\n")
resp = s.recv(1024).decode()
assert resp.strip() == "ok", f"unexpected response: {resp!r}"
s.close()
PY

wait "$COMP_PID"
EXIT_CODE=$?
if [[ "$EXIT_CODE" -ne 0 ]]; then
    echo "[C0] FAIL: compositor exited with $EXIT_CODE instead of 0" >&2
    exit 1
fi

echo "[C0] 3. Testing that test-only control interface is compiled out of release..."
cargo build --manifest-path "$ROOT/compositor/Cargo.toml" --release
REL_BIN="$ROOT/compositor/target/release/zohara-compositor"
if "$REL_BIN" --headless --socket "zohara-c0-rel-$$" --test-ctl "$CTL_SOCK" >/dev/null 2>&1; then
    echo "[C0] FAIL: release binary accepted --test-ctl flag!" >&2
    exit 1
fi

echo "[C0] PASS"

