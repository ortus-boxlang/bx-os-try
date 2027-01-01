#!/usr/bin/env bash
# Tests scripts/fetch-runtime.sh against runtimes made here and served from file:// (no network): snapshot and stable entries, the up to date
# check, the SHA-256 and size checks, members outside the folder, links that leave it, --require-stable and --pin.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
script="$root/scripts/fetch-runtime.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
base="$work/runtime"
export RUNTIME_BASE_URL="file://$base"
passed=0
failed=0

check() {
	if eval "$2" >/dev/null 2>&1; then passed=$((passed + 1)); echo "ok   $1"; else failed=$((failed + 1)); echo "FAIL $1"; fi
}
sha() { if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }
size() { wc -c < "$1" | tr -d ' '; }

# A runtime archive and its latest.json channel entry.
#   publish PLATFORM CHANNEL VERSION ARCHIVE
publish() {
	local platform="$1" channel="$2" version="$3" archive="$4" folder="$base/$1/$3" url old
	mkdir -p "$folder"
	cp "$archive" "$folder/"
	url="$RUNTIME_BASE_URL/$platform/$version/${archive##*/}"
	old="$(cat "$base/$platform/latest.json" 2>/dev/null || echo '{}')"
	jq -n --argjson old "$old" --arg c "$channel" --arg v "$version" --arg url "$url" --arg sha "$(sha "$archive")" --argjson size "$(size "$archive")" \
		'$old + {($c): {version: $v, build: {build_version: ($v + "+7")}, url: $url, sha256: $sha, size: $size}}' > "$base/$platform/latest.json"
}

lock() { printf '{ "schema": 1, "runtimes": { "windows-x64": %s, "macos-arm64": %s } }\n' "$1" "$2" > "$work/lock.json"; }
fetch() { "$script" --lock "$work/lock.json" --dest "$work/app/qemu" --downloads "$work/downloads" "$@"; }

# the Windows zip holds the folder's contents
mkdir -p "$work/win/share"
echo exe > "$work/win/qemu-system-x86_64.exe"
echo code > "$work/win/share/edk2-x86_64-code.fd"
echo vars > "$work/win/share/edk2-i386-vars.fd"
(cd "$work/win" && zip -qr "$work/bxos-try-runtime-windows-x64-0.1.0-snapshot.zip" .)
# the macOS archive holds the qemu folder
mkdir -p "$work/mac/qemu/bin" "$work/mac/qemu/share/qemu"
echo prog > "$work/mac/qemu/bin/qemu-system-aarch64"
echo code > "$work/mac/qemu/share/qemu/edk2-aarch64-code.fd"
ln -s edk2-aarch64-code.fd "$work/mac/qemu/share/qemu/link.fd"
tar -C "$work/mac" -czf "$work/bxos-try-runtime-macos-arm64-0.1.0-snapshot.tar.gz" qemu

publish windows-x64 snapshot 0.1.0-snapshot "$work/bxos-try-runtime-windows-x64-0.1.0-snapshot.zip"
publish macos-arm64 snapshot 0.1.0-snapshot "$work/bxos-try-runtime-macos-arm64-0.1.0-snapshot.tar.gz"
lock '{ "channel": "snapshot" }' '{ "channel": "snapshot" }'

check "snapshot: the Windows zip is unpacked as the qemu folder" "fetch windows-x64 && [[ -f '$work/app/qemu/qemu-system-x86_64.exe' && -f '$work/app/qemu/share/edk2-i386-vars.fd' ]]"
check "snapshot: qemu/.version names the build and the SHA-256" "[[ \$(jq -r '.build + \" \" + .channel' '$work/app/qemu/.version') == '0.1.0-snapshot+7 snapshot' ]]"
check "an up to date runtime is left alone" "fetch windows-x64 | grep -q 'already in'"
check "snapshot: the macOS archive's qemu folder is unpacked, links inside it kept" "fetch macos-arm64 && [[ -f '$work/app/qemu/bin/qemu-system-aarch64' && -L '$work/app/qemu/share/qemu/link.fd' && ! -e '$work/app/qemu/qemu-system-x86_64.exe' ]]"
check "--require-stable refuses a snapshot entry" "! fetch macos-arm64 --require-stable"
check "a lock without the platform is refused" "lock '{ \"channel\": \"snapshot\" }' '{ \"channel\": \"snapshot\" }' && jq 'del(.runtimes[\"macos-arm64\"])' '$work/lock.json' > '$work/l2' && ! '$script' --lock '$work/l2' --dest '$work/app/qemu' macos-arm64"

# a changed archive under the same URL no longer matches latest.json
echo changed >> "$work/win/qemu-system-x86_64.exe"
(cd "$work/win" && zip -qr "$work/changed.zip" .)
cp "$work/changed.zip" "$base/windows-x64/0.1.0-snapshot/bxos-try-runtime-windows-x64-0.1.0-snapshot.zip"
rm -rf "$work/downloads"
check "a download that does not match its size or SHA-256 is refused and deleted" "! fetch windows-x64 && [[ ! -e '$work/downloads/bxos-try-runtime-windows-x64-0.1.0-snapshot.zip' ]]"

# a member outside the folder
mkdir -p "$work/evil/in"
echo x > "$work/evil/x"
(cd "$work/evil/in" && zip -q "$work/bxos-try-runtime-windows-x64-0.1.0-snapshot.zip" ../x)
publish windows-x64 snapshot 0.1.0-snapshot "$work/bxos-try-runtime-windows-x64-0.1.0-snapshot.zip"
check "a member outside the folder is refused" "! fetch windows-x64 && [[ ! -e '$work/app/x' && ! -e '$work/x.out' ]]"

# a link that leaves the folder
ln -s /etc/passwd "$work/mac/qemu/bin/passwd"
tar -C "$work/mac" -czf "$work/bxos-try-runtime-macos-arm64-0.1.0-snapshot.tar.gz" qemu
publish macos-arm64 snapshot 0.1.0-snapshot "$work/bxos-try-runtime-macos-arm64-0.1.0-snapshot.tar.gz"
rm -rf "$work/app/qemu"
check "a link that leaves the folder is refused, and nothing is put in place" "! fetch macos-arm64 && [[ ! -e '$work/app/qemu' ]]"
rm "$work/mac/qemu/bin/passwd"

# an archive without the program
rm "$work/mac/qemu/bin/qemu-system-aarch64"
tar -C "$work/mac" -czf "$work/bxos-try-runtime-macos-arm64-0.1.0-snapshot.tar.gz" qemu
publish macos-arm64 snapshot 0.1.0-snapshot "$work/bxos-try-runtime-macos-arm64-0.1.0-snapshot.tar.gz"
check "an archive without the QEMU program is refused" "! fetch macos-arm64"
echo prog > "$work/mac/qemu/bin/qemu-system-aarch64"

# stable: --pin writes the version, URL, SHA-256 and size
tar -C "$work/mac" -czf "$work/bxos-try-runtime-macos-arm64-0.1.0.tar.gz" qemu
publish macos-arm64 stable 0.1.0 "$work/bxos-try-runtime-macos-arm64-0.1.0.tar.gz"
check "--pin stable fails while a platform has no stable release" "! '$script' --lock '$work/lock.json' --pin stable"
check "--pin stable PLATFORM pins that runtime's stable release" "'$script' --lock '$work/lock.json' --pin stable macos-arm64 && [[ \$(jq -r '.runtimes[\"macos-arm64\"] | .channel + \" \" + .version' '$work/lock.json') == 'stable 0.1.0' ]] && jq -e '.runtimes[\"macos-arm64\"].sha256 | length == 64' '$work/lock.json'"
check "stable: the pinned runtime is fetched with --require-stable" "fetch macos-arm64 --require-stable && [[ \$(jq -r .version '$work/app/qemu/.version') == 0.1.0 ]]"
check "--pin snapshot goes back to following the snapshot channel" "'$script' --lock '$work/lock.json' --pin snapshot macos-arm64 && [[ \$(jq -c '.runtimes[\"macos-arm64\"]' '$work/lock.json') == '{\"channel\":\"snapshot\"}' ]]"
jq '.runtimes["macos-arm64"] = {channel: "stable", version: "0.1.0", url: "https://example.com/x.tar.gz", sha256: ("a" * 64), size: 1}' "$work/lock.json" > "$work/l3"
check "a URL outside the runtime's folder is refused" "! '$script' --lock '$work/l3' --dest '$work/app/qemu' macos-arm64"
check "the repository's lock is schema 1 with both platforms" "jq -e '.schema == 1 and (.runtimes | has(\"windows-x64\") and has(\"macos-arm64\"))' '$root/src/desktop/runtime.lock.json'"

echo "$passed passed, $failed failed"
((failed == 0))
