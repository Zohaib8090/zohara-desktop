#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=tests/lib/guard.sh
source "$REPO_ROOT/tests/lib/guard.sh"

GATE="$REPO_ROOT/tests/gate.sh"
HOST_LIB="$REPO_ROOT/tests/lib/host.sh"

if [[ ! -x "$GATE" ]]; then
    echo "FAIL: $GATE missing or not executable" >&2
    exit 1
fi
if [[ ! -f "$HOST_LIB" ]]; then
    echo "FAIL: $HOST_LIB missing" >&2
    exit 1
fi

# 1. Verify gate.sh fails on a planted warning (in an isolated temp copy)
WS_COPY="$ZOHARA_TEST_ROOT/ws-copy"
mkdir -p "$WS_COPY/crates/shell-model/src"
cp "$REPO_ROOT/Cargo.toml" "$WS_COPY/"
# Minimal workspace copy with just shell-model to test gate quickly
cat > "$WS_COPY/Cargo.toml" <<'EOF'
[workspace]
resolver = "2"
members = ["crates/shell-model"]

[workspace.package]
version = "0.1.0"
edition = "2024"
license = "LicenseRef-MIT-No-AI"
EOF
cp "$REPO_ROOT/crates/shell-model/Cargo.toml" "$WS_COPY/crates/shell-model/"
cat > "$WS_COPY/crates/shell-model/src/lib.rs" <<'EOF'
pub fn planted_warning() {
    let unused_var = 42;
}
EOF

if ZOHARA_GATE_ROOT="$WS_COPY" "$GATE" P1 --gate-only 2>/dev/null; then
    echo "FAIL: gate.sh passed despite planted warning" >&2
    exit 1
fi
echo "OK: gate.sh rejected planted warning"

# 2. Verify gate.sh passes on the clean repo for F4
"$GATE" F4 --gate-only
echo "OK: gate.sh passed on clean repo"

# 3. Private KWin test host: show test window, screenshot its colour, inject click
# shellcheck source=tests/lib/host.sh
source "$HOST_LIB"

host_start kwin
trap 'host_stop; zohara_cleanup' EXIT

CLICK_FILE="$ZOHARA_TEST_ROOT/clicked"
WIN_LOG="$ZOHARA_TEST_ROOT/win.log"

NO_AT_BRIDGE=1 python3 - "$CLICK_FILE" >"$WIN_LOG" 2>&1 <<'PY' &
import sys
import gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, Gdk, Gio, GLib

click_file = sys.argv[1]

def on_activate(app):
    win = Gtk.ApplicationWindow(application=app)
    win.set_title("zohara-f4-test-window")
    win.set_default_size(600, 500)
    win.maximize()

    css = Gtk.CssProvider()
    css.load_from_data(b"window { background-color: #00ff00; }")
    Gtk.StyleContext.add_provider_for_display(
        Gdk.Display.get_default(), css, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
    )

    gesture = Gtk.GestureClick.new()
    def on_pressed(g, n_press, x, y):
        with open(click_file, "w") as f:
            f.write(f"clicked:{x:.1f},{y:.1f}\n")
        app.quit()
    gesture.connect("pressed", on_pressed)
    win.add_controller(gesture)
    win.present()

app = Gtk.Application(
    application_id="org.zohara.f4test",
    flags=Gio.ApplicationFlags.NON_UNIQUE,
)
app.connect("activate", on_activate)
GLib.timeout_add_seconds(15, app.quit)
app.run(None)
PY
WIN_PID=$!

# Give the window time to map and render
sleep 1.5

SHOT="$ZOHARA_TEST_ROOT/f4-shot.png"
host_screenshot "$SHOT"

python3 - "$SHOT" <<'PY'
import sys
from PIL import Image

img = Image.open(sys.argv[1]).convert("RGB")
w, h = img.size
green_pixels = 0
for y in range(0, h, 4):
    for x in range(0, w, 4):
        r, g, b = img.getpixel((x, y))
        if g > 200 and r < 50 and b < 50:
            green_pixels += 1
print(f"Found {green_pixels} sampled green pixels in {w}x{h} screenshot")
if green_pixels < 100:
    sys.exit(1)
PY

# Inject click near the center of the 1024x768 virtual screen
host_click 512 384

for _ in $(seq 1 20); do
    if [[ -f "$CLICK_FILE" ]]; then
        break
    fi
    sleep 0.1
done

kill "$WIN_PID" 2>/dev/null || true
wait "$WIN_PID" 2>/dev/null || true

if [[ ! -f "$CLICK_FILE" ]]; then
    echo "FAIL: injected click did not reach the test window" >&2
    cat "$WIN_LOG" >&2 || true
    exit 1
fi
echo "OK: test window received click: $(cat "$CLICK_FILE")"

echo "PASS: F4 gate and private test host checks passed"
