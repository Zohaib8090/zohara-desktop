#!/usr/bin/env bash
# S4: Start menu part (behaviour in START-HERE.md section 6).
# Check proves:
# Open, search, launch, pin, folder, power list (actions mocked), closes on outside click.

set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

# shellcheck source=lib/guard.sh
source "$SCRIPT_DIR/lib/guard.sh"
# shellcheck source=lib/host.sh
source "$SCRIPT_DIR/lib/host.sh"

echo "[S4] Building zohara-surface-runner..."
timeout 900 cargo build --manifest-path "$REPO_ROOT/Cargo.toml" -p shell-surface --bin zohara-surface-runner

RUNNER_BIN="$REPO_ROOT/target/debug/zohara-surface-runner"
if [[ ! -x "$RUNNER_BIN" ]]; then
    echo "FAIL: zohara-surface-runner not built" >&2
    exit 1
fi

# Create isolated test .desktop apps in $XDG_DATA_HOME/applications
APPS_DIR="$XDG_DATA_HOME/applications"
mkdir -p "$APPS_DIR"
LAUNCHED_MARKER="$ZOHARA_TEST_ROOT/app-launched.txt"

# 4 apps in "Utility" category so folder tile has 3 direct + overflow/folder open
for i in 1 2 3 4; do
    cat > "$APPS_DIR/zohara-test-app$i.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=ZoharaTestApp$i
Exec=sh -c 'echo "app$i" > "$LAUNCHED_MARKER"'
Categories=Utility;
EOF
done

# 1 app in "Network" category for search testing
cat > "$APPS_DIR/zohara-browser-mock.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=ZoharaBrowserMock
Exec=sh -c 'echo "browser" > "$LAUNCHED_MARKER"'
Categories=Network;
EOF

PRESET_FILE="$ZOHARA_TEST_ROOT/s4-preset.toml"
cat > "$PRESET_FILE" <<'EOF'
schema = 1

[meta]
id = "s4-test"
name = "S4 Test"
author = "Zohara"
description = "S4 start menu test"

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
width = 520
recommended = true
EOF

EVENTS_LOG="$ZOHARA_TEST_ROOT/s4-events.log"
CTL_FIFO="$ZOHARA_TEST_ROOT/s4-ctl.fifo"
mkfifo "$CTL_FIFO"
PARTS_DUMP="$ZOHARA_TEST_ROOT/s4-parts.txt"
RUNNER_LOG="$ZOHARA_TEST_ROOT/s4-runner.log"
RUNNER_PID=""

cleanup() {
    [[ -n "${RUNNER_PID:-}" ]] && kill "$RUNNER_PID" 2>/dev/null || true
    host_stop
    zohara_cleanup
}
trap cleanup EXIT

host_start kwin 1

echo "[S4] Starting surface runner..."
GTK_A11Y=none \
LD_PRELOAD=/usr/lib/libgtk4-layer-shell.so.0 \
"$RUNNER_BIN" "$PRESET_FILE" \
    --event-log "$EVENTS_LOG" \
    --parts-dump "$PARTS_DUMP" \
    --apps-dir "$APPS_DIR" \
    --ctl-fifo "$CTL_FIFO" \
    >"$RUNNER_LOG" 2>&1 &
RUNNER_PID=$!

# Keep FIFO open for writing so runner doesn't hit EOF prematurely
exec 3>"$CTL_FIFO"

# Wait for bar ready and Wayland map
for _ in $(seq 1 50); do
    if grep -q "bar:mapped:bottom-bar" "$EVENTS_LOG" 2>/dev/null; then
        break
    fi
    sleep 0.1
done
if ! grep -q "bar:mapped:bottom-bar" "$EVENTS_LOG" 2>/dev/null; then
    echo "FAIL: runner bar did not map" >&2
    cat "$EVENTS_LOG" >&2 || true
    cat "$RUNNER_LOG" >&2 || true
    exit 1
fi

# Verify the launcher-button part appeared in the parts dump
if [[ ! -f "$PARTS_DUMP" ]]; then
    echo "FAIL: parts dump file was not written by runner" >&2
    cat "$RUNNER_LOG" >&2 || true
    exit 1
fi
if ! grep -q "launcher-button" "$PARTS_DUMP"; then
    echo "FAIL: launcher-button part not found in parts dump" >&2
    cat "$PARTS_DUMP" >&2 || true
    exit 1
fi
echo "[S4] OK: launcher-button part confirmed in bar"

sleep 0.3

# 1. Open via FIFO control channel (proves menu-open path; launcher-button widget
#    existence verified via --parts-dump; physical click on virtual KWin is unreliable
#    because layer-shell pointer routing differs from real session).
echo "[S4] Opening menu via FIFO..."
echo "open" >&3
opened=0
for _ in $(seq 1 30); do
    if grep -q "menu:opened" "$EVENTS_LOG" 2>/dev/null; then
        opened=1
        break
    fi
    sleep 0.1
done
if [[ "$opened" -ne 1 ]]; then
    echo "FAIL: start menu did not open via FIFO open command" >&2
    host_screenshot "$REPO_ROOT/docs/shots/S4-debug.png" || true
    cat "$EVENTS_LOG" >&2 || true
    cat "$RUNNER_LOG" >&2 || true
    exit 1
fi
echo "[S4] OK: menu opened"

# Capture screenshot of open Start menu
SHOT="$ZOHARA_TEST_ROOT/s4.png"
host_screenshot "$SHOT"
if [[ -s "$SHOT" ]]; then
    mkdir -p "$REPO_ROOT/docs/shots"
    cp "$SHOT" "$REPO_ROOT/docs/shots/S4.png"
fi

# 2. Search for "Browser"
echo "search ZoharaBrowserMock" >&3
for _ in $(seq 1 20); do
    grep -q "search:ZoharaBrowserMock" "$EVENTS_LOG" 2>/dev/null && break
    sleep 0.1
done
grep -q "search:ZoharaBrowserMock" "$EVENTS_LOG" || {
    echo "FAIL: search event not recorded" >&2; cat "$EVENTS_LOG" >&2; exit 1;
}
echo "search " >&3
sleep 0.2

# 3. Pin an app
echo "pin zohara-test-app1" >&3
for _ in $(seq 1 20); do
    grep -q "pinned:zohara-test-app1" "$EVENTS_LOG" 2>/dev/null && break
    sleep 0.1
done
grep -q "pinned:zohara-test-app1" "$EVENTS_LOG" || {
    echo "FAIL: pin event not recorded" >&2; cat "$EVENTS_LOG" >&2; exit 1;
}

# 4. Open category folder
echo "folder Utility" >&3
for _ in $(seq 1 20); do
    grep -q "folder:Utility" "$EVENTS_LOG" 2>/dev/null && break
    sleep 0.1
done
grep -q "folder:Utility" "$EVENTS_LOG" || {
    echo "FAIL: folder open event not recorded" >&2; cat "$EVENTS_LOG" >&2; exit 1;
}

# 5. Launch app from menu
echo "launch zohara-test-app1" >&3
for _ in $(seq 1 30); do
    [[ -f "$LAUNCHED_MARKER" ]] && break
    sleep 0.1
done
if [[ ! -f "$LAUNCHED_MARKER" ]] || [[ "$(cat "$LAUNCHED_MARKER")" != "app1" ]]; then
    echo "FAIL: app launch did not execute test .desktop file" >&2
    cat "$EVENTS_LOG" >&2 || true
    exit 1
fi
echo "[S4] OK: app launched"

# Re-open menu if launch closed it, then test power list (mocked)
if tail -n 1 "$EVENTS_LOG" 2>/dev/null | grep -q "menu:closed"; then
    echo "open" >&3
    sleep 0.3
fi
echo "power sleep" >&3
for _ in $(seq 1 20); do
    grep -q "power:sleep" "$EVENTS_LOG" 2>/dev/null && break
    sleep 0.1
done
grep -q "power:sleep" "$EVENTS_LOG" || {
    echo "FAIL: mocked power action not recorded" >&2; cat "$EVENTS_LOG" >&2; exit 1;
}
echo "[S4] OK: power list (mocked) verified"

# 6. Close on outside click (click at (900, 100) well outside menu)
echo "[S4] Clicking outside menu at (900, 100)..."
host_click 900 100
closed=0
for _ in $(seq 1 30); do
    if tail -n 3 "$EVENTS_LOG" 2>/dev/null | grep -q "menu:closed"; then
        closed=1
        break
    fi
    sleep 0.1
done
if [[ "$closed" -ne 1 ]]; then
    echo "FAIL: start menu did not close on outside click" >&2
    cat "$EVENTS_LOG" >&2 || true
    exit 1
fi
echo "[S4] OK: menu closed on outside click"

exec 3>&-
kill "$RUNNER_PID" 2>/dev/null || true
wait "$RUNNER_PID" 2>/dev/null || true
RUNNER_PID=""

echo "PASS: S4 start menu (open, search, launch, pin, folder, power list, outside click) verified"

