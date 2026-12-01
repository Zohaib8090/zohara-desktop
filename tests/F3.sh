#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=tests/lib/guard.sh
source "$REPO_ROOT/tests/lib/guard.sh"

cd "$REPO_ROOT"

# Verify F3 tests exist and pass
out="$(cargo test -p shell-model -p shell-adapter)"
echo "$out"

# Must run real F3 tests, not just stubs
echo "$out" | grep -q "f3_preset_v1_model_covers_all_parts" || {
    echo "FAIL: missing shell-model F3 preset/part coverage test" >&2
    exit 1
}
echo "$out" | grep -q "f3_fake_compositor_drives_windows_workspaces_screens_and_reconnect" || {
    echo "FAIL: missing shell-adapter F3 fake compositor + reconnect test" >&2
    exit 1
}
echo "$out" | grep -q "f3_fake_desktop_settings_allowlist_and_restore" || {
    echo "FAIL: missing shell-adapter F3 DesktopSettings test" >&2
    exit 1
}
echo "$out" | grep -q "f3_fake_services_roundtrip" || {
    echo "FAIL: missing shell-adapter F3 services test" >&2
    exit 1
}

cargo clippy -p shell-model -p shell-adapter --all-targets -- -D warnings
cargo deny check licenses

echo "PASS: F3 model and adapter traits/fakes passed"
