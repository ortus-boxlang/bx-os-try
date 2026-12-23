#!/usr/bin/env bash
# Makes a local Docker image of Arch Linux ARM (aarch64) for the arm64 CI runners: the official archlinux image is x86_64 only.
#   scripts/alarm-container.sh [IMAGE_NAME]     (default bxos-alarm:latest; prints the name)
# It imports the Arch Linux ARM root file system tarball, then sets up the pacman keyring once in a container and commits that.
# Used by CI job 7 (packages) and the image job on ubuntu-24.04-arm. On an x86_64 host it works through QEMU user emulation (binfmt), slowly.
# ALARM_TARBALL=PATH uses a tarball already downloaded; CA=PATH trusts a proxy CA while it sets up (not kept in the image).
set -euo pipefail
name="${1:-bxos-alarm:latest}"
url="${ALARM_TARBALL_URL:-http://os.archlinuxarm.org/os/ArchLinuxARM-aarch64-latest.tar.gz}"
tmp="$(mktemp -d)"; trap 'rm -rf "${tmp:?}"' EXIT
tarball="${ALARM_TARBALL:-}"
if [[ -z "$tarball" ]]; then tarball="$tmp/root.tar.gz"; curl -fsSL --retry 3 -o "$tarball" "$url" >&2; fi
docker import --platform linux/arm64 "$tarball" "$name-base" >&2
# the keyring, and a mirror list that pacman can use from a container
docker rm -f bxos-alarm-setup >/dev/null 2>&1 || true
ca=(); [[ -n "${CA:-}" && -f "$CA" ]] && ca=(-v "$CA:/ca.crt:ro")
docker run --platform linux/arm64 --network host -e http_proxy -e https_proxy -e HTTP_PROXY -e HTTPS_PROXY "${ca[@]}" --name bxos-alarm-setup "$name-base" /bin/bash -c '
	set -e
	if [[ -f /ca.crt ]]; then cp /ca.crt /etc/ca-certificates/trust-source/anchors/build-proxy.crt && update-ca-trust; fi
	# pacman 7 drops to a sandbox user with Landlock for downloads, which containers and QEMU user emulation do not always allow
	grep -q "^DisableSandbox" /etc/pacman.conf || sed -i "/^\[options\]/a DisableSandbox" /etc/pacman.conf
	pacman-key --init >/dev/null && pacman-key --populate archlinuxarm >/dev/null
	echo "Server = http://mirror.archlinuxarm.org/\$arch/\$repo" > /etc/pacman.d/mirrorlist
	sed -i "/^NoExtract/d; s/^CheckSpace/#CheckSpace/" /etc/pacman.conf
	pacman -Syu --noconfirm >/dev/null
	gpgconf --homedir /etc/pacman.d/gnupg --kill all || true
	rm -f /etc/ca-certificates/trust-source/anchors/build-proxy.crt; update-ca-trust' >&2
docker commit --change 'CMD ["/bin/bash"]' bxos-alarm-setup "$name" >&2
docker rm bxos-alarm-setup >/dev/null
echo "$name"
