#!/bin/sh
# Builds the package in the build container (this clone at /src) and copies it to compositor/vm/out/.
set -e
cd "$(dirname "$0")/../.."
mkdir -p compositor/vm/out
podman start zd-build >/dev/null 2>&1 || true
# in a worktree (.worktrees/NAME) that copy is packaged, not the main one
case "$PWD" in */.worktrees/*) SRC=/src/.worktrees/${PWD##*/.worktrees/} ;; *) SRC=/src ;; esac
stamp=$(git log -1 --format=%ct)
version=$(cat VERSION)
release=$(date -u -d "@$stamp" +%Y%m%d%H%M)
# makepkg refuses to run as root; the build happens outside the repository, as a user of its own
podman exec -e ZOHARA_PKGVER="$version" -e ZOHARA_PKGREL="$release" -e SRC="$SRC" zd-build bash -c '
    id builder >/dev/null 2>&1 || useradd -m builder
    rm -rf /tmp/pkg && mkdir -p /tmp/pkg/tree /tmp/pkg/out /tmp/pkg/work
    cd "$SRC" && tar -c --exclude=target --exclude=out compositor packaging crates bins VERSION docs/PRESETS.md Cargo.toml Cargo.lock THIRD-PARTY-LICENSES.md | tar -x -C /tmp/pkg/tree
    cp -r /root/.cargo /tmp/pkg/cargo 2>/dev/null; cp -r /root/.rustup /tmp/pkg/rustup 2>/dev/null
    chown -R builder /tmp/pkg
    cd /tmp/pkg/tree/packaging/arch
    su builder -c "CARGO_HOME=/tmp/pkg/cargo BUILDDIR=/tmp/pkg/work PKGDEST=/tmp/pkg/out ZOHARA_PKGVER=$ZOHARA_PKGVER ZOHARA_PKGREL=$ZOHARA_PKGREL makepkg -f --nodeps 2>&1" | tail -30
    ls /tmp/pkg/out'
rm -f compositor/vm/out/zohara-compositor-*.pkg.tar.zst
podman exec zd-build bash -c 'ls /tmp/pkg/out/zohara-compositor-[0-9]*.pkg.tar.zst' | while read -r p; do podman cp "zd-build:$p" compositor/vm/out/; done
ls compositor/vm/out/zohara-compositor-*.pkg.tar.zst
