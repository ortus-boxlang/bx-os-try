# Try BxOS app

Status: **D1, the API for review.** No code yet.

The app people download on Windows, macOS and Linux. It starts the BxOS virtual machine, talks to it, and shows its state. Built like BxLens Desktop: Tauri 2, a Lit interface, a BoxLang core compiled to bytecode and run by MatchBox, and Rust for what needs the operating system. Design: [host app](https://github.com/ortus-boxlang/bx-os/blob/development/docs/try/host-app.md).

## Layout

```text
src/desktop/
├── ui/      Vite + Lit screens; a demo backend so they run in a browser without the app
├── bx/      the BoxLang core: settings, checks, the QEMU command line, the host settings line, reading the guest's reports
├── app/     the Rust program (Tauri 2): window, runs the core, starts and watches QEMU, QMP, the bridge ports, OS bridges
└── tests/   TestBox specs for the core, bx-playwright for the screens, a fake QEMU for the Rust side
```

`app/` is what BxLens Desktop calls `src-tauri/`. It is the program people install: `tauri build` compiles it, with `ui/` and the core inside, into the installer for each system.

## Hosts

| | Windows | macOS | Linux |
| --- | --- | --- | --- |
| Hypervisor | Windows Hypervisor Platform | Hypervisor framework | KVM |
| Guest | x86_64 | aarch64 | the host's CPU (x86_64 or aarch64) |
| QEMU | the `bx-os-try-windows` runtime | the `bx-os-try-mac` runtime | open point 1 |
| Bridge sockets | named pipes | Unix sockets | Unix sockets |
| Installer | `.msi`, `-setup.exe` | `.dmg` | `.deb`, `.rpm`, `.AppImage` |

## Version 1 (this spike)

**Start BxOS** starts QEMU with a disk image. The app connects to QMP, receives the guest's `hello` and status report on the `status` port, and shows them. **Stop** shuts the machine down cleanly. Clipboard, time zone, keyboard and the other bridges come after.

## API

### Core (BoxLang, `bx/`)

As in BxLens Desktop, the interface calls one `bx` command with a function name. Every function takes the data folder first, returns a JSON string, and throws on bad input.

| Function | Returns |
| --- | --- |
| `settingsGet( dir )` | `Settings` (below), with defaults for what is not set |
| `settingsSave( dir, settingsJson )` | The checked `Settings`, written to `machine.json` |
| `launchPlan( dir, hostJson )` | `LaunchPlan`: everything needed to start QEMU. No side effects |
| `hostLine( dir, hostJson )` | The `bxostry.host` credential line |
| `statusCheck( reportJson )` | The guest's status report after checks (the guest is untrusted), or an error |

`hostJson` is what the app knows about the host: `{ system, version, cpu, keyboard, keyboardVariant, locale, timezone, appVersion }`.

```text
Settings   { schema: 1, image, cpus, memoryMb, gpu: "virgl"|"venus"|"cpu", ssh: bool, sharedFolder }
LaunchPlan { program, args[], sockets: { qmp, status }, credential, workDir }
```

### Shell (Rust, `app/`)

| Tauri command | Does |
| --- | --- |
| `bx( func, args )` | Runs a core function |
| `machine_start()` | Asks the core for the `LaunchPlan`, starts QEMU, waits for QMP, opens the `status` port |
| `machine_stop( force )` | QMP `system_powerdown`; `quit` after 30 seconds, or at once with `force` |
| `machine_state()` | `MachineState` |

```text
MachineState { state: "stopped"|"starting"|"running"|"stopping"|"crashed", pid, startedAt, exit: { code, reason }, guest: { hello, status } }
```

| Event | When |
| --- | --- |
| `machine://state` | The state changes |
| `guest://status` | A checked status report arrives |

## Tasks

| | Task |
| --- | --- |
| D1 | This API, reviewed |
| D2 | Scaffold from BxLens Desktop: `ui/`, `bx/`, `app/`, CI builds on Linux, macOS and Windows |
| D3 | Core: settings, `launchPlan`, `hostLine`, `statusCheck`, with TestBox specs |
| D4 | Shell: the QEMU supervisor and QMP, tested with a fake QEMU |
| D5 | The `status` port: `hello` and the report, checked by the core |
| D6 | Start screen: Start, Stop, the state, the versions |
| D7 | CI end to end on Linux under KVM with a Try image; docs; the plan in bx-os |

## Guest changes this needs

- `bxostry.host` accepts `linux` too (today `windows` or `macos`).

## Open points

1. QEMU on Linux: the system's QEMU (proposed for version 1), or a runtime we build like the other two.
2. The core's shape: flat `.bxs` files as in BxLens Desktop (proposed), or classes as in `bxos` and the guest.
3. Which image Start boots: a path in settings (proposed for version 1), or the download from `try/images/latest.json`.
4. The license: the guest package says Apache-2.0; BxLens Desktop is BoxLang+ proprietary.
