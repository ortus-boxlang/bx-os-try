#!/usr/bin/env bash
# Puts the QEMU runtime the Windows or macOS installer bundles in src/desktop/app/qemu, from src/desktop/runtime.lock.json.
#   scripts/fetch-runtime.sh [windows-x64|macos-arm64] [--require-stable]   fetch (default platform: this machine's)
#   scripts/fetch-runtime.sh --pin stable|snapshot [PLATFORM...]            rewrite the lock (default: every platform in it)
# A snapshot entry follows the runtime's snapshot channel: its latest.json on S3 names the archive and its SHA-256. A stable entry pins the
# version, URL, SHA-256 and size; a release from main passes --require-stable, which refuses a snapshot entry. The archive is downloaded to
# build/downloads, checked against its SHA-256, listed (no absolute paths, no ..), unpacked to a scratch folder, checked for the files the
# app runs, then moved into place with qemu/.version. Nothing happens when qemu/.version already names the same SHA-256.
# Options: --lock FILE, --dest DIRECTORY, --downloads DIRECTORY. RUNTIME_BASE_URL changes where runtimes are looked up (tests).
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
base_url="${RUNTIME_BASE_URL:-https://downloads.ortussolutions.com/ortussolutions/bxos/try/runtime}"
lock="$root/src/desktop/runtime.lock.json"
dest="$root/src/desktop/app/qemu"
downloads="$root/build/downloads"
require_stable="no"
pin=""
platforms=""

die() { echo "fetch-runtime.sh: $*" >&2; exit 1; }
log() { echo "[fetch-runtime] $*"; }

while (($#)); do
	case "$1" in
		--lock) lock="${2:-}"; shift 2 ;;
		--dest) dest="${2:-}"; shift 2 ;;
		--downloads) downloads="${2:-}"; shift 2 ;;
		--require-stable) require_stable="yes"; shift ;;
		--pin) pin="${2:-}"; shift 2 ;;
		windows-x64 | macos-arm64) platforms="$platforms $1"; shift ;;
		*) die "unknown argument $1 (see the header of this script)" ;;
	esac
done

for tool in curl jq; do command -v "$tool" >/dev/null || die "$tool is needed"; done
[[ -f "$lock" ]] || die "no lock file at $lock"
jq -e '.schema == 1 and (.runtimes | type == "object")' "$lock" >/dev/null || die "$lock is not a schema 1 runtime lock"

# This machine's platform, the default.
this_platform() {
	case "$(uname -s)-$(uname -m)" in
		Darwin-arm64) echo macos-arm64 ;;
		MINGW*-x86_64 | MSYS*-x86_64 | CYGWIN*-x86_64) echo windows-x64 ;;
		*) die "no bundled runtime for $(uname -s) $(uname -m) (Linux uses the system QEMU); name a platform to fetch one anyway" ;;
	esac
}

# The SHA-256 of a file.
sha256() {
	if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

# The runtime's latest.json: { snapshot: {...}, stable: {...} }.
latest() {
	curl -fsSL --retry 3 "$base_url/$1/latest.json" || die "cannot read $base_url/$1/latest.json"
}

# Rewrites the lock: stable pins what the runtime's stable channel names; snapshot follows the snapshot channel.
pin_lock() {
	[[ "$pin" == stable || "$pin" == snapshot ]] || die "--pin takes stable or snapshot"
	[[ -n "$platforms" ]] || platforms="$(jq -r '.runtimes | keys | join(" ")' "$lock")"
	local platform entry next
	next="$(cat "$lock")"
	for platform in $platforms; do
		if [[ "$pin" == snapshot ]]; then
			entry='{"channel":"snapshot"}'
		else
			entry="$(latest "$platform" | jq -c '.stable // empty | {channel: "stable", version, url, sha256, size}')"
			[[ -n "$entry" ]] || die "$platform has no stable runtime release yet"
		fi
		next="$(jq --arg p "$platform" --argjson e "$entry" '.runtimes[$p] = $e' <<< "$next")"
		log "$platform: $(jq -c . <<< "$entry")"
	done
	# tabs, like the other JSON files of the app
	jq --tab . <<< "$next" > "$lock.new" && mv "$lock.new" "$lock"
}

# The entry to fetch: { channel, version, build, url, sha256, size }.
resolve() {
	local platform="$1" entry channel
	entry="$(jq -c --arg p "$platform" '.runtimes[$p] // empty' "$lock")"
	[[ -n "$entry" ]] || die "$lock has no runtime for $platform"
	channel="$(jq -r '.channel' <<< "$entry")"
	case "$channel" in
		snapshot)
			[[ "$require_stable" == no ]] || die "$platform follows the snapshot channel: a release needs a pinned stable runtime (scripts/fetch-runtime.sh --pin stable)"
			entry="$(latest "$platform" | jq -c '.snapshot // empty | {channel: "snapshot", version, build: .build.build_version, url, sha256, size}')"
			[[ -n "$entry" ]] || die "$platform has no snapshot runtime yet"
			;;
		stable) entry="$(jq -c '{channel, version, build: .version, url, sha256, size}' <<< "$entry")" ;;
		*) die "$platform: the channel must be snapshot or stable, not '$channel'" ;;
	esac
	jq -e --arg base "$base_url/$platform/" '(.url | type == "string" and startswith($base)) and (.sha256 | test("^[0-9a-f]{64}$"))
		and (.size | type == "number")' <<< "$entry" >/dev/null || die "$platform: the runtime entry needs a URL under $base_url/$platform/, a SHA-256 and a size: $entry"
	printf '%s' "$entry"
}

# Lists an archive's members, one per line.
members() {
	case "$1" in
		*.zip)
			if command -v unzip >/dev/null; then unzip -Z1 "$1"
			elif [[ -x "${SYSTEMROOT:-C:/Windows}/System32/tar.exe" ]]; then "${SYSTEMROOT:-C:/Windows}/System32/tar.exe" -tf "$1"
			else die "unzip is needed to open $1"; fi
			;;
		*) tar -tzf "$1" ;;
	esac
}

# The targets of an archive's links, one per line (a zip from the runtime builds has none).
link_targets() {
	case "$1" in
		*.zip) ;;
		*) tar -tvzf "$1" | awk '/^l/ { sub(/.* -> /, ""); print }' ;;
	esac
}

# Unpacks an archive into a folder.
unpack() {
	case "$1" in
		*.zip)
			if command -v unzip >/dev/null; then unzip -q "$1" -d "$2"
			else "${SYSTEMROOT:-C:/Windows}/System32/tar.exe" -xf "$1" -C "$2"; fi
			;;
		*) tar -xzf "$1" -C "$2" ;;
	esac
}

fetch() {
	local platform="$1" entry url sha size name archive scratch folder file
	entry="$(resolve "$platform")"
	url="$(jq -r .url <<< "$entry")"
	sha="$(jq -r .sha256 <<< "$entry")"
	size="$(jq -r .size <<< "$entry")"
	if [[ -f "$dest/.version" ]] && [[ "$(jq -r '.sha256 // ""' "$dest/.version" 2>/dev/null)" == "$sha" ]]; then
		log "$platform $(jq -r .build <<< "$entry") is already in $dest"
		return
	fi

	name="${url##*/}"
	archive="$downloads/$name"
	mkdir -p "$downloads"
	if [[ ! -f "$archive" || "$(sha256 "$archive")" != "$sha" ]]; then
		log "download $url"
		curl -fSL --retry 3 -o "$archive.part" "$url" || die "cannot download $url"
		mv "$archive.part" "$archive"
	fi
	[[ "$(wc -c < "$archive" | tr -d ' ')" == "$size" ]] || { rm -f "$archive"; die "$name is not $size bytes"; }
	[[ "$(sha256 "$archive")" == "$sha" ]] || { rm -f "$archive"; die "$name does not match its SHA-256 $sha"; }

	# no member may land outside the folder
	# shellcheck disable=SC1003 # a backslash in a member name
	if members "$archive" | grep -Eq '^/|^[A-Za-z]:|(^|/)\.\.(/|$)|\\'; then die "$name has a member outside its folder"; fi
	if link_targets "$archive" | grep -Eq '^/|(^|/)\.\.(/|$)'; then die "$name has a link that leaves its folder"; fi

	scratch="$(dirname "$dest")/.qemu-unpack-$$"
	rm -rf "$scratch"
	mkdir -p "$scratch"
	trap 'rm -rf "$scratch"' EXIT
	unpack "$archive" "$scratch"
	# the Windows zip is the folder's contents; the macOS archive holds the qemu folder
	folder="$scratch"
	[[ "$platform" == windows-x64 ]] || folder="$scratch/qemu"
	[[ -d "$folder" ]] || die "$name has no qemu folder"
	local link
	while IFS= read -r link; do
		if readlink "$link" | grep -Eq '^/|(^|/)\.\.(/|$)'; then die "$name has a link that leaves its folder: ${link#"$scratch"/}"; fi
	done < <(find "$scratch" -type l)
	case "$platform" in
		windows-x64) set -- qemu-system-x86_64.exe share/edk2-x86_64-code.fd share/edk2-i386-vars.fd ;;
		macos-arm64) set -- bin/qemu-system-aarch64 share/qemu/edk2-aarch64-code.fd ;;
	esac
	for file in "$@"; do [[ -f "$folder/$file" ]] || die "$name has no $file"; done

	jq -n --arg p "$platform" --argjson e "$entry" '{platform: $p, channel: $e.channel, version: $e.version, build: $e.build, url: $e.url, sha256: $e.sha256}' > "$folder/.version"
	rm -rf "$dest"
	mv "$folder" "$dest"
	rm -rf "$scratch"
	trap - EXIT
	log "$platform $(jq -r .build <<< "$entry") is in $dest"
}

if [[ -n "$pin" ]]; then
	pin_lock
	exit 0
fi
[[ -n "$platforms" ]] || platforms="$(this_platform)"
# shellcheck disable=SC2086 # the platform words
set -- $platforms
(($# == 1)) || die "fetch one platform at a time (they share $dest)"
fetch "$1"
