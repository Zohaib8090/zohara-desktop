#!/bin/sh
# Prepares a fresh Arch container to build the package: the packages of the day that Zohara computers are held to
# (zohara-pipeline's approved_date), so that the programs link against the libraries people really have.
# Run as root. setup.sh YYYY/MM/DD uses that day instead.
set -eu
D=${1:-$(curl -fsSL https://raw.githubusercontent.com/Zohaib8090/zohara-pipeline/main/manifest.json | sed -n 's/.*"approved_date": *"\([0-9/]*\)".*/\1/p')}
case "$D" in 20[0-9][0-9]/[01][0-9]/[0-3][0-9]) ;; *) echo "::error::no approved date"; exit 1 ;; esac
echo "Building against Arch as of $D"
echo "Server = https://archive.archlinux.org/repos/$D/\$repo/os/\$arch" > /etc/pacman.d/mirrorlist
# the archive is often slow: try again, pacman keeps the files it already has
retry() { n=0; until "$@"; do n=$((n + 1)); [ "$n" -ge 5 ] && return 1; echo "::warning::download failed, trying again ($n/5)"; sleep 20; done; }
retry pacman -Syyuu --noconfirm
retry pacman -S --noconfirm --needed base-devel git rust pkgconf gtk4 gtk4-layer-shell libinput libxkbcommon libglvnd mesa pam \
    seatd systemd-libs wayland libpulse kconfig glib2 dbus wl-clipboard python
id builder >/dev/null 2>&1 || useradd -m builder
