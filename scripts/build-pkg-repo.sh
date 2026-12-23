#!/usr/bin/env bash
# Builds the [bxos-try] pacman repository folder for one architecture from finished packages:
#   scripts/build-pkg-repo.sh OUTDIR PACKAGE.pkg.tar.zst...
# Writes OUTDIR/bxos-try.db.tar.gz and bxos-try.files.tar.gz (repo-add) and copies the packages in. When the secret BXOS_PKG_SIGNING_KEY (the armored
# private key from bx-os scripts/gen-pkg-key.sh) is set, every package and the database get a .sig and the script prints "signed"; without it
# it prints "unsigned" and warns. A stable publish must refuse the unsigned result (the caller checks the printed mode).
# Publish OUTDIR as https://downloads.ortussolutions.com/ortussolutions/bxos/try/packages/ARCH/ (one folder per architecture). The key is
# the BxOS package key (org secret BXOS_PKG_SIGNING_KEY), so a machine that trusts [bxos] trusts [bxos-try] too.
set -euo pipefail
out="${1:?output folder}"; shift
(( $# )) || { echo "give at least one package file" >&2; exit 2; }
command -v repo-add >/dev/null || { echo "repo-add (pacman) is required" >&2; exit 1; }
mkdir -p "$out"
for pkg in "$@"; do [[ -f "$pkg" ]] || { echo "no such package: $pkg" >&2; exit 2; }; cp -f "$pkg" "$out/"; done
mode=unsigned
if [[ -n "${BXOS_PKG_SIGNING_KEY:-}" ]]; then
	command -v gpg >/dev/null || { echo "gpg is required to sign" >&2; exit 1; }
	umask 077
	home="$(mktemp -d)"; trap 'rm -rf "${home:?}"' EXIT
	export GNUPGHOME="$home"
	printf '%s\n' "$BXOS_PKG_SIGNING_KEY" | gpg --batch --quiet --import
	fpr="$(gpg --batch --with-colons --list-secret-keys | awk -F: '$1 == "fpr" { print $10; exit }')"
	[[ -n "$fpr" ]] || { echo "BXOS_PKG_SIGNING_KEY holds no secret key" >&2; exit 1; }
	if [[ -f "$(dirname "$0")/../keys/bxos-pkg.fpr" && "$(tr -d '[:space:]' < "$(dirname "$0")/../keys/bxos-pkg.fpr")" != "$fpr" ]]; then
		echo "the secret is not the key in keys/bxos-pkg.fpr" >&2; exit 1
	fi
	for pkg in "$@"; do gpg --batch --yes --detach-sign --local-user "$fpr" -o "$out/$(basename "$pkg").sig" "$out/$(basename "$pkg")"; done
	repo-add --sign --key "$fpr" "$out/bxos-try.db.tar.gz" "$@" >&2
	mode=signed
else
	echo "warning: BXOS_PKG_SIGNING_KEY is not set, the repository is UNSIGNED (clients install from it with a warning)" >&2
	repo-add "$out/bxos-try.db.tar.gz" "$@" >&2
fi
echo "$mode"
