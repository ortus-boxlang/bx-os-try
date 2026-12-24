#!/usr/bin/env bash
# Try BxOS app release versions, the same flow as BxOS and the runtimes: the app's base version (0.1.0) is in six places, kept equal;
# development builds 0.1.0-snapshot+BUILD for the beta channel, a merge to main releases 0.1.0 on the stable channel with tag app-v0.1.0,
# then development moves to the next minor (0.2.0). The guest package has its own lifecycle in this repository, hence the app- tags.
#   scripts/app-release.sh check                                                          every version file agrees; prints the version
#   scripts/app-release.sh metadata [--snapshot] --build-id N --revision SHA [--json FILE]   key=value lines for $GITHUB_OUTPUT
#   scripts/app-release.sh bump --released-version X.Y.Z                                     every version file moves to the next minor
# --root DIRECTORY (default: the repository) is where src/desktop is.
# The installers keep the plain X.Y.Z (Windows Installer versions are numbers only); the snapshot's name and its build show in the
# release's file names and notes.
# shellcheck disable=SC2016 # the single-quoted strings are awk programs
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"

die() { echo "app-release.sh: $*" >&2; exit 2; }

# The version each file holds, one "file version" line each. awk, not sed: BSD sed (macOS) has no \t.
versions() {
	local desktop="$root/src/desktop"
	printf 'app/tauri.conf.json %s\n' "$(awk '/^\t"version": "/ { gsub(/.*: "|",$/, ""); print; exit }' "$desktop/app/tauri.conf.json")"
	printf 'package.json %s\n' "$(awk '/^\t"version": "/ { gsub(/.*: "|",$/, ""); print; exit }' "$desktop/package.json")"
	printf 'package-lock.json %s\n' "$(awk '/^\t"version": "/ { gsub(/.*: "|",$/, ""); print; exit }' "$desktop/package-lock.json")"
	printf 'package-lock.json(packages) %s\n' "$(awk '/^\t\t"": \{$/ { inside = 1 } inside && /^\t\t\t"version": / { gsub(/.*: "|",$/, ""); print; exit }' "$desktop/package-lock.json")"
	printf 'app/Cargo.toml %s\n' "$(awk '/^version = "/ { gsub(/^version = "|"$/, ""); print; exit }' "$desktop/app/Cargo.toml")"
	printf 'app/Cargo.lock %s\n' "$(awk '/^name = "try-bxos"$/ { getline; gsub(/^version = "|"$/, ""); print; exit }' "$desktop/app/Cargo.lock")"
	printf 'bx/bxtryapp/util/Version.bx %s\n' "$(awk '/return "/ { sub(/.*return "/, ""); sub(/".*/, ""); print; exit }' "$desktop/bx/bxtryapp/util/Version.bx")"
}

# The base version, when every file agrees on one MAJOR.MINOR.PATCH.
read_version() {
	local lines version
	lines="$(versions)"
	version="$(head -1 <<< "$lines" | cut -d' ' -f2)"
	[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "app/tauri.conf.json must hold a base MAJOR.MINOR.PATCH version, not '$version'"
	if [[ "$(cut -d' ' -f2 <<< "$lines" | sort -u)" != "$version" ]]; then
		die "the app's version files disagree:
$lines"
	fi
	printf '%s' "$version"
}

# Rewrites one file through awk (the same on Linux, macOS and Git Bash).
#   rewrite FILE AWK_PROGRAM OLD NEW
rewrite() {
	awk -v old="$3" -v new="$4" "$2" "$1" > "$1.new" && mv "$1.new" "$1"
}

# Writes a version into every file.
write_version() {
	local old="$1" new="$2" desktop="$root/src/desktop" file
	for file in app/tauri.conf.json package.json; do
		rewrite "$desktop/$file" '!done && $0 == "\t\"version\": \"" old "\"," { $0 = "\t\"version\": \"" new "\","; done = 1 } { print }' "$old" "$new"
	done
	rewrite "$desktop/package-lock.json" '
		!top && $0 == "\t\"version\": \"" old "\"," { $0 = "\t\"version\": \"" new "\","; top = 1 }
		/^\t\t"": \{$/ { inside = 1 }
		inside && $0 == "\t\t\t\"version\": \"" old "\"," { $0 = "\t\t\t\"version\": \"" new "\","; inside = 0 }
		{ print }' "$old" "$new"
	rewrite "$desktop/app/Cargo.toml" '!done && $0 == "version = \"" old "\"" { $0 = "version = \"" new "\""; done = 1 } { print }' "$old" "$new"
	rewrite "$desktop/app/Cargo.lock" 'found && $0 == "version = \"" old "\"" { $0 = "version = \"" new "\"" } { found = ($0 == "name = \"try-bxos\"") } { print }' "$old" "$new"
	rewrite "$desktop/bx/bxtryapp/util/Version.bx" '{ i = index($0, "return \"" old "\";"); if (i) $0 = substr($0, 1, i - 1) "return \"" new "\";" substr($0, i + length(old) + 10) } { print }' "$old" "$new"
}

# The version after a release: the next minor.
next_minor() {
	local major minor
	IFS=. read -r major minor _ <<< "$1"
	printf '%s.%s.0' "$major" "$((minor + 1))"
}

metadata() {
	local snapshot="no" build_id="" revision="" json=""
	while (($#)); do
		case "$1" in
			--snapshot) snapshot="yes"; shift ;;
			--build-id) build_id="${2:-}"; shift 2 ;;
			--revision) revision="${2:-}"; shift 2 ;;
			--json) json="${2:-}"; shift 2 ;;
			*) die "metadata: unknown option $1" ;;
		esac
	done
	[[ "$build_id" =~ ^[0-9]+$ ]] || die "the build ID must be numeric"
	[[ "$revision" =~ ^[a-f0-9]{40}$ ]] || die "the revision must be a full Git commit SHA"
	local base version channel tag
	base="$(read_version)"
	if [[ "$snapshot" == "yes" ]]; then version="$base-snapshot"; channel="beta"; tag="app-snapshot"; else version="$base"; channel="stable"; tag="app-v$base"; fi
	local lines=(
		"base_version=$base"
		"version=$version"
		"build_version=$version+$build_id"
		"build_id=$build_id"
		"build_date=${RELEASE_DATE:-$(date -u +%Y-%m-%dT%H:%M:%SZ)}"
		"revision=$revision"
		"commit=${revision:0:7}"
		"channel=$channel"
		"tag=$tag"
		"next_version=$(next_minor "$base")"
	)
	if [[ -n "$json" ]]; then
		local line key value first="yes"
		{
			printf '{\n'
			for line in "${lines[@]}"; do
				key="${line%%=*}"; value="${line#*=}"
				[[ "$first" == "yes" ]] || printf ',\n'
				first="no"
				printf '  "%s": "%s"' "$key" "$value"
			done
			printf '\n}\n'
		} > "$json"
	fi
	printf '%s\n' "${lines[@]}"
}

# Moves every version file to the next minor after a release; refuses when development already moved on.
bump() {
	local released=""
	while (($#)); do
		case "$1" in
			--released-version) released="${2:-}"; shift 2 ;;
			*) die "bump: unknown option $1" ;;
		esac
	done
	[[ -n "$released" ]] || die "bump needs --released-version"
	local current next
	current="$(read_version)"
	[[ "$current" == "$released" ]] || die "development is at $current, not the released version $released; refusing to overwrite its version"
	next="$(next_minor "$current")"
	write_version "$current" "$next"
	[[ "$(read_version)" == "$next" ]] || die "not every version file moved to $next"
	printf '%s\n' "$next"
}

args=()
while (($#)); do
	case "$1" in
		--root) root="${2:-}"; shift 2 ;;
		*) args+=("$1"); shift ;;
	esac
done
set -- "${args[@]+"${args[@]}"}"
command="${1:-}"
shift || true
case "$command" in
	check) read_version; echo ;;
	metadata) metadata "$@" ;;
	bump) bump "$@" ;;
	*) die "usage: scripts/app-release.sh check|metadata|bump [options] (see the header)" ;;
esac
