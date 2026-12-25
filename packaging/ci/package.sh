#!/bin/sh
# Builds and tests the package as the user `builder` (makepkg refuses root), from the folder this script is in.
# The version is the time of the commit, so a later commit is always an update. The package lands in ./out.
set -eu
cd "$(dirname "$0")/../.."
git config --global --add safe.directory "$PWD"
version="0.1.0.$(date -u -d "@$(git log -1 --format=%ct)" +%Y%m%d%H%M)"
mkdir -p out /home/builder/work
chown -R builder:builder . /home/builder
su builder -c "cd packaging/arch && CARGO_TERM_COLOR=never BUILDDIR=/home/builder/work PKGDEST='$PWD/out' ZOHARA_PKGVER='$version' makepkg -f --nodeps"
rm -f out/*-debug-*
ls -l out
