#!/usr/bin/env bash
# The bxos-try bash one-shots (packaging/bxos-try/files/usr/lib/bxos-try) with every system command faked: grow-root, shared-folder, ssh and
# folder-link. Each fake logs its arguments to $LOG.
#   tests/guest/oneshots-test.sh
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
lib="$here/packaging/bxos-try/files/usr/lib/bxos-try"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
fail() { echo "FAIL: $*" >&2; exit 1; }
ok() { echo "ok   $*"; }
stub() { mkdir -p "$tmp/bin"; printf '#!/usr/bin/env bash\n%s\n' "$2" > "$tmp/bin/$1"; chmod +x "$tmp/bin/$1"; }
export LOG="$tmp/log" PATH="$tmp/bin:$PATH" BXOS_TRY="$tmp/bin/bxos-try"
# bxos-try host get KEY answers from $tmp/host.env (KEY=VALUE lines)
stub bxos-try '[[ "$1 $2" == "host get" ]] || exit 2; v="$(grep "^$3=" "$TMPDIR_HOST/host.env" | cut -d= -f2-)"; [[ -n "$v" ]] || exit 1; echo "$v"'
export TMPDIR_HOST="$tmp"
for c in mount mkdir sfdisk partx btrfs systemctl firewall-cmd; do stub "$c" "echo \"$c \$*\" >> \"\$LOG\""; done
run() { : > "$LOG"; "$@" > "$tmp/out" 2>&1; }

# ---- shared-folder ----
: > "$tmp/host.env"
stub mountpoint 'exit 1'
run bash "$lib/shared-folder"
grep -q 'shares no folder' "$tmp/out" && ! grep -q '^mount' "$LOG" || fail "shared-folder without a folder mounts nothing"
ok "shared-folder: no folder, no mount"
echo "shared_folder=Work" > "$tmp/host.env"
BXOS_TRY_SHARE="$tmp/mnt" run bash "$lib/shared-folder"
grep -q "^mount -t 9p -o trans=virtio,version=9p2000.L,msize=262144,cache=mmap,nodev,nosuid bxostry.share $tmp/mnt" "$LOG" || fail "shared-folder mounts 9p: $(cat "$LOG")"
ok "shared-folder: mounts the share with nodev,nosuid"
stub mountpoint 'exit 0'
BXOS_TRY_SHARE="$tmp/mnt" run bash "$lib/shared-folder"
! grep -q '^mount' "$LOG" || fail "shared-folder mounts twice"
ok "shared-folder: already mounted, nothing to do"

# ---- ssh ----
echo "ssh=0" > "$tmp/host.env"
run bash "$lib/ssh"
! grep -q 'systemctl start' "$LOG" || fail "ssh=0 starts sshd"
ok "ssh: not asked, not started"
echo "ssh=1" > "$tmp/host.env"
stub systemctl 'echo "systemctl $*" >> "$LOG"; [[ "$1" == is-active ]] && exit 0; exit 0'
run bash "$lib/ssh"
grep -q '^systemctl start sshd.service' "$LOG" && grep -q '^firewall-cmd -q --add-service=ssh' "$LOG" || fail "ssh=1: $(cat "$LOG")"
! grep -q 'enable' "$LOG" || fail "ssh enables something"
! grep -q -- '--permanent' "$LOG" || fail "ssh changes the firewall for good"
ok "ssh: started and opened for this boot only"
stub systemctl 'echo "systemctl $*" >> "$LOG"; [[ "$1" == cat ]] && exit 1; exit 0'
code=0; run bash "$lib/ssh" || code=$?
[[ $code == 1 ]] && grep -q 'openssh is not installed' "$tmp/out" || fail "ssh without openssh says so"
ok "ssh: without openssh it says so"

# ---- folder-link ----
export HOME="$tmp/home"; mkdir -p "$HOME"
echo "shared_folder=Work" > "$tmp/host.env"
BXOS_TRY_SHARE="$tmp/mnt" run bash "$lib/folder-link"
[[ "$(readlink "$HOME/Work")" == "$tmp/mnt" ]] || fail "folder-link makes ~/Work"
ok "folder-link: ~/Work points at the share"
BXOS_TRY_SHARE="$tmp/mnt" run bash "$lib/folder-link"
grep -q 'already there' "$tmp/out" || fail "folder-link twice"
ok "folder-link: a second run keeps it"
echo "shared_folder=Docs" > "$tmp/host.env"; mkdir "$HOME/Docs"
BXOS_TRY_SHARE="$tmp/mnt" run bash "$lib/folder-link"
[[ -d "$HOME/Docs" && ! -L "$HOME/Docs" ]] && grep -q 'left alone' "$tmp/out" || fail "folder-link replaces a real folder"
ok "folder-link: an existing folder is left alone"
echo "shared_folder=../etc" > "$tmp/host.env"
code=0; BXOS_TRY_SHARE="$tmp/mnt" run bash "$lib/folder-link" || code=$?
[[ $code == 1 ]] || fail "folder-link takes a name with a slash"
ok "folder-link: a name with a slash is refused"

# ---- grow-root ----
dev="$tmp/dev"; mkdir -p "$dev" "$tmp/sys"
stub findmnt "echo '/dev/vda2[/@]'"
stub lsblk "echo vda"
# the script checks the partition and disk are block devices: fake them with test -b by pointing at real block-like names is not possible,
# so run it on a copy that takes the device paths from the environment
sed -e 's#\[\[ -b "\$part" \]\]#[[ -n "$part" ]]#' -e 's#\[\[ -b "\$disk" \&\& #[[ -n "$disk" \&\& #' -e "s#/sys/class/block#$tmp/sys#" "$lib/grow-root" > "$tmp/grow-root"
mkdir -p "$tmp/sys/vda2"; echo 2 > "$tmp/sys/vda2/partition"
stub sfdisk 'echo "sfdisk $*" >> "$LOG"; if [[ "$1" == -l ]]; then echo Device; echo /dev/vda1; echo /dev/vda2; elif [[ "$1" == -F ]]; then echo "Unpartitioned space /dev/vda: 10 GiB, 10737418240 bytes, 20971520 sectors"; echo "Start End Sectors Size"; echo "41943040 62914559 20971520 10G"; elif [[ " $* " == *" -N "* ]]; then cat > /dev/null; fi'
run bash "$tmp/grow-root"
grep -q '^sfdisk -q --no-reread --no-tell-kernel -N 2 /dev/vda' "$LOG" && grep -q '^partx -u -n 2 /dev/vda' "$LOG" && grep -q '^btrfs filesystem resize max /' "$LOG" || fail "grow-root grows: $(cat "$LOG")"
grep -q 'grown by 10240 MiB' "$tmp/out" || fail "grow-root says how much: $(cat "$tmp/out")"
ok "grow-root: grows the last partition and btrfs"
stub sfdisk 'echo "sfdisk $*" >> "$LOG"; if [[ "$1" == -l ]]; then echo Device; echo /dev/vda2; elif [[ "$1" == -F ]]; then echo "Start End Sectors Size"; echo "2048 4095 2048 1M"; fi'
run bash "$tmp/grow-root"
! grep -q -- '-N 2' "$LOG" && ! grep -q '^btrfs' "$LOG" || fail "grow-root grows without room"
ok "grow-root: alignment slack is not room"
stub sfdisk 'echo "sfdisk $*" >> "$LOG"; if [[ "$1" == -l ]]; then echo Device; echo /dev/vda2; echo /dev/vda3; fi'
run bash "$tmp/grow-root"
grep -q 'not the last partition' "$tmp/out" || fail "grow-root with a partition after root"
ok "grow-root: a partition after root stops it"
echo "bxos-try one-shots passed"
