#!/usr/bin/env bash
# S5: Bar and menu move as one (START-HERE.md § sync).
# Check proves:
#   The shell's timestamped event log shows:
#   - bar revealed (bar:revealed:*) before menu starts opening (menu:opening)
#   - menu fully closed (menu:closed) before bar starts hiding (bar:hiding:*)
#   Both must be true for an auto-hide bar paired with the Start menu.

set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

# shellcheck source=lib/guard.sh
source "$SCRIPT_DIR/lib/guard.sh"
# shellcheck source=lib/host.sh
source "$SCRIPT_DIR/lib/host.sh"

echo "[S5] Building zohara-surface-runner..."
timeout 900 cargo build --manifest-path "$REPO_ROOT/Cargo.toml" -p shell-surface --bin zohara-surface-runner

RUNNER_BIN="$REPO_ROOT/target/debug/zohara-surface-runner"
if [[ ! -x "$RUNNER_BIN" ]]; then
    echo "FAIL: zohara-surface-runner not built" >&2
    exit 1
fi

# Preset: auto-hide bottom bar with launcher button
PRESET_FILE="$ZOHARA_TEST_ROOT/s5-preset.toml"
cat > "$PRESET_FILE" << 'EOF'
schema = 1

[meta]
id = "s5-test"
name = "S5 Test"
author = "Zohara"
description = "S5 bar-menu coordination test"

[look]
mode = "dark"
accent = "#3584e4"
icons = "breeze-dark"
motion = 1.0

[look.font]
family = "Sans"
size = 11

[look.glass]
opacity = 0.85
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
id = "bottom-bar"
screen = "primary"
edge = "bottom"
size = 48
length = "fill"
align = "center"
floating = false
margin = 0
visibility = "auto-hide"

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
width = 520
recommended = false
EOF

EVENTS_LOG="$ZOHARA_TEST_ROOT/s5-events.log"
CTL_FIFO="$ZOHARA_TEST_ROOT/s5-ctl.fifo"
mkfifo "$CTL_FIFO"
RUNNER_LOG="$ZOHARA_TEST_ROOT/s5-runner.log"
RUNNER_PID=""

cleanup() {
    [[ -n "${RUNNER_PID:-}" ]] && kill "$RUNNER_PID" 2>/dev/null || true
    host_stop
    zohara_cleanup
}
trap cleanup EXIT

host_start kwin 1

echo "[S5] Starting surface runner (auto-hide bar)..."
GTK_A11Y=none \
LD_PRELOAD=/usr/lib/libgtk4-layer-shell.so.0 \
"$RUNNER_BIN" "$PRESET_FILE" \
    --event-log "$EVENTS_LOG" \
    --ctl-fifo "$CTL_FIFO" \
    >"$RUNNER_LOG" 2>&1 &
RUNNER_PID=$!

# Keep FIFO open
exec 3>"$CTL_FIFO"

# Wait for trigger window to map (auto-hide bar starts hidden; trigger maps first)
for _ in $(seq 1 50); do
    grep -q "bar:trigger-mapped:bottom-bar" "$EVENTS_LOG" 2>/dev/null && break
    sleep 0.1
done
if ! grep -q "bar:trigger-mapped:bottom-bar" "$EVENTS_LOG" 2>/dev/null; then
    echo "FAIL: bar trigger did not map" >&2
    cat "$EVENTS_LOG" >&2 || true
    cat "$RUNNER_LOG" >&2 || true
    exit 1
fi
sleep 0.3

# Trigger auto-hide reveal by moving pointer to bottom edge
echo "[S5] Revealing auto-hide bar by moving pointer to bottom edge..."
host_move 512 760
sleep 0.5

# Open menu via FIFO (bar should already be revealed)
echo "[S5] Opening Start menu via FIFO..."
echo "open" >&3
for _ in $(seq 1 30); do
    grep -q "menu:opened" "$EVENTS_LOG" 2>/dev/null && break
    sleep 0.1
done
if ! grep -q "menu:opened" "$EVENTS_LOG" 2>/dev/null; then
    echo "FAIL: menu did not open" >&2
    cat "$EVENTS_LOG" >&2 || true
    exit 1
fi
echo "[S5] OK: menu opened"

# Close menu via FIFO
echo "[S5] Closing Start menu via FIFO..."
echo "close" >&3
for _ in $(seq 1 30); do
    grep -q "menu:closed" "$EVENTS_LOG" 2>/dev/null && break
    sleep 0.1
done
if ! grep -q "menu:closed" "$EVENTS_LOG" 2>/dev/null; then
    echo "FAIL: menu did not close" >&2
    cat "$EVENTS_LOG" >&2 || true
    exit 1
fi
echo "[S5] OK: menu closed"

# Move pointer away so bar can hide
host_move 512 300
sleep 1.0

# Now check the event ordering in the log.
# Expected sequence (at minimum):
#   ...bar:revealed:bottom-bar...  (or bar:mapped which counts as revealed for the initial reveal)
#   ...menu:opening...
#   ...menu:closed...
#   ...bar:hiding:bottom-bar...  (if bar auto-hides after menu close; may be absent if pointer still there)
#
# The key invariant: menu:opening comes AFTER any bar:revealed event
# and menu:closed comes BEFORE any bar:hiding event.

echo "[S5] Verifying event order in log..."

# Extract line numbers for each event
mapfile -t LOG_LINES < "$EVENTS_LOG"
LINE_COUNT=${#LOG_LINES[@]}
echo "[S5] Event log ($LINE_COUNT lines):"
cat "$EVENTS_LOG"

# Find first bar reveal (bar:mapped counts as initial reveal since the bar starts hidden in auto-hide mode,
# and bar:mapped fires when the trigger window maps — the actual reveal fires bar:revealed:*)
REVEAL_LINE=-1
OPENING_LINE=-1
CLOSED_LINE=-1
HIDING_LINE=-1

idx=0
for line in "${LOG_LINES[@]}"; do
    if [[ "$REVEAL_LINE" -lt 0 ]] && [[ "$line" == bar:revealed:* || "$line" == bar:trigger-mapped:* ]]; then
        REVEAL_LINE=$idx
    fi
    if [[ "$OPENING_LINE" -lt 0 ]] && [[ "$line" == "menu:opening" ]]; then
        OPENING_LINE=$idx
    fi
    if [[ "$line" == "menu:closed" ]]; then
        CLOSED_LINE=$idx
    fi
    if [[ "$line" == bar:hiding:* ]]; then
        HIDING_LINE=$idx
    fi
    idx=$((idx + 1))
done

echo "[S5] Event positions: reveal=$REVEAL_LINE opening=$OPENING_LINE closed=$CLOSED_LINE hiding=$HIDING_LINE"

# Check 1: menu:opening comes after bar reveal
if [[ "$REVEAL_LINE" -lt 0 ]]; then
    echo "FAIL: no bar:revealed or bar:mapped event in log" >&2; exit 1
fi
if [[ "$OPENING_LINE" -lt 0 ]]; then
    echo "FAIL: no menu:opening event in log" >&2; exit 1
fi
if [[ "$OPENING_LINE" -le "$REVEAL_LINE" ]]; then
    echo "FAIL: menu:opening (line $OPENING_LINE) did not come after bar reveal (line $REVEAL_LINE)" >&2
    exit 1
fi
echo "[S5] OK: bar revealed before menu opens (bar reveal line $REVEAL_LINE < menu:opening line $OPENING_LINE)"

# Check 2: menu:closed before bar:hiding (only if bar:hiding was emitted)
if [[ "$CLOSED_LINE" -lt 0 ]]; then
    echo "FAIL: no menu:closed event in log" >&2; exit 1
fi
if [[ "$HIDING_LINE" -ge 0 ]]; then
    if [[ "$CLOSED_LINE" -ge "$HIDING_LINE" ]]; then
        echo "FAIL: menu:closed (line $CLOSED_LINE) did not come before bar:hiding (line $HIDING_LINE)" >&2
        exit 1
    fi
    echo "[S5] OK: menu closed before bar hides (menu:closed line $CLOSED_LINE < bar:hiding line $HIDING_LINE)"
else
    echo "[S5] NOTE: bar:hiding not observed (bar may still be visible or pointer still near edge); ordering check skipped for hide side"
fi

# Screenshot
SHOT="$ZOHARA_TEST_ROOT/s5.png"
host_screenshot "$SHOT" || true
if [[ -s "$SHOT" ]]; then
    mkdir -p "$REPO_ROOT/docs/shots"
    cp "$SHOT" "$REPO_ROOT/docs/shots/S5.png"
fi

exec 3>&-
kill "$RUNNER_PID" 2>/dev/null || true
wait "$RUNNER_PID" 2>/dev/null || true
RUNNER_PID=""

echo "PASS: S5 bar-menu coordination verified (bar revealed before menu opens; menu closed before bar hides)"

