#!/usr/bin/env bash
# Lists BoxLang functions and classes that break the DocBox rule in AGENTS.md.
#   scripts/check-docbox.sh [FILE...]    default: every .bx and .bxs file under src/guest, src/desktop/bx, tests/guest and tools
# A named function needs a /** ... */ block right above it with an @param line for every argument. A class needs a block above `class`.
# Prints "file:line: message" for each problem and exits 1 when there is any. Plain bash and awk, like the other scripts here.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
if (( $# )); then files=("$@"); else mapfile -t files < <(git ls-files 'src/guest/*.bx' 'src/guest/*.bxs' 'src/desktop/bx/*.bx' 'src/desktop/bx/*.bxs' 'tests/guest/*.bx' 'tests/guest/*.bxs' 'tools/*.bxs' | sort); fi
bad=0
for f in "${files[@]}"; do
	head -1 "$f" | grep -q '^// GENERATED' && continue
	out="$(awk -v F="$f" '
	function trim(s) { gsub(/^[ \t]+|[ \t]+$/, "", s); return s }
	{ line[NR] = $0 }
	END {
		for (n = 1; n <= NR; n++) {
			s = line[n]
			isclass = (s ~ /^(abstract[ \t]+|final[ \t]+)*(class|interface)([ \t{]|$)/)
			isfunc = (s ~ /^[ \t]*((public|private|remote|package|static|final)[ \t]+)*((any|string|numeric|boolean|struct|array|void|query|function|date)[ \t]+)?function[ \t]+[A-Za-z_][A-Za-z_0-9]*[ \t]*\(/)
			if (!isclass && !isfunc) continue
			# the nearest non-blank line above must end a doc block (annotation lines in between are fine)
			p = n - 1
			while (p > 0 && (line[p] ~ /^[ \t]*$/ || line[p] ~ /^[ \t]*@/)) p--
			if (p < 1 || line[p] !~ /\*\/[ \t]*$/) { printf "%s:%d: %s has no DocBox block\n", F, n, (isclass ? "class" : "function"); continue }
			if (isclass) continue
			# collect the block text
			q = p; block = ""
			while (q > 0) { block = line[q] "\n" block; if (line[q] ~ /\/\*\*/) break; q-- }
			if (block !~ /^[ \t]*\/\*\*/ && block !~ /\n[ \t]*\/\*\*/ && block !~ /^\/\*\*/) { printf "%s:%d: the comment above is not a /** block\n", F, n; continue }
			# the signature may span lines: join until the closing parenthesis
			sig = s; m = n
			while (sig !~ /\)/ && m < NR) { m++; sig = sig " " line[m] }
			sub(/^[^(]*\(/, "", sig); depth = 1; args = ""
			for (i = 1; i <= length(sig); i++) { c = substr(sig, i, 1); if (c == "(") depth++; if (c == ")") { depth--; if (depth == 0) break } args = args c }
			# split on top-level commas, take the argument name (last word before = or the end)
			cnt = 0; d = 0; cur = ""
			for (i = 1; i <= length(args); i++) { c = substr(args, i, 1); if (c ~ /[\(\[\{]/) d++; if (c ~ /[\)\]\}]/) d--; if (c == "," && d == 0) { parts[++cnt] = cur; cur = "" } else cur = cur c }
			if (trim(cur) != "") parts[++cnt] = cur
			for (k = 1; k <= cnt; k++) {
				a = parts[k]; sub(/=.*/, "", a); a = trim(a); nm = a; sub(/.*[ \t]/, "", nm)
				if (nm == "") continue
				if (block !~ ("@param[ \t]+" nm "([ \t]|\n|$)")) printf "%s:%d: no @param for %s\n", F, n, nm
			}
			delete parts
		}
	}' "$f")"
	if [[ -n "$out" ]]; then printf '%s\n' "$out"; bad=1; fi
done
exit $bad
