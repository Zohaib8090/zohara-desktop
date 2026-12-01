#!/usr/bin/env bash
# S7: Joining it up — zohara-shell picks the real KWin adapter, loads the active
# preset, reloads on apply and undo, lists real test windows, and supports
# --test-mode (fixed app list, fixed clock, geometry dump).

set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

# shellcheck source=lib/guard.sh
source "$SCRIPT_DIR/lib/guard.sh"
# shellcheck source=lib/host.sh
source "$SCRIPT_DIR/lib/host.sh"

echo "[S7] Building zohara-shell and A1 test window helper..."
timeout 900 cargo build --manifest-path "$REPO_ROOT/Cargo.toml" -p zohara-shell
cargo build --manifest-path "$SCRIPT_DIR/A1/Cargo.toml" >/dev/null

SHELL_BIN="$REPO_ROOT/target/debug/zohara-shell"
TEST_WIN_BIN="$SCRIPT_DIR/A1/target/debug/zohara-test-window"
if [[ ! -x "$SHELL_BIN" ]]; then
    echo "FAIL: zohara-shell binary not built" >&2
    exit 1
fi

# Set up isolated XDG_CONFIG_HOME/zohara/desktop.toml (Preset A: bottom bar)
mkdir -p "$XDG_CONFIG_HOME/zohara"
cat > "$XDG_CONFIG_HOME/zohara/desktop.toml" << 'EOF'
schema = 1

[meta]
id = "s7-preset-a"
name = "S7 Preset A"
author = "Zohara"
description = "Initial bottom bar preset"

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
radius = 8

[windows]
buttons = "right"
button_style = "fluent"
corner_radius = 8
open_animation = "scale"
minimize_animation = "glide"
tiling = "off"
gap = 4

[[bar]]
id = "bar-a"
screen = "primary"
edge = "bottom"
size = 48
length = "fill"
align = "center"
floating = false
margin = 0
visibility = "always"

[[bar.part]]
type = "launcher-button"

[[bar.part]]
type = "tasks"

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
recommended = true
EOF

# Preset B: top bar with different part order
PRESET_B="$ZOHARA_TEST_ROOT/s7-preset-b.toml"
cat > "$PRESET_B" << 'EOF'
schema = 1

[meta]
id = "s7-preset-b"
name = "S7 Preset B"
author = "Zohara"
description = "Applied top bar preset"

[look]
mode = "light"
accent = "#e01b24"
icons = "breeze"
motion = 0.5

[look.font]
family = "Sans"
size = 11

[look.glass]
opacity = 0.90
blur = false
radius = 12

[windows]
buttons = "left"
button_style = "traffic-lights"
corner_radius = 12
open_animation = "fade"
minimize_animation = "scale"
tiling = "off"
gap = 8

[[bar]]
id = "bar-b"
screen = "primary"
edge = "top"
size = 40
length = "fill"
align = "center"
floating = false
margin = 0
visibility = "always"

[[bar.part]]
type = "clock"
show_date = false
use_24h = true

[[bar.part]]
type = "spacer"
flex = true

[[bar.part]]
type = "tasks"

[[bar.part]]
type = "launcher-button"

[launcher]
style = "grid"
width = 480
recommended = false
EOF

EVENTS_LOG="$ZOHARA_TEST_ROOT/s7-events.log"
GEOM_A="$ZOHARA_TEST_ROOT/s7-geom-a.txt"
GEOM_B="$ZOHARA_TEST_ROOT/s7-geom-b.txt"
GEOM_C="$ZOHARA_TEST_ROOT/s7-geom-c.txt"
CTL_FIFO="$ZOHARA_TEST_ROOT/s7-ctl.fifo"
mkfifo "$CTL_FIFO"
SHELL_LOG="$ZOHARA_TEST_ROOT/s7-shell.log"

WIN_A_PID=""
WIN_B_PID=""
SHELL_PID=""

cleanup() {
    [[ -n "${SHELL_PID:-}" ]] && kill "$SHELL_PID" 2>/dev/null || true
    [[ -n "${WIN_A_PID:-}" ]] && kill "$WIN_A_PID" 2>/dev/null || true
    [[ -n "${WIN_B_PID:-}" ]] && kill "$WIN_B_PID" 2>/dev/null || true
    host_stop
    zohara_cleanup
}
trap cleanup EXIT

host_start kwin 1

echo "[S7] Launching two real test windows..."
"$TEST_WIN_BIN" "ZoharaS7Alpha" 60 &
WIN_A_PID=$!
"$TEST_WIN_BIN" "ZoharaS7Beta" 60 &
WIN_B_PID=$!
sleep 1.5

echo "[S7] Starting zohara-shell in --test-mode..."
GTK_A11Y=none \
LD_PRELOAD=/usr/lib/libgtk4-layer-shell.so.0 \
"$SHELL_BIN" \
    --test-mode \
    --event-log "$EVENTS_LOG" \
    --ctl-fifo "$CTL_FIFO" \
    >"$SHELL_LOG" 2>&1 &
SHELL_PID=$!

exec 3>"$CTL_FIFO"

# Wait for bar-a to map and tasks to include both real test windows
for _ in $(seq 1 60); do
    if grep -q "bar:mapped:bar-a" "$EVENTS_LOG" 2>/dev/null && \
       grep -q "window:ZoharaS7Alpha" "$EVENTS_LOG" 2>/dev/null && \
       grep -q "window:ZoharaS7Beta" "$EVENTS_LOG" 2>/dev/null; then
        break
    fi
    sleep 0.2
done

if ! grep -q "bar:mapped:bar-a" "$EVENTS_LOG" 2>/dev/null; then
    echo "FAIL: zohara-shell did not map initial Preset A bar" >&2
    cat "$EVENTS_LOG" >&2 || true
    cat "$SHELL_LOG" >&2 || true
    exit 1
fi
if ! grep -q "window:ZoharaS7Alpha" "$EVENTS_LOG" 2>/dev/null || \
   ! grep -q "window:ZoharaS7Beta" "$EVENTS_LOG" 2>/dev/null; then
    echo "FAIL: zohara-shell did not list real KWin windows" >&2
    cat "$EVENTS_LOG" >&2 || true
    cat "$SHELL_LOG" >&2 || true
    exit 1
fi
echo "[S7] OK: initial Preset A mapped and real windows listed"

echo "dump-geometry $GEOM_A" >&3
for _ in $(seq 1 20); do
    [[ -s "$GEOM_A" ]] && break
    sleep 0.1
done
grep -q "^bar:bar-a:bottom:48:launcher-button,tasks,spacer,clock$" "$GEOM_A" || { echo "FAIL: geom A mismatch"; cat "$GEOM_A"; exit 1; }
grep -q "^clock:12:00$" "$GEOM_A" || { echo "FAIL: geom A missing fixed test-mode clock 12:00"; cat "$GEOM_A"; exit 1; }
grep -q "^window:ZoharaS7Alpha$" "$GEOM_A" || { echo "FAIL: geom A missing ZoharaS7Alpha"; cat "$GEOM_A"; exit 1; }
grep -q "^window:ZoharaS7Beta$" "$GEOM_A" || { echo "FAIL: geom A missing ZoharaS7Beta"; cat "$GEOM_A"; exit 1; }

# Apply Preset B
echo "[S7] Applying Preset B..."
echo "apply $PRESET_B" >&3
for _ in $(seq 1 40); do
    grep -q "preset:applied:s7-preset-b" "$EVENTS_LOG" 2>/dev/null && \
    grep -q "bar:mapped:bar-b" "$EVENTS_LOG" 2>/dev/null && break
    sleep 0.2
done
grep -q "preset:applied:s7-preset-b" "$EVENTS_LOG" || { echo "FAIL: preset B not applied"; cat "$EVENTS_LOG"; cat "$SHELL_LOG" >&2 || true; exit 1; }
grep -q "bar:mapped:bar-b" "$EVENTS_LOG" || { echo "FAIL: bar-b not mapped after apply"; cat "$EVENTS_LOG"; exit 1; }

sleep 0.3
echo "dump-geometry $GEOM_B" >&3
for _ in $(seq 1 20); do
    [[ -s "$GEOM_B" ]] && break
    sleep 0.1
done
grep -q "^bar:bar-b:top:40:clock,spacer,tasks,launcher-button$" "$GEOM_B" || { echo "FAIL: geom B mismatch"; cat "$GEOM_B"; exit 1; }
grep -q "^clock:12:00$" "$GEOM_B" || { echo "FAIL: geom B missing fixed clock"; cat "$GEOM_B"; exit 1; }
grep -q "^window:ZoharaS7Alpha$" "$GEOM_B" || { echo "FAIL: geom B missing ZoharaS7Alpha"; cat "$GEOM_B"; exit 1; }
grep -q "^window:ZoharaS7Beta$" "$GEOM_B" || { echo "FAIL: geom B missing ZoharaS7Beta"; cat "$GEOM_B"; exit 1; }
echo "[S7] OK: Preset B applied, bars changed to top, parts reordered, windows still listed"

# Capture screenshot of applied Preset B
SHOT="$ZOHARA_TEST_ROOT/s7.png"
host_screenshot "$SHOT" || true
if [[ -s "$SHOT" ]]; then
    mkdir -p "$REPO_ROOT/docs/shots"
    cp "$SHOT" "$REPO_ROOT/docs/shots/S7.png"
fi

# Undo back to Preset A
echo "[S7] Undoing back to Preset A..."
echo "undo" >&3
for _ in $(seq 1 40); do
    grep -q "preset:undone:s7-preset-a" "$EVENTS_LOG" 2>/dev/null && break
    sleep 0.2
done
grep -q "preset:undone:s7-preset-a" "$EVENTS_LOG" || { echo "FAIL: undo did not restore s7-preset-a"; cat "$EVENTS_LOG"; exit 1; }

sleep 0.3
echo "dump-geometry $GEOM_C" >&3
for _ in $(seq 1 20); do
    [[ -s "$GEOM_C" ]] && break
    sleep 0.1
done
grep -q "^bar:bar-a:bottom:48:launcher-button,tasks,spacer,clock$" "$GEOM_C" || { echo "FAIL: geom C did not restore bar-a bottom"; cat "$GEOM_C"; exit 1; }
grep -q "^clock:12:00$" "$GEOM_C" || { echo "FAIL: geom C missing fixed clock"; cat "$GEOM_C"; exit 1; }
grep -q "^window:ZoharaS7Alpha$" "$GEOM_C" || { echo "FAIL: geom C missing ZoharaS7Alpha"; cat "$GEOM_C"; exit 1; }
grep -q "^window:ZoharaS7Beta$" "$GEOM_C" || { echo "FAIL: geom C missing ZoharaS7Beta"; cat "$GEOM_C"; exit 1; }
echo "[S7] OK: Undo restored Preset A bars and windows"

exec 3>&-
kill "$SHELL_PID" 2>/dev/null || true
wait "$SHELL_PID" 2>/dev/null || true
SHELL_PID=""

echo "PASS: S7 joining-it-up (real KWin adapter, active preset, apply, undo, test mode geometry) verified"

