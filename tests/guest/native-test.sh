#!/usr/bin/env bash
# The compiled bxos-try against a fake host on a unix socket (OpenBSD nc), so the native I/O module is exercised for real: the port
# handshake, a report, a local request through a bridge's socket, and the commands that need no host.
#   tests/guest/native-test.sh path/to/bxos-try
set -euo pipefail
bin="$(realpath "${1:?the bxos-try binary}")"
tmp="$(mktemp -d)"
pids=()
cleanup() { for p in "${pids[@]}"; do kill "$p" 2>/dev/null || true; done; rm -rf "$tmp"; }
trap cleanup EXIT
fail() { echo "FAIL: $*" >&2; exit 1; }
ok() { echo "ok   $*"; }
command -v nc >/dev/null || fail "nc (OpenBSD netcat) is needed"

# ---- commands without a host ----
"$bin" version | grep -q '^bxos-try [0-9]' || fail "version"
ok "version"
code=0; "$bin" nope >/dev/null 2>&1 || code=$?
[[ $code == 2 ]] || fail "an unknown command exits 2 (got $code)"
ok "unknown command exits 2"
printf 'bxostry.host=macos bxostry.timezone=Europe/Madrid bxostry.ssh=7\n' > "$tmp/cred"
BXOS_TRY_HOST_FILE="$tmp/host.json" "$bin" host --from="$tmp/cred" >/dev/null
grep -q '"timezone":"Europe/Madrid"' "$tmp/host.json" || fail "host --from writes host.json: $(cat "$tmp/host.json")"
grep -q '"rejected":\["ssh"\]' "$tmp/host.json" || fail "host rejects ssh=7: $(cat "$tmp/host.json")"
[[ "$(BXOS_TRY_HOST_FILE="$tmp/host.json" "$bin" host get timezone)" == Europe/Madrid ]] || fail "host get"
ok "host --from and host get"
"$bin" status --json | grep -q '"kernel"' || fail "status --json"
ok "status --json"

# start_host NAME: a fake host listening on $tmp/NAME.sock; its output and input are HOST[0] and HOST[1]
start_host() {
	if [[ -n "${host_pid:-}" ]]; then kill "$host_pid" 2>/dev/null || true; wait "$host_pid" 2>/dev/null || true; fi
	rm -f "$tmp/$1.sock"
	coproc HOST { exec nc -lU "$tmp/$1.sock" 2>/dev/null; }
	host_pid="$HOST_PID"; pids+=("$host_pid")
	for _ in $(seq 1 50); do [[ -S "$tmp/$1.sock" ]] && return 0; sleep 0.1; done
	fail "the fake host did not listen"
}
# expect TYPE: the next line from the guest has "type":"TYPE"; it is left in $line
expect() {
	IFS= read -r -t 10 -u "${HOST[0]}" line || fail "no $1 message from the guest"
	[[ "$line" == *"\"type\":\"$1\""* ]] || fail "expected $1, got: $line"
}

# ---- the status bridge: hello both ways, then the report ----
start_host status
"$bin" bridge status --port="unix:$tmp/status.sock" >"$tmp/status.log" 2>&1 & pids+=($!)
expect hello
[[ "$line" == *'"side":"guest"'* && "$line" == *'"status":[1]'* ]] || fail "the guest's hello: $line"
ok "the guest says hello first"
printf '%s\n' '{"v":1,"type":"hello","side":"host","protocols":{"status":[1]}}' >&"${HOST[1]}"
expect status
[[ "$line" == *'"kernel":{'* ]] || fail "the status report: $line"
ok "the status report follows the host's hello"

# ---- the open bridge: a local request goes to the host ----
export XDG_RUNTIME_DIR="$tmp/run"; mkdir -p "$XDG_RUNTIME_DIR/bxos-try"
start_host open
"$bin" bridge open --port="unix:$tmp/open.sock" >"$tmp/open.log" 2>&1 & pids+=($!)
expect hello
printf '%s\n' '{"v":1,"type":"hello","side":"host","protocols":{"open":[1]}}' >&"${HOST[1]}"
for _ in $(seq 1 50); do [[ -S "$XDG_RUNTIME_DIR/bxos-try/open.sock" ]] && break; sleep 0.1; done
out="$("$bin" open https://boxlang.io)" || fail "bxos-try open: $out"
expect open
[[ "$line" == *'"url":"https://boxlang.io"'* ]] || fail "the open message: $line"
ok "bxos-try open reaches the host through the bridge"
code=0; "$bin" open 'javascript:alert(1)' >/dev/null 2>&1 || code=$?
[[ $code == 2 ]] || fail "a javascript: link is refused as a usage error (exit $code)"
ok "a javascript: link is refused"

# ---- framing: a payload larger than allowed closes the port, the bridge opens it again ----
printf '%s\n' '{"v":1,"type":"open","bytes":5}' >&"${HOST[1]}"
for _ in $(seq 1 50); do kill -0 "$host_pid" 2>/dev/null || break; sleep 0.1; done
kill -0 "$host_pid" 2>/dev/null && fail "the guest kept the port open after a payload it does not allow"
start_host open
expect hello
ok "a refused payload closes the port and the bridge comes back"
# ---- sudo approval: auth pam asks the host and follows its answer ----
for answer in true false; do
	start_host auth
	PAM_TYPE=auth PAM_USER=sam PAM_SERVICE=sudo "$bin" auth pam --port="unix:$tmp/auth.sock" & apid=$!; pids+=($apid)
	expect hello
	printf '%s\n' '{"v":1,"type":"hello","side":"host","protocols":{"auth":[1]}}' >&"${HOST[1]}"
	expect request
	[[ "$line" == *'"user":"sam"'* && "$line" == *'"service":"sudo"'* ]] || fail "the auth request: $line"
	id="$(sed -n 's/.*"id":"\([0-9a-f]*\)".*/\1/p' <<<"$line")"
	printf '{"v":1,"type":"result","id":"%s","ok":%s}\n' "$id" "$answer" >&"${HOST[1]}"
	code=0; wait "$apid" || code=$?
	if [[ $answer == true ]]; then [[ $code == 0 ]] || fail "an approved sudo exits 0 (got $code)"; else [[ $code == 1 ]] || fail "a refused sudo exits 1 (got $code)"; fi
done
ok "auth pam: approved exits 0, refused exits 1"
echo "bxos-try native passed"
