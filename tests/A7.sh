#!/usr/bin/env bash
# A7: DesktopSettings on Plasma (allow-list, apply, and restore).
# Check proves: apply then restore returns every old value (including previously unset keys);
#   a key outside the allow-list is refused without modifying any config.
# Never touches the owner's real running desktop or config.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

# shellcheck source=tests/lib/guard.sh
source "$SCRIPT_DIR/lib/guard.sh"
zohara_guard_check

echo "[A7] Seeding initial Plasma config in isolated XDG_CONFIG_HOME ($XDG_CONFIG_HOME)..."
kwriteconfig6 --file kwinrc --group org.kde.kdecoration2 --key ButtonsOnRight "IAX"
kwriteconfig6 --file kdeglobals --group General --key ColorScheme "BreezeLight"

echo "[A7] Running adapter-kwin A7 integration test..."
cd "$ROOT"
cargo test \
    --package adapter-kwin \
    --test a7_desktop_settings \
    -- --ignored --nocapture 2>&1

echo "[A7] Verifying kreadconfig6 sees restored values..."
buttons="$(kreadconfig6 --file kwinrc --group org.kde.kdecoration2 --key ButtonsOnRight)"
scheme="$(kreadconfig6 --file kdeglobals --group General --key ColorScheme)"
padding="$(kreadconfig6 --file kwinrc --group Tiling --key padding --default "__UNSET__")"

if [[ "$buttons" != "IAX" ]]; then
    echo "[A7] FAIL: ButtonsOnRight expected 'IAX', got '$buttons'" >&2
    exit 1
fi
if [[ "$scheme" != "BreezeLight" ]]; then
    echo "[A7] FAIL: ColorScheme expected 'BreezeLight', got '$scheme'" >&2
    exit 1
fi
if [[ "$padding" != "__UNSET__" ]]; then
    echo "[A7] FAIL: Tiling/padding expected '__UNSET__', got '$padding'" >&2
    exit 1
fi

echo "[A7] PASS"
