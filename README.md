# Lighthouse Keeper

<img src="assets/LighthouseKeeper.svg" alt="Lighthouse Keeper icon" width="80" height="80">

A small, local-only Windows tray app that uses webcam motion to keep a screen
available when someone is nearby. After a configurable period without motion
or keyboard/mouse input, it either **blacks out the screens** or **turns off the
monitors**. Motion or input brings them back.

Built for simple Home Assistant dashboard and kiosk-style setups on an existing
Windows PC. No replacement OS, cloud service, installer, or Home Assistant
integration is needed. **This is not a secure kiosk or screen locker.**

## Requirements and getting started

- Windows 10/11 **x64**, with .NET Framework 4.8 enabled (included with current
  Windows installations). macOS, Linux and native ARM64 builds are not supported.
- A webcam with a compatible DirectShow RGB video stream.
- Camera access enabled for desktop apps in Windows privacy settings.

Download `LighthouseKeeper-windows-x64.zip` from
[Releases](https://github.com/octupul/LighthouseKeeper/releases), extract it,
then run `LighthouseKeeper.exe` from a permanent folder. Or build from source
using the commands below.
No administrator access or additional application dependencies are required.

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
the tray menu to stop the app.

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
- **Motion threshold:** percentage of changed pixels; lower is more sensitive.
  Detection requires two consecutive changed samples to reduce isolated noise.
- **When inactive:** blackout or monitor-off; saved across restarts.
- **Start in the tray when I sign in to Windows:** opt-in for new installations.
  Startup happens after sign-in, not before sign-in or as a Windows service.

Existing Webcam Wake installations keep their camera, timeout, sensitivity,
startup preference and blackout behavior. For compatibility, settings/error logs
remain in `%LOCALAPPDATA%\WebcamWake` and startup uses the current user's registry
value `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\WebcamWake`.
The internal C# namespace and single-instance identifier also retain that name.
An enabled startup entry is updated to the executable's current path on launch.
Nothing is installed in the Windows Startup folder.

Keep the executable in place while startup is enabled. To uninstall, uncheck
startup and **Save & apply**, then **Exit** and delete the extracted folder.
Optionally remove `%LOCALAPPDATA%\WebcamWake` to remove settings and logs.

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

## Build, test and package

The app is written in C# using Windows Forms and built-in Windows APIs, with no
NuGet dependencies. Windows PowerShell 5.1 and the .NET Framework x64 C# compiler
are sufficient; the modern .NET SDK is not required.

From a checkout, run:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\test.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\package.ps1
```

The executable is `bin\LighthouseKeeper.exe`. The portable ZIP and SHA-256
checksum are written to `dist`. The ZIP contains the executable, README,
license and icon artwork, never local settings, logs, camera data or test
executables.

Default tests use synthetic motion/timing data, settings round trips and a fake
display backend. They exercise both display actions and failure recovery
**without using a webcam, changing startup settings or turning off displays**.
GitHub Actions runs those checks and packages an artifact on pushes to `main`
and pull requests.

Optional interactive checks require an unlocked Windows desktop. Exit the tray
app first so it does not compete for the camera:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\test.ps1 -Camera
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\test.ps1 -Blackout
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\test.ps1 -ScreenSaver
```

`-Camera` opens/releases the first camera twice. `-Blackout` additionally covers
the screens for 15 seconds and confirms frames keep arriving. `-ScreenSaver`
checks temporary suppression and restoration. None records images. These
checks do not prove physical monitor-off compatibility; test that mode manually
on the intended hardware with keyboard/mouse available to restore the display.

## Contributing and license

See [CONTRIBUTING.md](CONTRIBUTING.md) for the source layout and hardware-test
guidance. Distributed under the [MIT license](LICENSE).
