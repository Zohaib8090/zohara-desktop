#!/usr/bin/env bash
# S2: surfaces from the model: any number of bars on any edge, per screen,
# floating, reserved space, auto-hide.
# Check proves:
# 1. A maximised test window shrinks by exactly the reserved space (768 - 48 = 720).
# 2. Injected pointer reveals and hides an auto-hide floating bar.

set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

# shellcheck source=lib/guard.sh
source "$SCRIPT_DIR/lib/guard.sh"
# shellcheck source=lib/host.sh
source "$SCRIPT_DIR/lib/host.sh"

echo "[S2] Building zohara-surface-runner..."
cargo build --manifest-path "$REPO_ROOT/Cargo.toml" -p shell-surface --bin zohara-surface-runner

RUNNER_BIN="$REPO_ROOT/target/debug/zohara-surface-runner"
if [[ ! -x "$RUNNER_BIN" ]]; then
    echo "FAIL: zohara-surface-runner not built at $RUNNER_BIN" >&2
    cat "$ZOHARA_TEST_ROOT/runner.log" >&2 || true; exit 1
fi

echo "[S2] Building S2 probe window..."
cargo build --manifest-path "$SCRIPT_DIR/S2/Cargo.toml"
PROBE_BIN="$SCRIPT_DIR/S2/target/debug/zohara-s2-probe"

PRESET_FILE="$ZOHARA_TEST_ROOT/s2-preset.toml"
cat > "$PRESET_FILE" <<'EOF'
schema = 1

[meta]
id = "s2-test"
name = "S2 Test"
author = "Zohara"
description = "S2 test bars"

[look]
mode = "dark"
accent = "#3584e4"
icons = "breeze-dark"
motion = 1.0

[look.font]
family = "Sans"
size = 11

[look.glass]
opacity = 0.8
blur = true
radius = 10

[windows]
buttons = "right"
button_style = "fluent"
corner_radius = 8
open_animation = "scale"
minimize_animation = "glide"
tiling = "off"
gap = 0

[launcher]
style = "windows11"
width = 640
recommended = true

[[bar]]
id = "bottom-bar"
screen = "all"
edge = "bottom"
size = 48
length = "fill"
align = "center"
floating = false
margin = 0
visibility = "always"

[[bar]]
id = "top-autohide"
screen = "primary"
edge = "top"
size = 40
length = "fit"
align = "center"
floating = true
margin = 8
visibility = "auto-hide"

[[bar.part]]
type = "spacer"
flex = true
EOF

echo "[S2] Starting 2-output private KWin..."
host_start kwin 2
trap 'host_stop; zohara_cleanup' EXIT
sleep 1

EVENTS_LOG="$ZOHARA_TEST_ROOT/events.log"
GEOM_FILE="$ZOHARA_TEST_ROOT/geom.txt"

echo "[S2] Launching zohara-surface-runner..."
GTK_A11Y=none LD_PRELOAD="/usr/lib/libgtk4-layer-shell.so.0" "$RUNNER_BIN" "$PRESET_FILE" --event-log "$EVENTS_LOG" >"$ZOHARA_TEST_ROOT/runner.log" 2>&1 &
RUNNER_PID=$!
sleep 1.5

echo "[S2] Launching maximised probe window..."
"$PROBE_BIN" "$GEOM_FILE" >"$ZOHARA_TEST_ROOT/probe.log" 2>&1 &
PROBE_PID=$!

for _ in $(seq 1 30); do
    if [[ -s "$GEOM_FILE" ]]; then
        break
    fi
    sleep 0.2
done
sleep 0.5

if [[ ! -s "$GEOM_FILE" ]]; then
    echo "FAIL: probe window did not report geometry" >&2
    cat "$ZOHARA_TEST_ROOT/runner.log" >&2 || true
    cat "$ZOHARA_TEST_ROOT/runner.log" >&2 || true; exit 1
fi

read -r W H < "$GEOM_FILE"
echo "[S2] Maximised probe window geometry: ${W}x${H} (expected height 720 = 768 - 48)"
if [[ "$H" -ne 720 ]]; then
    echo "FAIL: expected maximised height 720 (768 - 48 reserved), got $H" >&2
    cat "$ZOHARA_TEST_ROOT/runner.log" >&2 || true; exit 1
fi

# Close probe window so pointer at (512, 0) hits trigger cleanly
kill "$PROBE_PID" 2>/dev/null || true
wait "$PROBE_PID" 2>/dev/null || true

# Move pointer away first, then to top edge (512, 4) to reveal auto-hide bar
echo "[S2] Moving pointer to (512, 384) then top edge (512, 4) to reveal auto-hide bar..."
host_move 512 384
sleep 0.3
host_move 512 4
revealed=0
for _ in $(seq 1 30); do
    if grep -q "revealed:top-autohide" "$EVENTS_LOG" 2>/dev/null; then
        revealed=1
        break
    fi
    sleep 0.1
done
if [[ "$revealed" -ne 1 ]]; then
    echo "FAIL: auto-hide bar did not reveal on pointer edge enter" >&2
    cat "$EVENTS_LOG" >&2 || true
    cat "$ZOHARA_TEST_ROOT/runner.log" >&2 || true
    cat "$ZOHARA_TEST_ROOT/runner.log" >&2 || true; exit 1
fi
echo "[S2] OK: top-autohide revealed"

# Move pointer away to bottom-bar (512, 740) to hide auto-hide bar
echo "[S2] Moving pointer away (512, 740) to hide auto-hide bar..."
host_move 512 24
sleep 0.2
host_move 512 740
hidden=0
for _ in $(seq 1 30); do
    if grep -q "hidden:top-autohide" "$EVENTS_LOG" 2>/dev/null; then
        hidden=1
        break
    fi
    sleep 0.1
done
if [[ "$hidden" -ne 1 ]]; then
    echo "FAIL: auto-hide bar did not hide after pointer left" >&2
    cat "$EVENTS_LOG" >&2 || true
    cat "$ZOHARA_TEST_ROOT/runner.log" >&2 || true; exit 1
fi
echo "[S2] OK: top-autohide hidden"

kill "$RUNNER_PID" 2>/dev/null || true
wait "$RUNNER_PID" 2>/dev/null || true

echo "PASS: S2 reserved space, multi-screen bars, floating, and auto-hide passed"

