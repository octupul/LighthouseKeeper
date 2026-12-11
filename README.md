# Lighthouse Keeper

<img src="assets/LighthouseKeeper.svg" alt="Lighthouse Keeper icon" width="80" height="80">

A small, local-only Windows tray app that uses webcam motion to keep a screen
available when someone is nearby. After a configurable period without motion
or keyboard/mouse input, it either **blacks out the screens** or **turns off the
monitors**. Motion or input brings them back when the camera remains active.

Built for simple Home Assistant dashboard and kiosk-style setups on an existing
Windows PC. No replacement OS, cloud service, installer, or Home Assistant
integration is needed. **This is not a secure kiosk or screen locker.**

## Requirements and getting started

- Windows 10/11 **x64** with Media Foundation. On Windows N editions, install
  the Media Feature Pack. macOS, Linux and native ARM64 are not supported.
- A webcam with a compatible Media Foundation video stream.
- Camera access enabled for desktop apps in Windows privacy settings.

Download `LighthouseKeeper-windows-x64.zip` from
[Releases](https://github.com/octupul/LighthouseKeeper/releases), extract it,
then run `LighthouseKeeper.exe` from a permanent folder. Or build from source
using the commands below.
No administrator access, .NET, or Rust installation is needed to run the app.

Development builds are also available as artifacts from successful
[Windows builds](https://github.com/octupul/LighthouseKeeper/actions/workflows/windows.yml).
Those artifact downloads require GitHub sign-in; extract the ZIP inside the
artifact before running the app.

Builds are currently unsigned; Windows may show a SmartScreen warning. Inspect
the source or build it yourself if you do not trust a downloaded executable.

Double-click the tray icon (possibly under the hidden-icons arrow), choose a
camera and click **Save & apply**. The first available camera is selected on
initial launch. Defaults are a **120-second timeout**, **2% motion threshold**
and **blackout mode**. Closing Settings hides it to the tray; use **Exit** in
the tray menu to stop the app. Use `--paused` to launch without monitoring or
`--tray` to launch without opening Settings.

## Choose what happens when inactive

| Setting | Behavior | Tradeoff |
| --- | --- | --- |
| **Black out screens (recommended)** | Covers every connected screen with a black, topmost window. Screens and camera remain powered. | Broadest camera compatibility; does not save display power. |
| **Turn off monitors** | Requests Windows monitor power-off while keeping the system awake for motion detection. | Can save display power, but requires a camera/driver that continues streaming with displays off. |

**Monitor-off is hardware dependent.** Some PCs, especially Modern Standby
devices, stop their camera when the display powers down. If frames stop arriving
for 12 seconds, Lighthouse Keeper attempts to wake the display, pauses
monitoring and shows an error. Choose blackout and **Save & apply** on affected
PCs. It does not silently change your selected mode or repeatedly power-cycle
the camera. Drivers or other applications may also ignore a monitor-off
request or turn the monitors back on.

The tray menu can immediately run the selected action or pause/resume
monitoring. Pausing/exiting clears any black overlays, attempts to wake monitors
it powered off, releases the camera and restores normal Windows idle behavior.
This controls **all monitors**, not individual displays, and never sleeps the PC.

## Settings and startup

- **Inactivity timeout:** 10 to 86,400 seconds.
- **Motion threshold:** 0.1% to 100% changed pixels; lower is more sensitive.
  Detection requires two consecutive changed samples to reduce isolated noise.
- **When inactive:** blackout or monitor-off; saved across restarts.
- **Start in the tray when I sign in to Windows:** opt-in for new installations.
  Startup happens after sign-in, not before sign-in or as a Windows service.

Settings (`settings.json`) and error logs (`app.log`) are in
`%LOCALAPPDATA%\LighthouseKeeperRust`. Startup uses the current user's
`HKCU\Software\Microsoft\Windows\CurrentVersion\Run\LighthouseKeeperRust` value,
not the Windows Startup folder.

Keep the executable in place while startup is enabled. Before moving it or
replacing a prior Rust build, disable startup and **Save & apply**,
then re-enable it from the new executable if desired. To uninstall, disable
startup, **Exit**, and delete the extracted folder. Optionally remove
`%LOCALAPPDATA%\LighthouseKeeperRust` to delete settings and logs.

**Upgrading from [v0.1.0 (C#)](https://github.com/octupul/LighthouseKeeper/releases/tag/v0.1.0):**
disable startup in the old version and exit it before launching Rust. The
new version does not migrate or overwrite the old `%LOCALAPPDATA%\WebcamWake`
settings or sign-in entry. Choose your preferences again in Settings.

## Windows power behavior and limitations

While monitoring, the app requests system-awake and display-awake operation on
both AC and battery. In monitor-off mode it releases only the display-awake
request when inactive; the system-awake request remains so frames can be
processed. Blackout mode retains both requests throughout.

The screen saver is temporarily suppressed while monitoring. Its original
session state is restored on pause, normal exit or a handled failure; the saved
Windows preference is not changed. After a crash or forced termination, sign out
and back in if necessary to reload the saved screen saver preference.

The app does **not** change power plans or permanently disable battery
protections. Critical-battery shutdown/hibernation, lid/power buttons, explicit
sleep, administrative power-request overrides, mandatory security locks and
restarts can still interrupt monitoring. A sleeping PC cannot normally process
camera frames. Lighthouse Keeper does not unlock Windows or bypass sign-in.
Capture restarts after Windows resumes when the camera is available.

Topmost overlays can be covered by other applications or Windows system UI.
Keeping the PC/camera awake consumes power even when screens look black.
Use **Pause monitoring** when motion wake is not needed.

## Privacy and troubleshooting

All camera processing is local and in memory. The app does not record or
transmit images, capture audio, recognize faces, track identity, or make network
requests. The camera indicator stays on while monitoring. Error logs may contain
technical device information; review them before sharing.

Enable **Settings > Privacy & security > Camera > Let desktop apps access your
camera** (wording varies by Windows version) and open the camera's physical
shutter. Other apps may need exclusive camera access; pause monitoring when
using those apps. A missing saved camera is never silently replaced. Refresh
the camera list and select a device to change it.

Motion is not presence detection: a completely still person can time out.
Lighting changes, a TV or moving background may trigger false motion. Adjust
the threshold/timeout for the room. Three seconds of recalibration follow
startup and display transitions to reduce self-triggering from screen light.
Frames are sampled about five times a second and compared as a 64 x 48
grayscale image; the negotiated camera stream can be higher resolution.

On a camera/control error, monitoring pauses and normal Windows power behavior
resumes. Open Settings for the error or check `app.log` in the settings folder.
Fix the issue, then choose **Resume monitoring** or **Save & apply**.

## Architecture

```mermaid
flowchart LR
    subgraph worker["Camera thread"]
        camera["Webcam via Media Foundation (nokhwa)"] --> sample["64 x 48 grayscale sampling"]
    end
    subgraph main["Win32 message loop"]
        tray["Tray and settings"] --> policy["Motion detector and idle policy"]
        input["Keyboard / mouse activity"] --> policy
        policy --> display["Blackout overlays or monitor power"]
        tray --> preferences["Local JSON settings and sign-in entry"]
    end
    tray -->|list / start / stop| camera
    sample -->|bounded channel: one pending sample| policy
    camera -->|device and error events| tray
```

The camera thread keeps driver calls off the Win32 message loop. A stalled
camera cannot block the UI from clearing overlays or attempting display
recovery. The app tries NV12, YUY2 and BGR near 640 x 480. Frames stay in memory;
only the downsampled grayscale data reaches the main thread. The motion and
timing logic is platform-independent; the tray, camera and power backends
are Windows-specific.

## Build, test and package

Install stable Rust using the [Windows MSVC setup](https://rust-lang.github.io/rustup/installation/windows-msvc.html)
with the Microsoft C++ build tools and Windows SDK. Run from the repository root:

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked --target x86_64-pc-windows-msvc
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\package.ps1
```

The executable is `target\x86_64-pc-windows-msvc\release\LighthouseKeeper.exe`.
The portable ZIP and SHA-256 checksum are written to `dist`. The ZIP contains
the executable, README, license and icon artwork, never local settings, logs,
camera data or test executables.

Default tests cover synthetic motion and timing, settings persistence and
startup path quoting **without a webcam, display changes or registry writes**.
GitHub Actions runs these checks and packages an artifact on pushes to `main`
and pull requests.

For an optional camera-only check, exit the tray app and other camera apps first:

```powershell
cargo run --locked --example camera_probe
```

The probe reads 15 frames from the first camera, without saving images or
changing display state. To check real motion wake or physical monitor-off,
test on the intended hardware with a keyboard or mouse ready to wake the display.

## Contributing and license

See [CONTRIBUTING.md](CONTRIBUTING.md) for the source layout and hardware-test
guidance. Distributed under the [MIT license](LICENSE).
