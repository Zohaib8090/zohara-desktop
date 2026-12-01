#!/bin/sh
# Builds zohara-session in the build container and copies it to vm/out/. The container `zd-build` has this clone at /src.
set -e
cd "$(dirname "$0")"
mkdir -p out
podman start zd-build >/dev/null 2>&1 || true
podman exec zd-build bash -c 'cd /src/compositor && export CARGO_TARGET_DIR=/root/target
    cargo build --release --features drm,nested --bin zohara-session 2>&1 | grep -E -A12 "^(error|warning)|Finished"; test "${PIPESTATUS[0]}" = 0'
podman cp zd-build:/root/target/release/zohara-session out/zohara-session

podman exec zd-build bash -c 'cd /src/compositor && export CARGO_TARGET_DIR=/root/target
    cargo build --release -p zohara-lock 2>&1 | grep -E -A12 "^(error|warning)|Finished"; test "${PIPESTATUS[0]}" = 0'
podman cp zd-build:/root/target/release/zohara-lock out/zohara-lock

# the desktop shell from this repository, to test it inside the compositor
podman exec zd-build bash -c 'cd /src && export CARGO_TARGET_DIR=/root/target-shell
    cargo build --release -p shell-surface -p zohara-shell --bin zohara-surface-runner --bin zohara-shell 2>&1 | grep -E -A12 "^error|Finished"; test "${PIPESTATUS[0]}" = 0'
podman cp zd-build:/root/target-shell/release/zohara-surface-runner out/zohara-surface-runner
podman cp zd-build:/root/target-shell/release/zohara-shell out/zohara-shell
