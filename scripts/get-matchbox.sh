#!/usr/bin/env bash
# Provides the MatchBox that compiles BxOS (box.json toolchain.matchbox): the official snapshot build of the MatchBox
# `develop` branch (downloads.ortussolutions.com/ortussolutions/matchbox/snapshot), or, when that is not reachable or
# --from-source is given, a release build of that branch made here.
#   get-matchbox.sh DEST_FILE [--from-source] [--ref REF] [--repo REPO]
# Writes DEST_FILE (executable) and DEST_FILE.info (version, ref, commit, source) and prints one summary line.
# --ref REF / --repo REPO build another branch, tag or full commit id of the MatchBox repo (owner/name on GitHub or an https URL) from
# source instead: only the box.json branch has a published build. Such a build may report another version than box.json: that is a
# warning, not an error (the default path still insists on box.json's version).
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
. "$root/scripts/lib/matchbox-ref.sh"
dest="${1:-}"; shift || true
from_source=0; ref_arg=""; ref_set=0; repo_arg=""; repo_set=0
while (( $# )); do
	case "$1" in
		--from-source) from_source=1; shift ;;
		--ref) [[ $# -ge 2 ]] || { echo "--ref needs a value" >&2; exit 2; }; ref_arg="$2"; ref_set=1; shift 2 ;;
		--ref=*) ref_arg="${1#*=}"; ref_set=1; shift ;;
		--repo) [[ $# -ge 2 ]] || { echo "--repo needs a value" >&2; exit 2; }; repo_arg="$2"; repo_set=1; shift 2 ;;
		--repo=*) repo_arg="${1#*=}"; repo_set=1; shift ;;
		*) echo "unknown argument: $1" >&2; exit 2 ;;
	esac
done
[[ -n "$dest" ]] || { echo "usage: get-matchbox.sh DEST_FILE [--from-source] [--ref REF] [--repo REPO]" >&2; exit 2; }
if (( ref_set )); then mb_valid_ref "$ref_arg" || { printf 'invalid --ref: %q (letters, digits and . _ / @ + - only, no leading dash)\n' "$ref_arg" >&2; exit 2; }; fi
if (( repo_set )); then mb_valid_repo "$repo_arg" || { printf 'invalid --repo: %q (https://host/owner/name or owner/name)\n' "$repo_arg" >&2; exit 2; }; fi
command -v jq >/dev/null || { echo "jq is required" >&2; exit 4; }
manifest="${BXOS_MANIFEST:-$root/box.json}"
want="$(jq -r .toolchain.matchbox.version "$manifest")"
repo="$(jq -r '.toolchain.matchbox.repo // empty' "$manifest")"
ref="$(jq -r '.toolchain.matchbox.ref // empty' "$manifest")"
base="$(jq -r '.toolchain.matchbox.downloads // empty' "$manifest")"
channel="$(jq -r '.toolchain.matchbox.channel // empty' "$manifest")"
# another branch or repo than the manifest's is never published: it is built from source and its version is only warned about
override=0
if (( ref_set )) && [[ "$ref_arg" != "$ref" ]]; then override=1; fi
if (( repo_set )) && [[ "$(mb_repo_key "$(mb_repo_url "$repo_arg")")" != "$(mb_repo_key "$repo")" ]]; then override=1; fi
if (( override )); then
	(( ! repo_set )) || repo="$(mb_repo_url "$repo_arg")"
	(( ! ref_set )) || ref="$ref_arg"
	from_source=1
fi
mkdir -p "$(dirname "$dest")"
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT

finish() {  # FILE SOURCE COMMIT
	chmod 755 "$1"
	local out; out="$("$1" --version 2>&1 | head -n 1)" || true
	if (( override )); then
		[[ "$out" == *"$want"* ]] || echo "warning: the MatchBox built from $ref of $repo reports '${out:-nothing}', box.json wants $want; continuing (the CI jobs compare the version with box.json)" >&2
		want="${out:-unknown}"
	else
		[[ "$out" == *"$want"* ]] || { echo "The MatchBox found reports '${out:-nothing}', box.json wants $want" >&2; return 1; }
	fi
	cp "$1" "$dest.new"; mv -f "$dest.new" "$dest"
	# shell-safe: the file is sourced by the workflow (values contain spaces)
	printf 'version=%q\nref=%q\ncommit=%q\nsource=%q\n' "$want" "$ref" "$3" "$2" > "$dest.info"
	(( ! override )) || printf 'repo=%q\n' "$repo" >> "$dest.info"
	echo "MatchBox $want ($2${3:+, $3}) -> $dest"
}

# The official MatchBox downloads: <base>/<channel>/matchbox-linux-x64 (matchbox-linux-arm64 on aarch64) and <base>/<channel>/version.json, which lists the SHA-256 of
# every file. The snapshot channel is built by MatchBox's own CI on every push to its develop branch, so it is the develop branch
# without building it here. When the channel cannot be reached or its build is not the version box.json wants, the branch is built
# from source below.
if (( ! from_source )) && [[ -n "$base" && -n "$channel" ]]; then
	case "$(uname -m)" in aarch64 | arm64) file="matchbox-linux-arm64" ;; *) file="matchbox-linux-x64" ;; esac
	if curl -fsSL -m 30 -o "$work/version.json" "$base/$channel/version.json" \
		 && curl -fsSL -m 300 -o "$work/matchbox" "$base/$channel/$file"; then
		expected="$(jq -r --arg f "$file" '.artifacts[]? | select(.file == $f) | .sha256' "$work/version.json" | head -n1)"
		actual="$(sha256sum "$work/matchbox" | awk '{print $1}')"
		[[ -n "$expected" && "$expected" == "$actual" ]] || { echo "Checksum mismatch for the downloaded MatchBox" >&2; exit 1; }
		build="$(jq -r '.build_version // empty' "$work/version.json")"; rev="$(jq -r '.revision // empty' "$work/version.json")"
		finish "$work/matchbox" "official $channel ${build:-build}" "${rev:0:7}" && exit 0
		echo "The downloaded MatchBox does not match box.json; building from source instead" >&2
	else
		echo "No MatchBox $channel build at $base; building from source" >&2
	fi
fi

[[ -n "$repo" && -n "$ref" ]] || { echo "box.json has no toolchain.matchbox.repo and ref to build from" >&2; exit 1; }
command -v cargo >/dev/null || { echo "cargo is required to build MatchBox from source" >&2; exit 4; }
mb_git_checkout "$repo" "$ref" "$work/src" || { echo "Could not get $ref of $repo" >&2; exit 4; }
commit="$(git -C "$work/src" rev-parse --short HEAD)"
if (( override )); then locked=(); else locked=(--locked); fi   # a branch under test may have changed its dependencies
( cd "$work/src" && cargo build --release ${locked[@]+"${locked[@]}"} --features bif-tui 2>&1 | tail -n 5 )
finish "$work/src/target/release/matchbox" "built from $ref" "$commit"
