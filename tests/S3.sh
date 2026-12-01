#!/usr/bin/env bash
# S3: Part registry and layout: clock, launcher-button, task-list (fake adapter),
#     spacer, tray-placeholder.
# Check proves:
# 1. The runner starts with preset A (clock + spacer + launcher-button).
#    It writes a parts-dump file listing the visible part types in order.
# 2. The runner receives SIGUSR1 and reloads preset B (launcher-button + spacer + clock).
#    The updated dump shows the new order — without a restart.
#
# The parts-dump is written by the runner to --parts-dump <path> on startup and on SIGUSR1.

set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

# shellcheck source=lib/guard.sh
source "$SCRIPT_DIR/lib/guard.sh"
# shellcheck source=lib/host.sh
source "$SCRIPT_DIR/lib/host.sh"

echo "[S3] Building zohara-surface-runner..."
cargo build --manifest-path "$REPO_ROOT/Cargo.toml" -p shell-surface --bin zohara-surface-runner

RUNNER_BIN="$REPO_ROOT/target/debug/zohara-surface-runner"
if [[ ! -x "$RUNNER_BIN" ]]; then
    echo "FAIL: zohara-surface-runner not built at $RUNNER_BIN" >&2; exit 1
fi

# --- Preset A: clock, spacer, launcher-button (left-to-right) ---
PRESET_A="$ZOHARA_TEST_ROOT/s3-preset-a.toml"
cat > "$PRESET_A" <<'EOF'
schema = 1

[meta]
id = "s3-a"
name = "S3 A"
author = "Zohara"
description = "S3 test preset A"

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
blur = false
radius = 10

[windows]
buttons = "right"
button_style = "fluent"
corner_radius = 8
open_animation = "scale"
minimize_animation = "glide"
tiling = "off"
gap = 4

[[bar]]
id = "main"
screen = "primary"
edge = "top"
size = 48
length = "fill"
align = "center"
floating = false
margin = 0
visibility = "always"

[[bar.part]]
type = "clock"
show_date = true
use_24h = true

[[bar.part]]
type = "spacer"
flex = true

[[bar.part]]
type = "launcher-button"

[launcher]
style = "grid"
width = 800
recommended = true
EOF

# --- Preset B: launcher-button, spacer, clock (reversed order) ---
PRESET_B="$ZOHARA_TEST_ROOT/s3-preset-b.toml"
cat > "$PRESET_B" <<'EOF'
schema = 1

[meta]
id = "s3-b"
name = "S3 B"
author = "Zohara"
description = "S3 test preset B"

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
blur = false
radius = 10

[windows]
buttons = "right"
button_style = "fluent"
corner_radius = 8
open_animation = "scale"
minimize_animation = "glide"
tiling = "off"
gap = 4

[[bar]]
id = "main"
screen = "primary"
edge = "top"
size = 48
length = "fill"
align = "center"
floating = false
margin = 0
visibility = "always"

[[bar.part]]
type = "launcher-button"

[[bar.part]]
type = "spacer"
flex = true

[[bar.part]]
type = "clock"
show_date = true
use_24h = true

[launcher]
style = "grid"
width = 800
recommended = true
EOF

DUMP_A="$ZOHARA_TEST_ROOT/parts-dump-a.txt"
DUMP_B="$ZOHARA_TEST_ROOT/parts-dump-b.txt"
RUNNER_LOG="$ZOHARA_TEST_ROOT/s3-runner.log"

RUNNER_PID=""
cleanup() {
    [[ -n "${RUNNER_PID:-}" ]] && kill "$RUNNER_PID" 2>/dev/null || true
    host_stop
    zohara_cleanup
}
trap cleanup EXIT

host_start kwin

echo "[S3] Starting surface runner with preset A..."
GTK_A11Y=none \
LD_PRELOAD=/usr/lib/libgtk4-layer-shell.so.0 \
WAYLAND_DISPLAY="$WAYLAND_DISPLAY" \
"$RUNNER_BIN" \
    "$PRESET_A" \
    --parts-dump "$DUMP_A" \
    --reload-preset "$PRESET_B" \
    --reload-dump "$DUMP_B" \
    >"$RUNNER_LOG" 2>&1 &
RUNNER_PID=$!

# Wait for initial dump (preset A)
echo "[S3] Waiting for initial parts dump..."
for _ in $(seq 1 50); do
    [[ -f "$DUMP_A" ]] && break
    sleep 0.1
done

if [[ ! -f "$DUMP_A" ]]; then
    echo "FAIL: parts-dump-a.txt not written within 5 s" >&2
    cat "$RUNNER_LOG" >&2 || true; exit 1
fi

PARTS_A="$(cat "$DUMP_A")"
echo "[S3] Preset A parts: $PARTS_A"

# Expect "clock spacer launcher-button" (space-separated type names, one per line)
if ! grep -q "^clock$" "$DUMP_A"; then
    echo "FAIL: preset A dump missing 'clock'" >&2; cat "$DUMP_A" >&2; exit 1
fi
if ! grep -q "^spacer$" "$DUMP_A"; then
    echo "FAIL: preset A dump missing 'spacer'" >&2; cat "$DUMP_A" >&2; exit 1
fi
if ! grep -q "^launcher-button$" "$DUMP_A"; then
    echo "FAIL: preset A dump missing 'launcher-button'" >&2; cat "$DUMP_A" >&2; exit 1
fi

# Check ORDER: clock before spacer before launcher-button
CLOCK_LINE=$(grep -n "^clock$" "$DUMP_A" | head -1 | cut -d: -f1)
SPACER_LINE=$(grep -n "^spacer$" "$DUMP_A" | head -1 | cut -d: -f1)
LAUNCH_LINE=$(grep -n "^launcher-button$" "$DUMP_A" | head -1 | cut -d: -f1)
if [[ "$CLOCK_LINE" -ge "$SPACER_LINE" ]] || [[ "$SPACER_LINE" -ge "$LAUNCH_LINE" ]]; then
    echo "FAIL: preset A parts not in expected order (clock < spacer < launcher-button)" >&2
    cat "$DUMP_A" >&2; exit 1
fi
echo "[S3] OK: Preset A part order verified"

# Send SIGUSR1 to trigger reload with preset B
echo "[S3] Sending SIGUSR1 to reload preset B..."
kill -USR1 "$RUNNER_PID"

# Wait for reload dump (preset B)
echo "[S3] Waiting for reload dump..."
for _ in $(seq 1 50); do
    [[ -f "$DUMP_B" ]] && break
    sleep 0.1
done

if [[ ! -f "$DUMP_B" ]]; then
    echo "FAIL: parts-dump-b.txt not written within 5 s after SIGUSR1" >&2
    cat "$RUNNER_LOG" >&2 || true; exit 1
fi

PARTS_B="$(cat "$DUMP_B")"
echo "[S3] Preset B parts: $PARTS_B"

# Check ORDER: launcher-button before spacer before clock
if ! grep -q "^launcher-button$" "$DUMP_B"; then
    echo "FAIL: preset B dump missing 'launcher-button'" >&2; cat "$DUMP_B" >&2; exit 1
fi
LB_LINE=$(grep -n "^launcher-button$" "$DUMP_B" | head -1 | cut -d: -f1)
SP_LINE=$(grep -n "^spacer$" "$DUMP_B" | head -1 | cut -d: -f1)
CK_LINE=$(grep -n "^clock$" "$DUMP_B" | head -1 | cut -d: -f1)
if [[ "$LB_LINE" -ge "$SP_LINE" ]] || [[ "$SP_LINE" -ge "$CK_LINE" ]]; then
    echo "FAIL: preset B parts not in expected order (launcher-button < spacer < clock)" >&2
    cat "$DUMP_B" >&2; exit 1
fi
echo "[S3] OK: Preset B part order verified (reload without restart)"

kill "$RUNNER_PID" 2>/dev/null || true
wait "$RUNNER_PID" 2>/dev/null || true

echo "PASS: S3 part registry, layout, and live reload verified"
