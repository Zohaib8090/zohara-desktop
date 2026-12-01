#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=tests/lib/guard.sh
source "$REPO_ROOT/tests/lib/guard.sh"

cd "$REPO_ROOT"

out="$(cargo test -p preset 2>&1)"
echo "$out"

for name in \
    p2_save_apply_and_undo_restores_identical_model \
    p2_halfway_failure_restores_original_state; do
    echo "$out" | grep -q "$name" || { echo "FAIL: missing test $name" >&2; exit 1; }
done

cargo clippy -p preset --all-targets -- -D warnings

echo "PASS: P2 save/apply/undo checks passed"
