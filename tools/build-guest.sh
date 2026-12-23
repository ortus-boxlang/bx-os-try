#!/usr/bin/env bash
# Compiles bxos-try, the Try BxOS guest binary: the BoxLang sources in src/guest/ plus the native I/O module in src/guest/native/ (MatchBox
# Native Fusion, which needs cargo). The version comes from src/guest/VERSION (pkgver-pkgrel, also read by packaging/bxos-try/PKGBUILD).
#   tools/build-guest.sh OUTPUT            MATCHBOX=/path/to/matchbox overrides the matchbox on PATH
set -euo pipefail
here="$(cd "$(dirname "$0")/../src/guest" && pwd)"
out="${1:?output file}"
mb="${MATCHBOX:-matchbox}"
version="$(tr -d '[:space:]' < "$here/VERSION")"
[[ "$version" =~ ^[0-9][0-9A-Za-z.+_]*-[0-9]+$ ]] || { echo "build: VERSION must be pkgver-pkgrel, not $version" >&2; exit 2; }
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
cp -r "$here/." "$stage/"
rm -f "$stage/VERSION"
sed -i "s/@@VERSION@@/$version/" "$stage/bxtry/util/Version.bx"
# MatchBox generates a cargo project under $TMPDIR/matchbox-fusion/ENTRY/PID-N and builds it with --offline, so on a machine whose cargo cache
# lacks its crates the first build fails: fetch them for that project and build once more
fusion="${TMPDIR:-/tmp}/matchbox-fusion"
if ! (cd "$stage" && "$mb" --target native --output bxos-try Main.bxs); then
	proj="$(ls -td "$fusion"/*/*/ 2>/dev/null | head -1 || true)"
	[[ -n "$proj" && -f "$proj/Cargo.toml" ]] || { echo "build: MatchBox failed and left no cargo project to fetch for" >&2; exit 1; }
	echo "build: fetching the crates of $proj, then building again"
	cargo fetch --manifest-path "$proj/Cargo.toml"
	(cd "$stage" && "$mb" --target native --output bxos-try Main.bxs)
fi
mkdir -p "$(dirname "$out")"
install -m 755 "$stage/bxos-try" "$out"
echo "build: $out ($version, $(uname -m))"
