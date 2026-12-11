# Lighthouse Keeper repository instructions

- This is a local-only Windows x64 tray utility, not a secure kiosk, screen
  locker, or Home Assistant integration. Rust at the repository root is the
  only build path. Keep the portable package free of local settings, logs,
  camera data, and test binaries.
- Keep motion detection, idle timing and JSON settings separate from Win32.
  The main thread owns windows, tray state, and power requests. The camera
  worker owns Media Foundation calls; preserve the bounded sample queue,
  generation checks for stale results, and bounded shutdown. A stuck driver
  must not prevent display recovery.
- Use Media Foundation symbolic links to select saved cameras, not indices.
  Keep format fallbacks: the original test PC's front camera required NV12
  rather than YUY2. No frames, audio or personal identifiers should be
  recorded or sent over the network.
- Blackout keeps the camera powered and is the default. Turning the monitors
  off can stop capture on Modern Standby systems; the no-frame watchdog
  attempts wake and pauses instead of silently switching modes. Preserve
  screen saver and power-request cleanup on pause, exit and failures. Do not
  bypass battery protections, mandatory locks or explicit sleep.
- Keep `%LOCALAPPDATA%\LighthouseKeeperRust`, the current user's
  `Run\LighthouseKeeperRust` value, and the `Local\WebcamWake` mutex compatible
  with earlier builds. The former C# settings and startup entry are separate
  and must not be modified automatically.
- Run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`,
  and `cargo test --locked` from the root. Keep default tests hardware-free.
  Treat the camera probe, display changes, and sign-in tests as explicit
  opt-ins. Report motion wake and physical monitor-off as unverified unless
  actually observed on the target hardware.
- Update the README architecture and contribution guide when the layout or
  behavior changes. Commit `Cargo.lock`; package Windows x64 through CI and
  use the matching ZIP and SHA-256 file for releases.
