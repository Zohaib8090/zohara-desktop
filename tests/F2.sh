#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=tests/lib/guard.sh
source "$REPO_ROOT/tests/lib/guard.sh"

required_files=(
    "LICENSE"
    ".gitignore"
    "deny.toml"
    "Cargo.toml"
    "Cargo.lock"
    "docs/DEPENDENCIES.md"
    "docs/UNSAFE.md"
    "compositor/Cargo.toml"
    "compositor/Cargo.lock"
    "compositor/DEPENDENCIES.md"
    "compositor/UNSAFE.md"
)

for f in "${required_files[@]}"; do
    if [[ ! -f "$REPO_ROOT/$f" ]]; then
        echo "FAIL: missing required file: $f" >&2
        exit 1
    fi
done

expected_crates=(
    "crates/shell-model"
    "crates/shell-adapter"
    "crates/adapter-kwin"
    "crates/adapter-standard"
    "crates/shell-services"
    "crates/preset"
    "crates/preset-ui"
    "crates/shell-surface"
    "crates/shell-parts"
    "bins/zohara-shell"
    "bins/zohara-shell-restore"
)

for c in "${expected_crates[@]}"; do
    if [[ ! -f "$REPO_ROOT/$c/Cargo.toml" ]]; then
        echo "FAIL: missing crate/bin manifest: $c/Cargo.toml" >&2
        exit 1
    fi
done

# Root workspace checks
(
    cd "$REPO_ROOT"
    cargo fmt --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace
    cargo deny check licenses
)

# Compositor workspace checks
(
    cd "$REPO_ROOT/compositor"
    cargo fmt --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace
    cargo deny --config "$REPO_ROOT/deny.toml" check licenses
)

echo "PASS: F2 workspaces, fmt, clippy, tests, and license checks passed"
