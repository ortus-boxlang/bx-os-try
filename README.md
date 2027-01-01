# Try BxOS

Status: **design.** The guest package (`src/guest`) is built and tested; the app (`src/desktop`) is not started yet. The design is in the BxOS docs: [Try BxOS](https://github.com/ortus-boxlang/bx-os/tree/development/docs/try).

Try BxOS is a desktop app for Windows and macOS that runs the full [BxOS](https://github.com/ortus-boxlang/bx-os) desktop in a fast virtual machine and connects it to your computer: clipboard, files, audio, camera, battery, time zone, keyboard and sign-in. Try BxOS without repartitioning a disk, or use it as your daily Linux desktop next to Windows or macOS.

This repository is the app: one source, built for both systems.

## What you will get

- The full BxOS desktop (Hyprland and Noctalia) in a window or full screen, with GPU-accelerated graphics.
- Copy and paste of text, images and files both ways.
- A shared folder from your computer, under the same name in your BxOS home.
- Host audio, microphone and camera.
- The host's battery in the BxOS bar.
- Keyboard layout, language and time zone that follow the host.
- Touch ID (macOS) or Windows Hello (Windows) for `sudo`, if you turn it on.
- Port forwarding and SSH into the machine.
- Snapshots and rollback from the boot menu (btrfs and snapper).

## Requirements (planned)

| | Windows | macOS |
| --- | --- | --- |
| System | Windows 10 or 11, 64-bit (x86_64) | macOS 15 or newer |
| Hardware | Virtualization turned on in the firmware | Apple Silicon |
| Disk | About 20 GB free | About 20 GB free |

## How it works

```text
Try BxOS app (this repository: Tauri + MatchBox)
├── Interface (Lit): first run, start menu, settings, updates, diagnostics
├── BoxLang core: settings, downloads, manifests, the QEMU command line, update decisions
└── Rust shell: starts and watches QEMU, the bridge ports, the native bridges
    └── QEMU runtime (bx-os-try-windows | bx-os-try-mac)
        └── the VM window
            └── Arch Linux (x86_64 | aarch64) + stock BxOS in full OS mode + bxos-try
```

- **The machine runs stock BxOS.** The image is Arch Linux with BxOS, built each month from a dated package snapshot. Everything the virtual machine needs inside is one package, `bxos-try`. See [guest package](https://github.com/ortus-boxlang/bx-os/blob/development/docs/try/guest-package.md).
- **First boot asks for your account,** in the BxOS installer, then opens the desktop. Keyboard and time zone come from your computer. See [first boot](https://github.com/ortus-boxlang/bx-os/blob/development/docs/try/first-boot.md).
- **The machine updates itself** with `bxos update`, and takes a snapshot first. The app updates itself separately, and brings a newer `bxos-try` with it.

## The repositories

| Repository | Holds |
| --- | --- |
| [`bx-os`](https://github.com/ortus-boxlang/bx-os) | BxOS, the design docs (`docs/try/`) and the image factory (`try/factory/`) |
| **`bx-os-try`** (this one) | The app for both systems, and `bxos-try`, its guest side inside the machine |
| [`bx-os-try-windows`](https://github.com/ortus-boxlang/bx-os-try-windows) | The Windows virtual machine runtime (QEMU, Windows Hypervisor Platform, WINQ-EMU graphics) |
| [`bx-os-try-mac`](https://github.com/ortus-boxlang/bx-os-try-mac) | The macOS virtual machine runtime (QEMU, Apple's Hypervisor framework, patched VirGL) |

## Layout

```text
src/
  guest/              bxos-try, the guest package: BoxLang compiled to one native binary with MatchBox (and a Rust I/O module)
  desktop/            the app (planned): ui/ (Vite + Lit), bx/ (the BoxLang core), app/ (the Rust program, Tauri)
tests/guest/          the guest's .bxs suites, its native test against a fake host, and the one-shot tests
packaging/bxos-try/   the Arch package: PKGBUILD, install hook, and the units, udev rules and scripts it installs
tools/                build-guest.sh, gen-commands.sh (the generated command index)
scripts/              MatchBox download, package and repository builds, formatting and DocBox checks
keys/                 the BxOS package key ([bxos-try] is signed with the same key as [bxos])
```

The app part follows BxLens Desktop, so both apps are built, tested, signed and published the same way.

## The guest package

`bxos-try` is everything the machine needs inside: it reads the host's settings at boot and runs one bridge per host port (clipboard, display, time zone, keyboard, battery, awake, audio devices, camera, open, sudo approval). How it works, its ports and messages: [guest package](https://github.com/ortus-boxlang/bx-os/blob/development/docs/try/guest-package.md).

```bash
scripts/get-matchbox.sh ~/.local/bin/matchbox           # the MatchBox box.json pins
bash tools/gen-commands.sh --check                      # the command index matches the command classes
(cd src/guest && matchbox ../../tests/guest/plumbing_test.bxs)   # also bases, protocol, bridges
bash tools/build-guest.sh dist/bxos-try                 # the native binary (needs cargo)
bash tests/guest/native-test.sh dist/bxos-try
```

CI (`.github/workflows/guest.yml`) runs these on x86_64 and aarch64, builds the package, and publishes the signed `[bxos-try]` pacman repository from `development` and `main` to `https://downloads.ortussolutions.com/ortussolutions/bxos/try/packages/$arch/`. The BxOS image factory adds that repository to Try images, so guests also update with `bxos update`. The version is `src/guest/VERSION`: bump it with every change to the package.

## Develop the app

In `src/desktop`. You need Node 22, Rust, the `matchbox` command line (the same commit as the `matchbox_vm` in `src/desktop/app/Cargo.lock`; the snapshot at `https://downloads.ortussolutions.com/ortussolutions/matchbox/snapshot/` usually is) and, on Linux, the WebKitGTK packages (`libwebkit2gtk-4.1-dev`, see `.github/workflows/desktop.yml`).

```bash
cd src/desktop
npm install
npm run bx:build      # compile the BoxLang core to bx/App.bxb, which the app embeds
npm run tauri dev     # the app, with the interface reloading as you edit
npm run rust:test     # the compiled core through the app's loader, and the QEMU supervisor against a fake QEMU
npx tauri build       # unsigned installers for this system, in app/target/release/bundle
```

The core's own tests run from `src/desktop/bx` with `matchbox ../../../tests/desktop/core_test.bxs`. On Linux with QEMU and OVMF installed, `cd app && xvfb-run -a cargo test -- --ignored real_qemu` starts real QEMU from the core's launch plan. To try the app, choose a Try BxOS disk image in Settings and press Start BxOS.

`npm run dev` alone serves the interface in a browser with a demo backend. CI (`.github/workflows/desktop.yml`) builds and tests Linux (x64, arm64), macOS (arm64) and Windows (x64) and keeps their unsigned installers as artifacts.

## Releases (planned)

CI builds Windows and macOS on their own, signs them (notarization for macOS), and publishes to `https://downloads.ortussolutions.com/ortussolutions/bxos/try/app/` with SHA-256 checksums and update manifests. Two channels: stable (`main`) and snapshot (`development`). The app checks for updates and installs them after checking their signature.

## Plan

The phases, tasks, risks and open questions are in [the plan](https://github.com/ortus-boxlang/bx-os/blob/development/docs/try/plan.md). Windows comes first, then macOS.

## Credits

Try BxOS follows [Try Omarchy](https://github.com/omacom/try-omarchy) and [Try Omarchy for Windows](https://github.com/omacom/try-omarchy-windows), both MIT. Their virtual machine runtimes, patches and bridge designs are the starting point; each component and its license will be listed in `THIRD_PARTY_NOTICES.md`.

## License

Apache License 2.0 (`LICENSE`), the app and the guest package alike. Copyright Ortus Solutions.
