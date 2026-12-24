# Try BxOS app: third-party notices

The app itself is Apache-2.0. Its Rust and JavaScript dependencies are listed in `app/Cargo.lock` and `package-lock.json` with their
licenses.

## QEMU runtimes (Windows and macOS installers)

The Windows and macOS installers carry a QEMU runtime in the app's `qemu` resource folder. QEMU is GPL-2.0; the runtime's own notices
and licenses ship inside that folder, and the corresponding source is published next to each runtime release.

| Installer | Runtime | Notices in the app | Releases and source |
| --- | --- | --- | --- |
| Windows x64 | `bx-os-try-windows` | `qemu/THIRD_PARTY_NOTICES.md`, `qemu/LICENSES/` | https://github.com/ortus-boxlang/bx-os-try-windows/releases |
| macOS arm64 | `bx-os-try-mac` | `qemu/share/licenses/` | https://github.com/ortus-boxlang/bx-os-try-mac/releases |

`qemu/.version` names the runtime build and its SHA-256; `runtime.lock.json` says which build a given app version bundles.

## Linux

The Linux packages use the distribution's QEMU and UEFI firmware, installed as dependencies under their own licenses.
