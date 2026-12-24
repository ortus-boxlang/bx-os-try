# Try BxOS app: real-hardware checklist

CI boots the bundled QEMU on GitHub's runners, which usually have no hypervisor (TCG). Before a release, check the installers on real
machines. Use the installers from the GitHub release (`app-snapshot` or `app-vX.Y.Z`) and a Try image from the BxOS downloads.

Record each run: date, app build, machine, system version, and pass or fail with a note.

## Windows PC (x64, Windows 11)

1. Windows Hypervisor Platform **off** (Windows Features). Install with the `-setup.exe`. SmartScreen warns while the app is unsigned:
   More info, then Run anyway.
2. Open the app. The start screen says hardware virtualization is off and how to turn it on.
3. Settings: choose the Try image. Start BxOS. It boots, slowly (TCG). Shut down from the app; QEMU's window closes.
4. Turn on Windows Hypervisor Platform (Windows Features, or as administrator
   `dism /online /enable-feature /featurename:HypervisorPlatform /all`), restart Windows.
5. Open the app. The notice is gone. Start BxOS: it boots in under a minute with WHPX. The status card shows the BxOS version.
6. Close the app while BxOS runs: QEMU quits too.
7. Uninstall from Settings, Apps. The app's folder under Program Files is gone.
8. Repeat 1 and 5 with the `.msi`.

## Mac with Apple silicon (macOS 13 or later)

1. Open the `.dmg`, drag Try BxOS to Applications. Gatekeeper refuses the unsigned app on first open: System Settings, Privacy and
   Security, Open Anyway (or right-click the app, Open).
2. Open the app. No hypervisor notice on the start screen.
3. Settings: choose the Try image and a shared folder. Start BxOS. It boots in under a minute with HVF in QEMU's window.
4. In BxOS, the shared folder is mounted and its files show as the guest user. The status card shows the BxOS version.
5. Shut down from the app, then Start again: it boots again from the same disk.
6. Close the app while BxOS runs: QEMU quits too.
7. In Terminal: `codesign -d --entitlements - "/Applications/Try BxOS.app/Contents/Resources/qemu/bin/qemu-system-aarch64"` lists
   `com.apple.security.hypervisor`.

## Linux (x64, Ubuntu 24.04)

1. Install the `.deb` (`sudo apt install ./try-bxos-*.deb`): it pulls QEMU and OVMF.
2. As a user outside the `kvm` group: the start screen says to join it. Join it, log in again: the notice is gone.
3. Start BxOS with the Try image: it boots with KVM and 3D (virgl).
