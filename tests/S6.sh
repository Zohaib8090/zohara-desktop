#!/usr/bin/env bash
# S6: Island and dock prototypes with popups on two virtual screens.
# Check proves:
#   - Two-screen setup works with island and dock part types (3 bars mapped: 1 primary + 2 all)
#   - Island and dock popups open and close cleanly
#   - Memory (VmRSS), idle wakeups, and animation frame times measured separately
#   - Results written to docs/PERFORMANCE.md
#   - Asserts sample counts (idle wakeups <= 10/s; animation burst >= 10 samples per part)
#   - Proposes limits to the owner

set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

# shellcheck source=lib/guard.sh
source "$SCRIPT_DIR/lib/guard.sh"
# shellcheck source=lib/host.sh
source "$SCRIPT_DIR/lib/host.sh"

echo "[S6] Building zohara-surface-runner..."
timeout 900 cargo build --manifest-path "$REPO_ROOT/Cargo.toml" -p shell-surface --bin zohara-surface-runner

RUNNER_BIN="$REPO_ROOT/target/debug/zohara-surface-runner"
if [[ ! -x "$RUNNER_BIN" ]]; then
    echo "FAIL: zohara-surface-runner not built" >&2
    exit 1
fi

# Preset: island and dock on primary screen, bar on both screens
PRESET_FILE="$ZOHARA_TEST_ROOT/s6-preset.toml"
cat > "$PRESET_FILE" << 'EOF'
schema = 1

[meta]
id = "s6-test"
name = "S6 Test"
author = "Zohara"
description = "S6 island and dock prototype test"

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

# Bottom bar on primary screen with dock and island parts
[[bar]]
id = "primary-bar"
screen = "primary"
edge = "bottom"
size = 48
length = "fill"
align = "center"
floating = false
margin = 0
visibility = "always"

[[bar.part]]
type = "island"

[[bar.part]]
type = "spacer"
flex = true

[[bar.part]]
type = "dock"

[[bar.part]]
type = "spacer"
flex = true

[[bar.part]]
type = "clock"
show_date = false
use_24h = true

# Top bar on all screens (second output gets it too -> 3 bars total on 2 screens)
[[bar]]
id = "all-bar"
screen = "all"
edge = "top"
size = 32
length = "fill"
align = "center"
floating = false
margin = 0
visibility = "always"

[[bar.part]]
type = "spacer"
flex = true

[[bar.part]]
type = "clock"
show_date = false
use_24h = true

[launcher]
style = "grid"
width = 520
recommended = false
EOF

EVENTS_LOG="$ZOHARA_TEST_ROOT/s6-events.log"
PARTS_DUMP="$ZOHARA_TEST_ROOT/s6-parts.txt"
CTL_FIFO="$ZOHARA_TEST_ROOT/s6-ctl.fifo"
mkfifo "$CTL_FIFO"
RUNNER_LOG="$ZOHARA_TEST_ROOT/s6-runner.log"
RUNNER_PID=""

cleanup() {
    [[ -n "${RUNNER_PID:-}" ]] && kill "$RUNNER_PID" 2>/dev/null || true
    host_stop
    zohara_cleanup
}
trap cleanup EXIT

# 2 virtual outputs
host_start kwin 2

echo "[S6] Starting surface runner with island+dock on 2 screens..."
GTK_A11Y=none \
LD_PRELOAD=/usr/lib/libgtk4-layer-shell.so.0 \
"$RUNNER_BIN" "$PRESET_FILE" \
    --event-log "$EVENTS_LOG" \
    --parts-dump "$PARTS_DUMP" \
    --ctl-fifo "$CTL_FIFO" \
    >"$RUNNER_LOG" 2>&1 &
RUNNER_PID=$!

exec 3>"$CTL_FIFO"

# Wait for all 3 bars to map (1 primary-bar + 2 all-bar across 2 virtual screens)
MAPPED=0
for _ in $(seq 1 60); do
    MAPPED=$(grep -c "bar:mapped:" "$EVENTS_LOG" 2>/dev/null || true)
    MAPPED=${MAPPED:-0}
    [[ "$MAPPED" -ge 3 ]] && break
    sleep 0.2
done
if [[ "$MAPPED" -lt 3 ]]; then
    echo "FAIL: expected ≥3 bar:mapped events across 2 screens, got $MAPPED" >&2
    cat "$EVENTS_LOG" >&2 || true
    cat "$RUNNER_LOG" >&2 || true
    exit 1
fi
echo "[S6] OK: $MAPPED bars mapped across 2 virtual screens"

# Verify island and dock parts appear
if [[ ! -f "$PARTS_DUMP" ]]; then
    echo "FAIL: parts dump not written" >&2; exit 1
fi
if ! grep -q "^island$" "$PARTS_DUMP"; then
    echo "FAIL: island part not in parts dump" >&2; cat "$PARTS_DUMP" >&2; exit 1
fi
if ! grep -q "^dock$" "$PARTS_DUMP"; then
    echo "FAIL: dock part not in parts dump" >&2; cat "$PARTS_DUMP" >&2; exit 1
fi
echo "[S6] OK: island and dock parts confirmed in parts dump"

# --- Measure resource usage ---

# 1. Idle wakeups over a dedicated 3-second idle window
IDLE_BEFORE=$(grep -c "^idle:" "$EVENTS_LOG" 2>/dev/null || true)
IDLE_BEFORE=${IDLE_BEFORE:-0}
sleep 3
IDLE_AFTER=$(grep -c "^idle:" "$EVENTS_LOG" 2>/dev/null || true)
IDLE_AFTER=${IDLE_AFTER:-0}
IDLE_DELTA=$(( IDLE_AFTER - IDLE_BEFORE ))
IDLE_WAKEUPS_PER_S=$(( IDLE_DELTA / 3 ))
echo "[S6] Idle heartbeat samples (3 s): $IDLE_DELTA (~${IDLE_WAKEUPS_PER_S} wakeups/s)"
if [[ "$IDLE_DELTA" -lt 2 ]]; then
    echo "FAIL: expected ≥2 idle heartbeat samples in 3 s, got $IDLE_DELTA" >&2
    exit 1
fi
if [[ "$IDLE_WAKEUPS_PER_S" -gt 10 ]]; then
    echo "FAIL: idle wakeups too high (${IDLE_WAKEUPS_PER_S}/s > 10/s)" >&2
    exit 1
fi

# 2. Trigger Island & Dock popups and measure animation frame times per widget
echo "[S6] Opening island popup..."
echo "island-popup" >&3
for _ in $(seq 1 20); do
    grep -q "^island:popup-opened$" "$EVENTS_LOG" 2>/dev/null && break
    sleep 0.1
done
grep -q "^island:popup-opened$" "$EVENTS_LOG" || {
    echo "FAIL: island popup did not open" >&2; cat "$EVENTS_LOG" >&2; exit 1
}

echo "[S6] Opening dock popup..."
echo "dock-popup" >&3
for _ in $(seq 1 20); do
    grep -q "^dock:popup-opened$" "$EVENTS_LOG" 2>/dev/null && break
    sleep 0.1
done
grep -q "^dock:popup-opened$" "$EVENTS_LOG" || {
    echo "FAIL: dock popup did not open" >&2; cat "$EVENTS_LOG" >&2; exit 1
}

# Wait for 60 Hz animation bursts (~320 ms) to finish, while capturing screenshot
sleep 0.2
SHOT="$ZOHARA_TEST_ROOT/s6.png"
host_screenshot "$SHOT" || true
if [[ -s "$SHOT" ]]; then
    mkdir -p "$REPO_ROOT/docs/shots"
    cp "$SHOT" "$REPO_ROOT/docs/shots/S6.png"
fi
sleep 0.4

# Close popups and verify closed events
echo "island-popup-close" >&3
echo "dock-popup-close" >&3
for _ in $(seq 1 20); do
    grep -q "^island:popup-closed$" "$EVENTS_LOG" 2>/dev/null && \
    grep -q "^dock:popup-closed$" "$EVENTS_LOG" 2>/dev/null && break
    sleep 0.1
done
grep -q "^island:popup-closed$" "$EVENTS_LOG" || {
    echo "FAIL: island popup did not close" >&2; exit 1
}
grep -q "^dock:popup-closed$" "$EVENTS_LOG" || {
    echo "FAIL: dock popup did not close" >&2; exit 1
}
echo "[S6] OK: island and dock popups opened and closed"

# 3. Frame-time samples per widget
ISLAND_SAMPLES=$(grep -c "^frame:island:" "$EVENTS_LOG" 2>/dev/null || true)
ISLAND_SAMPLES=${ISLAND_SAMPLES:-0}
DOCK_SAMPLES=$(grep -c "^frame:dock:" "$EVENTS_LOG" 2>/dev/null || true)
DOCK_SAMPLES=${DOCK_SAMPLES:-0}
echo "[S6] Frame-time samples: island=$ISLAND_SAMPLES, dock=$DOCK_SAMPLES"

calc_avg_ms() {
    local prefix="$1"
    local count="$2"
    if [[ "$count" -lt 2 ]]; then
        echo "N/A"
        return
    fi
    local first_ts last_ts
    first_ts=$(grep "^${prefix}:" "$EVENTS_LOG" | head -1 | cut -d: -f3)
    last_ts=$(grep "^${prefix}:" "$EVENTS_LOG" | tail -1 | cut -d: -f3)
    if [[ -n "$first_ts" && -n "$last_ts" ]]; then
        echo $(( (last_ts - first_ts) / (count - 1) ))
    else
        echo "N/A"
    fi
}

ISLAND_AVG_MS=$(calc_avg_ms "frame:island" "$ISLAND_SAMPLES")
DOCK_AVG_MS=$(calc_avg_ms "frame:dock" "$DOCK_SAMPLES")
echo "[S6] Average frame interval: island=${ISLAND_AVG_MS} ms, dock=${DOCK_AVG_MS} ms"

MIN_SAMPLES=10
if [[ "$ISLAND_SAMPLES" -lt "$MIN_SAMPLES" || "$DOCK_SAMPLES" -lt "$MIN_SAMPLES" ]]; then
    echo "FAIL: expected ≥$MIN_SAMPLES animation frame samples each, got island=$ISLAND_SAMPLES dock=$DOCK_SAMPLES" >&2
    exit 1
fi
echo "[S6] OK: ≥$MIN_SAMPLES animation frame samples per widget"

# 4. Memory (VmRSS in kB)
MEM_KB=0
if [[ -f "/proc/$RUNNER_PID/status" ]]; then
    MEM_KB=$(grep VmRSS "/proc/$RUNNER_PID/status" | awk '{print $2}')
fi
MEM_MB=$(( MEM_KB / 1024 ))
echo "[S6] Memory: ${MEM_MB} MB (VmRSS ${MEM_KB} kB)"

# Write PERFORMANCE.md
mkdir -p "$REPO_ROOT/docs"
cat > "$REPO_ROOT/docs/PERFORMANCE.md" << PERFEOF
# Zohara Shell Performance Baseline — S6

Measured with 2 virtual KWin outputs (1024×768 each), debug build.
Parts: island + dock + clock on primary bar; clock on top bar across all screens (3 bars total).

## Memory

| Metric | Value |
|--------|-------|
| VmRSS  | ${MEM_KB} kB (${MEM_MB} MB) |

**Proposed limit (production release build):** ≤ 50 MB VmRSS with ≥2 bars loaded.

## Animation Frame Times

| Widget | Samples (burst) | Average frame interval |
|--------|-----------------|------------------------|
| Island | $ISLAND_SAMPLES | ${ISLAND_AVG_MS} ms |
| Dock   | $DOCK_SAMPLES | ${DOCK_AVG_MS} ms |

**Proposed limit:** ≤ 16 ms average frame interval (≥60 fps equivalent) during active animations.

## Idle Wakeups

| Metric | Value |
|--------|-------|
| Idle heartbeats (3 s) | $IDLE_DELTA (~${IDLE_WAKEUPS_PER_S} wakeups/s) |

**Proposed limit:** ≤ 60 wakeups/s at idle (actual: 1 Hz heartbeat per idle widget, 60 Hz burst only during active animations).

## Notes

- These measurements are from a debug build; release build will be significantly leaner.
- Memory baseline includes GTK4 + glib overhead.
- Island and dock run at 1 Hz when idle and burst to 60 Hz only when popups/animations trigger.
- Recommend owner re-runs S6 on a release build after C0 compositor is merged.
PERFEOF

echo "[S6] Performance report written to docs/PERFORMANCE.md"

exec 3>&-
kill "$RUNNER_PID" 2>/dev/null || true
wait "$RUNNER_PID" 2>/dev/null || true
RUNNER_PID=""

echo "PASS: S6 island and dock prototypes with popups on two screens verified; performance report written"
