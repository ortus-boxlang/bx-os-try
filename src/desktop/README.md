# Try BxOS app

Status: **the QEMU runtimes are bundled.** Start and Stop BxOS from a disk image chosen in Settings; the app starts QEMU, talks QMP, opens the guest's `status` port and shows what BxOS reports. The Windows and macOS installers carry their QEMU runtime (`bx-os-try-windows`, `bx-os-try-mac`); CI boots each with the app's own launch plan. Linux uses the system QEMU. Installers are not signed yet. License: Apache-2.0, like the rest of the repository.

The app people download on Windows, macOS and Linux. It starts the BxOS virtual machine, talks to it, and shows its state. Built like BxLens Desktop: Tauri 2, a Lit interface, a BoxLang core compiled to bytecode and run by MatchBox, and Rust for what needs the operating system. Design: [host app](https://github.com/ortus-boxlang/bx-os/blob/development/docs/try/host-app.md).

## Layout

```text
src/desktop/
├── ui/      Vite + Lit screens in the BxOS look; a demo backend so they run in a browser without the app
├── bx/      the BoxLang core: settings, the QEMU command line, the host settings line, checks on the guest's messages
└── app/     the Rust program (Tauri 2): window, runs the core, starts and watches QEMU, QMP, the status port
tests/desktop/   the core's tests (a fake file system); the Rust tests are in app/src (a fake QEMU)
```

`app/` is what BxLens Desktop calls `src-tauri/`. It is the program people install: `tauri build` compiles it, with `ui/` and the core inside, into the installer for each system. The logo and icons are the BxOS ones from bx-os `assets/`.

## Hosts

| | Windows | macOS | Linux |
| --- | --- | --- | --- |
| Hypervisor | Windows Hypervisor Platform (`whpx`, `-cpu host`; started once more with `kernel-irqchip=off` when the host refuses nested virtualization) | Hypervisor framework (`hvf`, `virt,gic-version=3`) | KVM |
| No hypervisor | TCG, with the fix on the start screen: turn on Windows Hypervisor Platform, restart | TCG; needs a Mac with Apple silicon (not a virtual machine) | TCG; join the `kvm` group |
| `hypervisor` means | `WHvGetCapability(HypervisorPresent)`, `WinHvPlatform.dll` loaded at run time from System32 | `sysctl kern.hv_support` is 1 | this user can open `/dev/kvm` |
| Guest | x86_64 | aarch64 | the host's CPU (x86_64 or aarch64) |
| QEMU | the `bx-os-try-windows` runtime, a flat folder in the app's `qemu` resources (`-L qemu/share`) | the `bx-os-try-mac` runtime, `qemu/bin` and `qemu/share/qemu` | the system's QEMU (`qemu-system-*` on `PATH`) and UEFI firmware (OVMF or AAVMF): dependencies of the `.deb` and `.rpm` |
| QMP and status port | loopback TCP on ports the app picks | Unix sockets in the data folder | Unix sockets in the data folder |
| 3D (virgl) | not yet: CPU graphics with a warning | not yet: CPU graphics with a warning | yes |
| Display | QEMU's SDL window (closing it does nothing: stop from the app) | QEMU's Cocoa window | QEMU's GTK window |
| Shared folder | not yet | 9p, tag `bxostry.share`, the Mac user's files shown as the guest user | 9p, tag `bxostry.share` |
| UEFI variables template | `edk2-i386-vars.fd` | `edk2-aarch64-vars.fd` (QEMU 11.2), else `edk2-arm-vars.fd` | the distribution's OVMF or AAVMF |
| Installer | `.msi`, `-setup.exe` | `.dmg` | `.deb`, `.rpm`, `.AppImage` |

## Version 1

**Start BxOS** asks the core for the launch plan, starts QEMU with the image set in Settings (a path; the download and its checks come with the first run screen), connects to QMP, and connects to the `status` port. The guest's `hello` and status report go through the core's checks, then to the screen. **Shut down** asks the guest to power off (QMP `system_powerdown`) and quits QEMU after 30 seconds; **Turn off now** quits at once. Closing the app quits QEMU. BxOS shows in QEMU's own window for now. Clipboard, time zone, keyboard and the other bridges come after.

## API

### Core (BoxLang, `bx/`)

Classes, as in `bxos` and the guest: base classes, models, DocBox on every method. The Rust side calls one function, `call( directory, command, json )`, in the entry script `bx/App.bxs`. It routes to a command class and always returns the `bxos` envelope (`{ schema, command, version, ok, exit, data, warnings }`, plus `error` on a failure), so the interface handles every answer the same way. Exits: 0 ok, 2 usage (bad input), 4 precondition (no image, no QEMU, no firmware), 6 failed.

```text
bx/
├── App.bxs                  call( directory, command, json ): the one function Rust calls
└── bxtryapp/
    ├── core/                BaseCommand, BaseModel, CommandRouter, Outcome (the bxos contracts)
    ├── commands/            one class per command below
    ├── models/              Settings, HostInfo, LaunchPlan, HostLine, GuestMessage
    └── util/                FileSystem (tests hand in a fake), Checks (patterns shared with the guest), Qemu (what differs per host)
```

| Command | Input | `data` |
| --- | --- | --- |
| `settings get` | | `Settings`, with defaults for what is not set; a broken file gives the defaults and a warning |
| `settings save` | some `Settings` keys | the checked `Settings`, written to `machine.json`; nothing is written when a value is wrong |
| `launch plan` | `HostInfo` | `LaunchPlan`: everything needed to start QEMU. No side effects |
| `host check` | `HostInfo` | `{ hypervisor, accelerator, fix }`: what the start screen shows before BxOS starts; `fix` is "" when the hypervisor is used |
| `host line` | `HostInfo` | `{ line }`: the `bxostry.host` credential |
| `status check` | one message from the guest | the message after checks (the guest is untrusted): bad values blanked and listed in `dropped`, unknown fields dropped |

```text
Settings     { schema: 1, image, cpus, memoryMb, gpu: "virgl"|"cpu", ssh, sshPort, sharedFolder }
HostInfo     { system, arch, version, keyboard, keyboardVariant, locale, timezone, appVersion, path[], hypervisor, qemuDir, ports: { qmp, status } }
LaunchPlan   { program, args[], accelerator, gpu, sockets: { qmp, status }, credential, workDir, prepare: [ { from, to } ], retry: { when, args[] } }
socket       { kind: "unix", path } | { kind: "tcp", host: "127.0.0.1", port }
GuestMessage { kind: "hello", package, status } | { kind: "status", bxos, package, image, snapshot, edition, arch, kernel, install, desktop, ports[], dropped[] }
```

### Shell (Rust, `app/`)

| Tauri command | Does |
| --- | --- |
| `bx( command, json )` | Runs a core command, returns its envelope |
| `host_check()` | Gathers `HostInfo`, returns the core's `host check` envelope |
| `machine_start()` | Gathers `HostInfo`, asks the core for the `LaunchPlan`, copies the UEFI variables file, starts QEMU; returns the plan's envelope (its warnings, or why it cannot start). When QEMU fails at start and its output contains `retry.when`, starts it once more with `retry.args`, still `starting` |
| `machine_stop( force )` | QMP `system_powerdown`; `quit` after 30 seconds, or at once with `force`; kill after 5 more |
| `machine_state()` | `MachineState` |

```text
MachineState { state: "stopped"|"starting"|"running"|"stopping"|"crashed", pid, startedAt, exit: { code, reason }, guest: { hello, status } }
```

| Event | When |
| --- | --- |
| `machine://state` | The state changes |
| `guest://status` | A checked status report arrives |

`running` means QMP answered. `stopped` means QEMU exited with 0 or was asked to stop; anything else is `crashed`, with QEMU's last line as the reason. QEMU's output is in `machine/qemu.log` and the guest's console in `machine/serial.log`, in the app's data folder.

## Runtimes and releases

- `runtime.lock.json` names the runtime for each platform. A `snapshot` entry follows the runtime's snapshot channel (its `latest.json` on S3), so development builds take each new runtime snapshot. A release needs a `stable` entry pinned to a version, URL, SHA-256 and size: `scripts/fetch-runtime.sh --pin stable` writes them from the runtimes' stable channel.
- `scripts/fetch-runtime.sh [windows-x64|macos-arm64]` checks the archive's SHA-256 and members, unpacks it to `app/qemu/` (gitignored) and writes `qemu/.version`. Run it before building on Windows or macOS: `build.rs` stops with that message when `app/qemu/` is missing.
- `app/tauri.windows.conf.json` and `app/tauri.macos.conf.json` bundle `app/qemu/` as the `qemu` resource folder, where `host.rs` points `qemuDir`.
- macOS: the runtime's QEMU is already signed ad-hoc with the `com.apple.security.hypervisor` entitlement; CI checks the signature and entitlement survive in the `.app`.
- Releases follow BxOS and the runtimes (`scripts/app-release.sh`): every push to `development` publishes `X.Y.Z-snapshot+BUILD` (S3 `ortussolutions/bxos/try/app/`, channel `snapshot`, the rolling GitHub release `snapshot`); a merge to `main` releases `X.Y.Z` (channel `stable`, tag `vX.Y.Z`), then `development` moves to the next minor and back to the snapshot runtimes. A release refuses a snapshot runtime. The version is in six files; `scripts/app-release.sh check` says whether they agree. Next to `latest.json`, a snapshot writes `version-snapshot.properties` and a release `version-latest.properties` (`version`, `buildDate`, `revision`), as BoxLang and MatchBox do.
- Signing (Developer ID and notarization on macOS, Authenticode on Windows) comes once the certificates are in the organization's secrets.
- Before a release, the real-hardware checklist: [docs/hardware-checklist.md](../../docs/desktop/hardware-checklist.md).

## Tasks

| | Task |
| --- | --- |
| D1 | This API, reviewed (done) |
| D2 | Scaffold from BxLens Desktop: `ui/`, `bx/`, `app/`, CI builds on Linux, macOS and Windows (done) |
| D3 | Core: the base classes, then `settings`, `launch plan`, `host line`, `status check`, with tests (done) |
| D4 | Shell: the QEMU supervisor and QMP, tested with a fake QEMU and with real QEMU on Linux (done) |
| D5 | The `status` port: `hello` and the report, checked by the core (done) |
| D6 | Start screen and Settings in the BxOS look (done) |
| D7 | The QEMU runtimes bundled for Windows and macOS, booted in CI; the hypervisor check and TCG fallback; releases (done) |
| D8 | Signing: Developer ID and notarization (macOS), Authenticode (Windows), once the certificates are in the organization |
| D9 | Nightly end to end on Linux under KVM: the app boots the newest snapshot Try image and meets the guest (`.github/workflows/nightly.yml`, `real_image_boots_and_meets_the_guest`; done) |

## Notes

- The app reads `bx/App.bxb` with MatchBox's own `matchbox_vm::types::shared::decode`, not plain `postcard`: the bytecode keeps one copy of each class that several classes use, and only that decoder rebuilds them (`app/src/bx.rs`).
- MatchBox has no `createObject` for classes, so `bxtryapp.core.CommandRouter.make()` names each command.
- The fake QEMU is the Rust test binary itself (`machine::tests::fake_qemu_entry`), started in a folder that holds `fake-qemu.json`, so it runs the same on all three systems.
- If the app itself crashes, QEMU keeps running; a clean quit stops it.

## Decided

| | |
| --- | --- |
| QEMU on Linux | The system's QEMU |
| The core | Classes, as in `bxos` and the guest |
| The image for version 1 | A path in settings |
| QMP and status port on Windows | Loopback TCP (named pipes were the first idea; TCP works with the standard library on every system) |
| GPU modes | `virgl` or `cpu`; `venus` later |
| License | Apache-2.0 |
