# Contributing

Issues and pull requests are welcome. Keep changes focused on webcam-triggered
display control; this is a Windows utility, not a secure kiosk, screen locker or
Home Assistant integration.

## Layout

- `src\LighthouseKeeper`: application source. `Program.cs` owns the tray UI and
  lifecycle; `Settings.cs` owns persisted preferences; `CameraCapture.cs` owns
  DirectShow capture.
- `DisplayController.cs`: routes the selected action to Windows power/overlay
  operations and restores monitors on pause or error.
- `MotionDetector.cs`: motion analysis and inactivity timing without device APIs.
- `tests\LighthouseKeeper.Tests`: dependency-free tests, including a fake display
  backend for mode switching and recovery.
- `scripts`: build, test and ZIP packaging using tools shipped with Windows.
- `assets`: original lighthouse artwork and the multi-resolution Windows icon.
  Run `scripts\generate-icon.ps1` to regenerate the ICO; keep its drawing and the
  SVG artwork in sync when changing the design.
- `.github\workflows`: Windows CI; hardware checks are deliberately not run there.

Run `scripts\build.ps1` and `scripts\test.ps1` before opening a pull request.
Use syntax supported by the built-in .NET Framework compiler and do not add a
runtime dependency without discussing the deployment tradeoff.

Add focused regression tests for changed behavior. Default checks must not
access a real camera, blank a developer's screen, change their power settings or
write their settings/startup entry. Hardware checks must remain explicit opt-ins.

The old `WebcamWake` namespace, settings location, startup registry value and
single-instance identifier are intentional compatibility details. Preserve
existing settings, including blackout as the default when `DisplayAction` is
absent from an older XML file.

## Hardware reports

For camera/display issues, include Windows version, architecture, camera/driver,
display-action setting, AC/battery status, and whether the PC supports Modern
Standby (`powercfg /a`). Explain expected and actual behavior and review logs for
personal/device information before attaching them. Do not upload camera frames,
private dashboard screenshots or complete settings files.

Monitor-off support varies by firmware and driver. Do not claim compatibility
from synthetic tests alone. Make any interactive test explicit: have input
devices available and a safe way to wake the display, and verify pause/exit/error
recovery as well as motion wake. Blackout must remain available for devices whose
cameras stop when monitors power down.

Do not disable critical-battery protection, Windows locking, lid/power-button
actions or administrative security policies to make a hardware test pass.
