#!/usr/bin/env bash
# Builds the bxos-try package for the CPU it runs on, as root in a clean Arch (x86_64) or Arch Linux ARM (aarch64) container:
#   scripts/build-package.sh OUTDIR
# The binary must already be at dist/bxos-try-CPU (the guest workflow puts it there; tools/build-guest.sh makes it). makepkg runs as a
# throwaway "builder" user, after root installs what the PKGBUILD depends on. The .pkg.tar.zst lands in OUTDIR; scripts/build-pkg-repo.sh
# turns it into the [bxos-try] repository folder. The same approach as bx-os scripts/build-packages.sh.
set -euo pipefail
out="${1:?output folder}"
root="$(cd "$(dirname "$0")/.." && pwd)"
cpu="$(uname -m)"
[[ -x "$root/dist/bxos-try-$cpu" ]] || { echo "no binary at dist/bxos-try-$cpu (tools/build-guest.sh makes it)" >&2; exit 2; }
mkdir -p "$out"; out="$(cd "$out" && pwd)"
pacman -Syu --noconfirm --needed base-devel git sudo >/dev/null
id -u builder >/dev/null 2>&1 || useradd -m builder
work=/home/builder/src; rm -rf "$work"; cp -r "$root" "$work"; chown -R builder "$work"
dest=/home/builder/out; rm -rf "$dest"; install -d -o builder "$dest"
dir="$work/packaging/bxos-try"
# what the PKGBUILD depends on, installed as root from the repositories
list="$(su builder -c "cd '$dir' && makepkg --printsrcinfo" | awk -F' = ' '/^\t(make)?depends = / { sub(/[<>=].*/, "", $2); print $2 }' | sort -u)"
[[ -z "$list" ]] || pacman -S --noconfirm --needed $list >/dev/null
su builder -c "cd '$dir' && PKGDEST='$dest' PKGEXT=.pkg.tar.zst makepkg -f --noconfirm --nodeps"
rm -f "$dest"/*-debug-*.pkg.tar.zst
cp -f "$dest"/*.pkg.tar.zst "$out/"
ls -l "$out"
