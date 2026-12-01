#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=tests/lib/guard.sh
source "$REPO_ROOT/tests/lib/guard.sh"

cd "$REPO_ROOT"

out="$(cargo test -p preset 2>&1)"
echo "$out"

for name in \
    p1_valid_minimal_loads \
    p1_valid_full_loads \
    p1_unknown_key_rejected \
    p1_out_of_range_opacity_rejected \
    p1_out_of_range_radius_rejected \
    p1_out_of_range_motion_rejected \
    p1_path_outside_preset_rejected \
    p1_command_in_wallpaper_rejected \
    p1_oversize_text_rejected \
    p1_wrong_schema_version_rejected \
    p1_unknown_part_type_rejected \
    p1_readable_error_message; do
    echo "$out" | grep -q "$name" || { echo "FAIL: missing test $name" >&2; exit 1; }
done

cargo clippy -p preset --all-targets -- -D warnings
cargo deny check licenses

echo "PASS: P1 preset parser/validator checks passed"
