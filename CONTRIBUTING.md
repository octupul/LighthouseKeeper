# Contributing

Issues and pull requests are welcome. Keep changes focused on webcam-triggered
display control; this is a Windows utility, not a secure kiosk, screen locker or
Home Assistant integration.

## Layout

- `src\lib.rs` and `src\settings.rs`: motion, inactivity and settings logic,
  with unit tests that do not need Win32 or a camera.
- `src\camera.rs` and `src\windows_app\capture.rs`: Media Foundation adapter
  and camera worker, with a one-sample queue to the main thread.
- `src\windows_app`: Win32 message loop, tray Settings, blackout and monitor
  power control, sign-in registration, and failure recovery.
- `examples\camera_probe.rs`: opt-in camera check with no display changes.
- `scripts\package.ps1`: packages the Windows x64 release with PowerShell.
- `assets`: original lighthouse artwork and the multi-resolution Windows icon.
  Run `scripts\generate-icon.ps1` to regenerate the ICO; keep its drawing and the
  SVG artwork in sync when changing the design.
- `.github\workflows`: Windows CI; hardware checks are deliberately not run there.

Run the [root Cargo checks](README.md#build-test-and-package) before opening a
pull request. Keep `Cargo.lock` checked in and use `--locked` in CI. Discuss
deployment tradeoffs before adding a runtime dependency.

Add focused regression tests for changed behavior. Default checks must not
access a real camera, blank a developer's screen, change their power settings or
write their settings/startup entry. Hardware checks must remain explicit opt-ins.

The Rust data directory and sign-in value retain `LighthouseKeeperRust` for
compatibility with the preview. The session mutex retains `Local\WebcamWake`
so the current app cannot compete with the old C# release. There is no
automatic migration of the old XML settings or `WebcamWake` sign-in entry.

## Releases

Set the version in `Cargo.toml` and update the root package entry in `Cargo.lock`.
Tag the version (`vX.Y.Z`) at a commit with a successful Windows build and attach
that run's `LighthouseKeeper-windows-x64.zip` and `.zip.sha256`. Verify the
checksum against the ZIP and use CI artifacts rather than a local build.

## Hardware reports

For camera/display issues, include Windows version, architecture, camera/driver,
display-action setting, AC/battery status, and whether the PC supports Modern
Standby (`powercfg /a`). Explain expected and actual behavior and review logs for
personal/device information before attaching them. Do not upload camera frames,
private dashboard screenshots or complete settings files.

Monitor-off support varies by firmware and driver. Do not claim compatibility
from synthetic tests alone. Make any interactive test explicit: have input
devices available and a safe way to wake the display, and verify pause/exit/error
recovery as well as motion wake. Use an isolated `LOCALAPPDATA` for app smoke
tests and a test Windows user for sign-in startup (the registry is not isolated
by `LOCALAPPDATA`). Blackout must remain available for devices whose cameras
stop when monitors power down.

Do not disable critical-battery protection, Windows locking, lid/power-button
actions or administrative security policies to make a hardware test pass.
