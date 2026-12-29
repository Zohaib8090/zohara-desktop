#!/bin/sh
# Builds zohara-session in the build container and copies it to vm/out/. The container `zd-build` has this clone at /src.
# In a worktree (.worktrees/NAME) that copy is built. One build at a time: they share the target folders.
set -e
cd "$(dirname "$0")"
mkdir -p out
exec 9>"${XDG_RUNTIME_DIR:-/tmp}/zohara-desktop-build.lock"; flock 9
case "$PWD" in */.worktrees/*) W=${PWD#*/.worktrees/}; SRC=/src/.worktrees/${W%%/*} ;; *) SRC=/src ;; esac
podman start zd-build >/dev/null 2>&1 || true
# the target folders are shared by every copy, and cargo goes by the files' times alone: without this, a crate another
# copy built later than this one's sources were changed is taken as fresh, and its code ends up in this copy's programs
podman exec -e SRC=$SRC zd-build bash -c 'find $SRC -name .worktrees -prune -o -name target -prune -o \( -name "*.rs" -o -name Cargo.toml \) -print0 | xargs -0 touch'
podman exec -e SRC=$SRC zd-build bash -c 'cd $SRC/compositor && export CARGO_TARGET_DIR=/root/target
    nice cargo build -j 6 --release --features drm,nested --bin zohara-session 2>&1 | grep -E -A12 "^(error|warning)|Finished"; test "${PIPESTATUS[0]}" = 0'
podman cp zd-build:/root/target/release/zohara-session out/zohara-session

podman exec -e SRC=$SRC zd-build bash -c 'cd $SRC/compositor && export CARGO_TARGET_DIR=/root/target
    nice cargo build -j 6 --release -p zohara-lock 2>&1 | grep -E -A12 "^(error|warning)|Finished"; test "${PIPESTATUS[0]}" = 0'
podman cp zd-build:/root/target/release/zohara-lock out/zohara-lock

# the recorder of screen recordings, started by the compositor
podman exec -e SRC=$SRC zd-build bash -c 'cd $SRC/compositor && export CARGO_TARGET_DIR=/root/target
    nice cargo build -j 6 --release -p zohara-record 2>&1 | grep -E -A12 "^(error|warning)|Finished"; test "${PIPESTATUS[0]}" = 0'
podman cp zd-build:/root/target/release/zohara-record out/zohara-record

# the desktop shell from this repository, to test it inside the compositor
podman exec -e SRC=$SRC zd-build bash -c 'cd $SRC && export CARGO_TARGET_DIR=/root/target-shell
    nice cargo build -j 6 --release -p shell-surface -p zohara-shell --bin zohara-surface-runner --bin zohara-shell 2>&1 | grep -E -A12 "^error|Finished"; test "${PIPESTATUS[0]}" = 0'
podman cp zd-build:/root/target-shell/release/zohara-surface-runner out/zohara-surface-runner
podman cp zd-build:/root/target-shell/release/zohara-shell out/zohara-shell
