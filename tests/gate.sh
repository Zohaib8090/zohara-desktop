#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
GATE_ROOT="${ZOHARA_GATE_ROOT:-$REPO_ROOT}"

# shellcheck source=lib/guard.sh
source "$REPO_ROOT/tests/lib/guard.sh"

if [[ $# -lt 1 ]]; then
    echo "Usage: $0 <MILESTONE_ID> [--gate-only]" >&2
    exit 2
fi

ID="$1"
GATE_ONLY=false
if [[ "${2:-}" == "--gate-only" ]]; then
    GATE_ONLY=true
fi

run_workspace_gate() {
    local dir="$1"
    echo "==> Gate checking workspace: $dir"
    (
        cd "$dir"
        cargo fmt --check
        cargo clippy --workspace --all-targets -- -D warnings
        cargo test --workspace
    )
}

case "$ID" in
    C*)
        run_workspace_gate "$GATE_ROOT/compositor"
        ;;
    P*|S*|A*)
        run_workspace_gate "$GATE_ROOT"
        ;;
    F*)
        run_workspace_gate "$GATE_ROOT"
        if [[ -d "$GATE_ROOT/compositor" ]]; then
            run_workspace_gate "$GATE_ROOT/compositor"
        fi
        ;;
    *)
        echo "Unknown milestone prefix for gate: $ID" >&2
        exit 2
        ;;
esac

if [[ "$GATE_ONLY" == false ]]; then
    CHECK="$REPO_ROOT/tests/$ID.sh"
    if [[ ! -x "$CHECK" ]]; then
        echo "Missing or non-executable check script: $CHECK" >&2
        exit 1
    fi
    "$CHECK"
fi
