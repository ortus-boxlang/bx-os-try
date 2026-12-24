#!/usr/bin/env bash
# Tests scripts/app-release.sh on a copy of the app's six version files: check, snapshot and release metadata, input checks, the bump and
# its refusals.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
script="$root/scripts/app-release.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
failures=0
sha="0123456789abcdef0123456789abcdef01234567"

check() {
	if [[ "$2" == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected '$3', got '$2'"; failures=$((failures + 1)); fi
}
value() { grep "^$1=" <<< "$2" | cut -d= -f2-; }
code() { "$@" >/dev/null 2>&1 && echo 0 || echo $?; }

for file in app/tauri.conf.json package.json package-lock.json app/Cargo.toml app/Cargo.lock bx/bxtryapp/util/Version.bx; do
	mkdir -p "$work/src/desktop/$(dirname "$file")"
	cp "$root/src/desktop/$file" "$work/src/desktop/$file"
done
current="$(bash "$script" check)"
check "the repository's version files agree" "$([[ "$current" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] && echo yes)" "yes"

out="$(RELEASE_DATE=2026-12-24T00:00:00Z bash "$script" --root "$work" metadata --snapshot --build-id 17 --revision "$sha" --json "$work/v.json")"
check "snapshot version" "$(value version "$out")" "$current-snapshot"
check "snapshot build version" "$(value build_version "$out")" "$current-snapshot+17"
check "snapshot channel and tag" "$(value channel "$out") $(value tag "$out")" "beta app-snapshot"
check "build date" "$(value build_date "$out")" "2026-12-24T00:00:00Z"
check "json is valid and matches" "$(jq -r .build_version "$work/v.json")" "$current-snapshot+17"
out="$(bash "$script" --root "$work" metadata --build-id 18 --revision "$sha")"
check "release version, channel and tag" "$(value version "$out") $(value channel "$out") $(value tag "$out")" "$current stable app-v$current"
check "a non-numeric build ID is refused" "$(code bash "$script" --root "$work" metadata --build-id x --revision "$sha")" "2"
check "a short revision is refused" "$(code bash "$script" --root "$work" metadata --build-id 1 --revision abc)" "2"

next="$(bash "$script" --root "$work" bump --released-version "$current")"
IFS=. read -r major minor _ <<< "$current"
check "bump prints the next minor" "$next" "$major.$((minor + 1)).0"
check "bump moves all seven version entries" "$(bash "$script" --root "$work" check)" "$next"
check "bump leaves no scratch files" "$(find "$work" -name '*.new' | wc -l | tr -d ' ')" "0"
check "the lock still parses" "$(jq -r .version "$work/src/desktop/package-lock.json")" "$next"
check "dependencies keep their versions" "$(diff <(grep -c '"version"' "$root/src/desktop/package-lock.json") <(grep -c '"version"' "$work/src/desktop/package-lock.json") >/dev/null && echo same)" "same"
check "bump refuses when development moved on" "$(code bash "$script" --root "$work" bump --released-version "$current")" "2"

sed -i "s/return \"$next\";/return \"9.9.9\";/" "$work/src/desktop/bx/bxtryapp/util/Version.bx"
check "files that disagree are refused" "$(code bash "$script" --root "$work" check)" "2"
check "and a bump with them" "$(code bash "$script" --root "$work" bump --released-version "$next")" "2"

if ((failures)); then echo "$failures failed"; exit 1; fi
echo "app-release.sh passed"
