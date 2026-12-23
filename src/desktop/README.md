# Try BxOS app

Status: **D2, the scaffold.** The window, the core's `version` command end to end, CI on all three systems. License: Apache-2.0, like the rest of the repository.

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
| QEMU | the `bx-os-try-windows` runtime | the `bx-os-try-mac` runtime | the system's QEMU (`qemu-system-*`): a dependency of the `.deb` and `.rpm`, checked on start by the AppImage |
| Bridge sockets | named pipes | Unix sockets | Unix sockets |
| Installer | `.msi`, `-setup.exe` | `.dmg` | `.deb`, `.rpm`, `.AppImage` |

## Version 1 (this spike)

**Start BxOS** starts QEMU with the disk image set in settings (a path; the download and its checks come with the first run screen). The app connects to QMP, receives the guest's `hello` and status report on the `status` port, and shows them. **Stop** shuts the machine down cleanly. Clipboard, time zone, keyboard and the other bridges come after.

## API

### Core (BoxLang, `bx/`)

Classes, as in `bxos` and the guest: base classes, models, DocBox on every method. The Rust side calls one function, `call( dir, command, json )`, in the entry script `bx/App.bxs`. It routes to a command class and always returns the `bxos` envelope (`{ schema, command, version, ok, exit, data, warnings }`), so the interface handles every answer the same way.

```text
bx/
├── App.bxs                  call( dir, command, json ): the one function Rust calls
└── bxtryapp/
    ├── core/                BaseCommand, BaseModel, CommandRouter, Outcome (the bxos contracts)
    ├── commands/            one class per command below
    ├── models/              Settings, LaunchPlan, HostLine, StatusReport
    └── util/                Wire (JSON checks), Qemu (arguments per host)
```

| Command | `data` |
| --- | --- |
| `settings get` | `Settings` (below), with defaults for what is not set |
| `settings save` | The checked `Settings`, written to `machine.json` |
| `launch plan` | `LaunchPlan`: everything needed to start QEMU. No side effects |
| `host line` | The `bxostry.host` credential line |
| `status check` | The guest's status report after checks (the guest is untrusted), or `ok: false` |

The `json` argument of `launch plan` and `host line` is what the app knows about the host: `{ system, version, cpu, keyboard, keyboardVariant, locale, timezone, appVersion }`.

```text
Settings   { schema: 1, image, cpus, memoryMb, gpu: "virgl"|"venus"|"cpu", ssh: bool, sharedFolder }
LaunchPlan { program, args[], sockets: { qmp, status }, credential, workDir }
```

### Shell (Rust, `app/`)

| Tauri command | Does |
| --- | --- |
| `bx( command, json )` | Runs a core command, returns its envelope |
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
| D1 | This API, reviewed (done) |
| D2 | Scaffold from BxLens Desktop: `ui/`, `bx/`, `app/`, CI builds on Linux, macOS and Windows (done) |
| D3 | Core: the base classes, then `settings`, `launch plan`, `host line`, `status check`, with tests |
| D4 | Shell: the QEMU supervisor and QMP, tested with a fake QEMU |
| D5 | The `status` port: `hello` and the report, checked by the core |
| D6 | Start screen: Start, Stop, the state, the versions |
| D7 | CI end to end on Linux under KVM with a Try image; docs; the plan in bx-os |

## Notes

- The app reads `bx/App.bxb` with MatchBox's own `matchbox_vm::types::shared::decode`, not plain `postcard`: the bytecode keeps one copy of each class that several classes use, and only that decoder rebuilds them (`app/src/bx.rs`).
- MatchBox has no `createObject` for classes, so `bxtryapp.core.CommandRouter.make()` names each command.

## Guest changes this needs

- `bxostry.host` accepts `linux` too (today `windows` or `macos`).

## Decided

| | |
| --- | --- |
| QEMU on Linux | The system's QEMU |
| The core | Classes, as in `bxos` and the guest |
| The image for version 1 | A path in settings |
| License | Apache-2.0 |
