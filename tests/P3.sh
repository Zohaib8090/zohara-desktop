#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=tests/lib/guard.sh
source "$REPO_ROOT/tests/lib/guard.sh"

cd "$REPO_ROOT"

out="$(cargo test -p preset 2>&1)"
echo "$out"

for name in \
    p3_round_trip_byte_stable \
    p3_rejects_path_escape \
    p3_rejects_symlink \
    p3_rejects_oversize_or_too_many_files \
    p3_rejects_fake_image \
    p3_rejects_svg_with_script_or_external_ref; do
    echo "$out" | grep -q "$name" || { echo "FAIL: missing test $name" >&2; exit 1; }
done

cargo clippy -p preset --all-targets -- -D warnings
cargo deny check licenses

echo "PASS: P3 export/import and hostile archive rejection checks passed"
