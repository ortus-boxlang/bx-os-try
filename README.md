# Try BxOS

Status: **design.** Nothing is built yet. The design is in the BxOS docs: [Try BxOS](https://github.com/ortus-boxlang/bx-os/tree/development/docs/try).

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
| [`bx-os`](https://github.com/ortus-boxlang/bx-os) | BxOS, the design docs (`docs/try/`), the guest package (`try/guest/`) and the image factory (`try/factory/`) |
| **`bx-os-try`** (this one) | The app for both systems |
| [`bx-os-try-windows`](https://github.com/ortus-boxlang/bx-os-try-windows) | The Windows virtual machine runtime (QEMU, Windows Hypervisor Platform, WINQ-EMU graphics) |
| [`bx-os-try-mac`](https://github.com/ortus-boxlang/bx-os-try-mac) | The macOS virtual machine runtime (QEMU, Apple's Hypervisor framework, patched VirGL) |

## Layout (planned)

It follows BxLens Desktop, so both apps are built, tested, signed and published the same way.

```text
ui/                 Vite + Lit interface
bx/                 the BoxLang core, compiled to bytecode and embedded
src-tauri/          the Rust shell: QEMU supervisor, QMP, bridge ports, native bridges
tests/              TestBox and bx-playwright specs, the MatchBox runtime script
runtime.lock.json   the runtime version for each system
docs/               how the app works, for contributors
manual/             the user guide
```

## Develop (planned)

You will need Node 22, Rust, the `matchbox` command line (the same build as the `matchbox_vm` in `src-tauri/Cargo.lock`) and, on Linux, the WebKitGTK packages.

```bash
npm install
npm run bx:build      # compile the BoxLang core to bytecode
npm run tauri dev
npm test              # TestBox and bx-playwright specs
npm run rust:test     # the Rust shell
```

## Releases (planned)

CI builds Windows and macOS on their own, signs them (notarization for macOS), and publishes to `https://downloads.ortussolutions.com/ortussolutions/bxos/try/app/` with SHA-256 checksums and update manifests. Two channels: stable (`main`) and beta (`development`). The app checks for updates and installs them after checking their signature.

## Plan

The phases, tasks, risks and open questions are in [the plan](https://github.com/ortus-boxlang/bx-os/blob/development/docs/try/plan.md). Windows comes first, then macOS.

## Credits

Try BxOS follows [Try Omarchy](https://github.com/omacom/try-omarchy) and [Try Omarchy for Windows](https://github.com/omacom/try-omarchy-windows), both MIT. Their virtual machine runtimes, patches and bridge designs are the starting point; each component and its license will be listed in `THIRD_PARTY_NOTICES.md`.

## License

To be set before the first release. Copyright Ortus Solutions.
