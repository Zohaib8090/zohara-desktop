#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=tests/lib/guard.sh
source "$REPO_ROOT/tests/lib/guard.sh"

cd "$REPO_ROOT"

out="$(cargo test -p shell-services 2>&1)"
echo "$out"

for name in \
    a6_discovers_rewrites_and_removes_desktop_files \
    a6_launches_app_via_exec; do
    echo "$out" | grep -q "$name" || { echo "FAIL: missing test $name" >&2; exit 1; }
done

cargo clippy -p shell-services --all-targets -- -D warnings

echo "PASS: A6 apps service checks passed"
