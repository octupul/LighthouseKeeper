mod capture;
mod display;
mod ui;

use capture::Worker;
use display::Display;
use lighthouse_keeper::{
    camera::Device,
    settings::{DisplayMode, Settings},
    MotionDetector, ScreenPolicy,
};
use std::{
    env,
    ffi::OsString,
    fs::{self, OpenOptions},
    io::Write,
    mem::size_of_val,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use ui::{Event, MenuChoice, Ui};
use windows::{
    core::{w, Error, PCWSTR},
    Win32::{
        Foundation::{
            CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, HANDLE,
            HINSTANCE, HWND,
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            Registry::{
                RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
                RRF_RT_REG_SZ,
            },
            Threading::CreateMutexW,
        },
        UI::WindowsAndMessaging::{
            DispatchMessageW, GetMessageW, IsDialogMessageW, MessageBoxW, TranslateMessage,
            MB_ICONERROR, MB_OK, MSG,
        },
    },
};

const REBASELINE: Duration = Duration::from_secs(3);
const NO_FRAMES: Duration = Duration::from_secs(12);
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_NAME: PCWSTR = w!("LighthouseKeeperRust");

pub fn main() {
    if let Err(error) = run() {
        log(&error);
        alert(None, &error);
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let _instance = Instance::claim()?;
    let path = data_dir()?.join("settings.json");
    let settings =
        Settings::load(&path).map_err(|error| format!("Read {}: {error}", path.display()))?;
    let auto_start = startup_enabled()?;
    let start_in_tray = env::args_os().any(|arg| arg == "--tray");
    let start_paused = env::args_os().any(|arg| arg == "--paused");
    let instance = HINSTANCE(
        unsafe { GetModuleHandleW(None) }
            .map_err(|error| format!("Find program module: {error}"))?
            .0,
    );
    let mut app = App::new(instance, path, settings, auto_start, start_paused)?;
    if !start_in_tray {
        app.ui.show();
    }
    app.worker.list()?;
    let mut message = MSG::default();
    'messages: loop {
        // Only this thread dispatches messages and owns the HWNDs and power requests.
        match unsafe { GetMessageW(&mut message, None, 0, 0) }.0 {
            -1 => return Err(format!("Read Windows message: {}", Error::from_thread())),
            0 => break,
            _ => {}
        }
        unsafe {
            if !IsDialogMessageW(app.ui.window, &message).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        for event in ui::events() {
            if app.handle(event) {
                break 'messages;
            }
        }
    }
    app.stop()
}

struct App {
    ui: Ui,
    display: Display,
    worker: Worker,
    path: PathBuf,
    settings: Settings,
    devices: Vec<Device>,
    desired: bool,
    suspended: bool,
    initial_discovery: bool,
    worker_failed: bool,
    generation: u64,
    monitor: Option<Monitor>,
}

struct Monitor {
    clock: Instant,
    latest_frame: Instant,
    ignore_until: Instant,
    input: u32,
    detector: MotionDetector,
    policy: ScreenPolicy,
    ready: bool,
    size: (u32, u32),
    changed_percent: f64,
}

impl App {
    fn new(
        instance: HINSTANCE,
        path: PathBuf,
        settings: Settings,
        auto_start: bool,
        start_paused: bool,
    ) -> Result<Self, String> {
        Ok(Self {
            display: Display::new(instance)
                .map_err(|error| format!("Initialize display control: {error}"))?,
            ui: Ui::new(instance, &settings, auto_start)
                .map_err(|error| format!("Create app window or tray icon: {error}"))?,
            worker: Worker::spawn().map_err(|error| format!("Start camera worker: {error}"))?,
            path,
            settings,
            devices: Vec::new(),
            desired: !start_paused,
            suspended: false,
            initial_discovery: true,
            worker_failed: false,
            generation: 0,
            monitor: None,
        })
    }

    fn handle(&mut self, event: Event) -> bool {
        let result = match event {
            Event::Exit => return true,
            Event::Tick => self.tick(),
            Event::Save => {
                if let Err(error) = self.apply() {
                    alert(Some(self.ui.window), &error);
                }
                Ok(())
            }
            Event::Refresh => self.worker.list(),
            Event::SwitchMode => self
                .ui
                .update_hint()
                .map_err(|error| format!("Update display-mode warning: {error}")),
            Event::Show => {
                self.ui.show();
                Ok(())
            }
            Event::Hide => {
                self.ui.hide();
                Ok(())
            }
            Event::Menu => match self.ui.menu(
                self.desired,
                self.monitor.as_ref().is_some_and(|m| m.ready),
                self.settings.display_mode,
            ) {
                Ok(MenuChoice::Exit) => return true,
                Ok(MenuChoice::Toggle) => self.toggle(),
                Ok(MenuChoice::Inactive) => self.deactivate(),
                Ok(MenuChoice::Settings) => {
                    self.ui.show();
                    Ok(())
                }
                Ok(MenuChoice::Dismissed) => Ok(()),
                Err(error) => Err(format!("Open tray menu: {error}")),
            },
            Event::RestoreTray => {
                if let Err(error) = self.ui.add_tray() {
                    self.ui.show();
                    Err(format!("Restore tray icon: {error}"))
                } else {
                    Ok(())
                }
            }
            Event::DisplaysChanged => {
                if self.settings.display_mode == DisplayMode::Blackout {
                    if let Some(monitor) = self.monitor.as_mut().filter(|m| m.policy.is_inactive())
                    {
                        monitor.rebaseline(Instant::now());
                        let refreshed = self.display.refresh_blackout();
                        return self.report(refreshed);
                    }
                }
                Ok(())
            }
            Event::Suspend => {
                self.suspended = true;
                self.stop()
                    .and_then(|()| self.status("Paused while Windows is sleeping."))
            }
            Event::Resume => {
                if self.suspended {
                    self.suspended = false;
                    if self.desired {
                        self.start()
                    } else {
                        self.status("Paused. Windows controls screen power.")
                    }
                } else {
                    Ok(())
                }
            }
        };
        self.report(result)
    }

    fn report(&mut self, result: Result<(), String>) -> bool {
        if let Err(error) = result {
            self.fail(&error);
        }
        false
    }

    fn status(&self, text: &str) -> Result<(), String> {
        self.ui
            .status(text)
            .map_err(|error| format!("Update monitoring status: {error}"))
    }

    fn fail(&mut self, error: &str) {
        self.desired = false;
        let help = if self
            .monitor
            .as_ref()
            .is_some_and(|m| m.policy.is_inactive())
            && self.settings.display_mode == DisplayMode::MonitorOff
        {
            " Try Black out screens if monitor-off stops your camera."
        } else {
            ""
        };
        let recovery = self
            .stop()
            .err()
            .map(|e| format!(" {e}"))
            .unwrap_or_default();
        let detail = format!("Paused: {error}{help}{recovery}");
        log(&detail);
        if let Err(error) = self.status(&detail) {
            log(&error);
        }
        self.ui.warning(&detail);
    }

    fn apply(&mut self) -> Result<(), String> {
        let (settings, startup) = self.ui.read_settings(&self.devices)?;
        settings
            .save(&self.path)
            .map_err(|error| format!("Save settings: {error}"))?;
        self.settings = settings;
        let result = startup_enabled().and_then(|enabled| {
            if enabled == startup {
                Ok(())
            } else {
                set_startup(startup)
            }
        });
        if let Err(error) = self.stop().and_then(|()| {
            self.desired = true;
            self.start()
        }) {
            self.fail(&error);
        }
        if result.is_err() {
            if let Ok(enabled) = startup_enabled() {
                self.ui.set_startup(enabled);
            }
        }
        result
    }

    fn toggle(&mut self) -> Result<(), String> {
        self.desired = !self.desired;
        if self.desired {
            self.start()
        } else {
            self.stop()
                .and_then(|()| self.status("Paused. Windows controls screen power."))
        }
    }

    fn start(&mut self) -> Result<(), String> {
        if self.suspended {
            return Ok(());
        }
        let device = if let Some(id) = &self.settings.camera_id {
            self.devices
                .iter()
                .find(|device| device.id == *id)
                .ok_or("The saved camera is unavailable. Refresh the list and select a camera.")?
        } else {
            self.devices
                .first()
                .ok_or("No camera found. Connect a camera and use Refresh.")?
        };
        self.generation = self.generation.wrapping_add(1);
        let now = Instant::now();
        self.monitor = Some(Monitor {
            clock: now,
            latest_frame: now,
            ignore_until: now + REBASELINE,
            input: Display::input_time()
                .map_err(|error| format!("Read keyboard/mouse activity: {error}"))?,
            detector: MotionDetector::new(self.settings.motion_percent)
                .map_err(|error| format!("Invalid motion threshold: {error:?}"))?,
            policy: ScreenPolicy::new(
                Duration::from_secs(self.settings.timeout_seconds),
                Duration::ZERO,
            ),
            ready: false,
            size: (0, 0),
            changed_percent: 0.0,
        });
        self.worker.start(self.generation, device.id.clone())?;
        self.status("Starting camera...")
    }

    fn stop(&mut self) -> Result<(), String> {
        if self.monitor.take().is_some() {
            let stopped = self.worker.stop();
            let released = self.display.release();
            return match (stopped, released) {
                (Err(first), Err(second)) => Err(format!("{first} {second}")),
                (Err(error), _) | (_, Err(error)) => Err(error),
                _ => Ok(()),
            };
        }
        self.display.release()
    }

    fn deactivate(&mut self) -> Result<(), String> {
        if let Some(monitor) = self
            .monitor
            .as_mut()
            .filter(|m| m.ready && !m.policy.is_inactive())
        {
            monitor.input = Display::input_time()
                .map_err(|error| format!("Read keyboard/mouse activity: {error}"))?;
            monitor.rebaseline(Instant::now());
            self.display
                .deactivate(self.settings.display_mode, self.ui.window)?;
            monitor.policy.deactivate();
        }
        Ok(())
    }

    fn tick(&mut self) -> Result<(), String> {
        if self.worker_failed {
            return Ok(());
        }
        loop {
            let event = match self.worker.event() {
                Ok(Some(event)) => event,
                Ok(None) => break,
                Err(error) => {
                    self.worker_failed = true;
                    return Err(error);
                }
            };
            match event {
                capture::Event::Devices(devices) => {
                    let selected = self
                        .ui
                        .selected_camera()
                        .and_then(|index| self.devices.get(index))
                        .map(|device| &device.id)
                        .or(self.settings.camera_id.as_ref());
                    let devices = devices?;
                    let choice = selected.map_or_else(
                        || (!devices.is_empty()).then_some(0),
                        |id| devices.iter().position(|device| device.id == *id),
                    );
                    self.ui
                        .list_cameras(&devices, choice)
                        .map_err(|error| format!("Display camera list: {error}"))?;
                    self.devices = devices;
                    if self.initial_discovery {
                        self.initial_discovery = false;
                        if self.desired {
                            self.start()?;
                        } else {
                            self.status("Paused. Resume monitoring from the tray.")?;
                        }
                    }
                }
                capture::Event::Opened(generation, size) if generation == self.generation => {
                    if let Some(monitor) = self.monitor.as_mut() {
                        monitor.size = size;
                    }
                }
                capture::Event::Failed(generation, error)
                    if generation == self.generation && self.monitor.is_some() =>
                {
                    return Err(error)
                }
                _ => {}
            }
        }

        let frame = self.worker.frames.try_recv().ok();
        let Some(monitor) = self.monitor.as_mut() else {
            return Ok(());
        };
        let now = Instant::now();
        let elapsed = now.duration_since(monitor.clock);
        let mut motion = false;
        if let Some(frame) = frame.filter(|frame| frame.generation == self.generation) {
            monitor.latest_frame = now;
            if !monitor.ready {
                self.display.hold_screen_saver()?;
                self.display.activate()?;
                monitor.policy.activity(elapsed);
                monitor.rebaseline(now);
                monitor.ready = true;
            } else {
                motion = monitor.detect_motion(frame.time, &frame.pixels)?;
            }
        }
        if now.duration_since(monitor.latest_frame) >= NO_FRAMES {
            return Err(
                "No camera frames for 12 seconds. Check camera access and other camera apps."
                    .to_owned(),
            );
        }
        if !monitor.ready {
            return Ok(());
        }
        self.display.hold_screen_saver()?;
        let input = Display::input_time()
            .map_err(|error| format!("Read keyboard/mouse activity: {error}"))?;
        if motion || input != monitor.input {
            monitor.input = input;
            if monitor.policy.is_inactive() {
                self.display.activate()?;
                monitor.rebaseline(now);
            }
            monitor.policy.activity(elapsed);
        }
        if monitor.policy.should_deactivate(elapsed) {
            self.deactivate()?;
        }
        if let Some(monitor) = &self.monitor {
            let action = if self.settings.display_mode == DisplayMode::Blackout {
                "blackout"
            } else {
                "monitor-off"
            };
            let state = if monitor.policy.is_inactive() {
                format!("{action} active - watching for motion")
            } else {
                format!(
                    "Watching - {action} in {} seconds",
                    monitor.policy.remaining(elapsed).as_secs_f64().ceil()
                )
            };
            let (width, height) = monitor.size;
            self.status(&format!(
                "{state}\r\n{width} x {height} | Changed pixels: {:.1}%",
                monitor.changed_percent
            ))?;
        }
        Ok(())
    }
}

impl Monitor {
    fn detect_motion(&mut self, sampled_at: Instant, pixels: &[u8]) -> Result<bool, String> {
        if sampled_at < self.ignore_until {
            return Ok(false);
        }
        let sample = self
            .detector
            .process(pixels)
            .map_err(|error| format!("Analyze camera frame: {error:?}"))?;
        self.changed_percent = sample.changed_percent;
        Ok(sample.motion)
    }

    fn rebaseline(&mut self, now: Instant) {
        self.ignore_until = now + REBASELINE;
        self.detector.reset();
        self.changed_percent = 0.0;
    }
}

fn data_dir() -> Result<PathBuf, String> {
    env::var_os("LOCALAPPDATA")
        .map(|root| PathBuf::from(root).join("LighthouseKeeperRust"))
        .ok_or_else(|| "Windows did not provide a local application data folder.".to_owned())
}

fn startup_enabled() -> Result<bool, String> {
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            RUN_NAME,
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
    };
    if result == ERROR_FILE_NOT_FOUND {
        return Ok(false);
    }
    result
        .ok()
        .map_err(|error| format!("Read sign-in setting: {error}"))?;
    Ok(true)
}

fn startup_command(path: &Path) -> Vec<u16> {
    let mut command = OsString::from("\"");
    command.push(path.as_os_str());
    command.push("\" --tray");
    command.encode_wide().chain([0]).collect()
}

fn set_startup(enabled: bool) -> Result<(), String> {
    let status = if enabled {
        let path =
            env::current_exe().map_err(|error| format!("Locate Lighthouse Keeper: {error}"))?;
        let command = startup_command(&path);
        // The registry copies the UTF-16 command (including its null terminator).
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                RUN_NAME,
                REG_SZ.0,
                Some(command.as_ptr().cast()),
                size_of_val(command.as_slice()) as u32,
            )
        }
    } else {
        let removed = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, RUN_NAME) };
        if removed == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        removed
    };
    status
        .ok()
        .map_err(|error| format!("Change sign-in setting: {error}"))
}

struct Instance(HANDLE);

impl Instance {
    fn claim() -> Result<Self, String> {
        // Share the original app's session mutex: never run both display controllers together.
        let instance = Self(
            unsafe { CreateMutexW(None, false, w!("Local\\WebcamWake")) }
                .map_err(|error| format!("Create single-instance lock: {error}"))?,
        );
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            return Err(
                "Lighthouse Keeper or Webcam Wake is already running. Exit it from the tray first."
                    .to_owned(),
            );
        }
        Ok(instance)
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        if let Err(error) = unsafe { CloseHandle(self.0) } {
            log(&format!("Close single-instance lock: {error}"));
        }
    }
}

fn alert(owner: Option<HWND>, error: &str) {
    unsafe {
        MessageBoxW(
            owner,
            PCWSTR(ui::wide(error).as_ptr()),
            w!("Lighthouse Keeper"),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn log(error: &str) {
    let written = (|| -> Result<(), Box<dyn std::error::Error>> {
        let dir = data_dir()?;
        fs::create_dir_all(&dir)?;
        let mut log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("app.log"))?;
        writeln!(log, "{error}")?;
        Ok(())
    })();
    if let Err(logging_error) = written {
        eprintln!("{error}\nCould not write log: {logging_error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_transition_ignores_in_flight_frames_before_motion_can_wake_it() {
        let now = Instant::now();
        let mut monitor = Monitor {
            clock: now,
            latest_frame: now,
            ignore_until: now,
            input: 0,
            detector: MotionDetector::new(2.0).unwrap(),
            policy: ScreenPolicy::new(Duration::from_secs(10), Duration::ZERO),
            ready: true,
            size: (640, 480),
            changed_percent: 0.0,
        };
        monitor.detect_motion(now, &[0; 16]).unwrap();
        monitor.detect_motion(now, &[80; 16]).unwrap();
        monitor.rebaseline(now);
        assert!(!monitor.detect_motion(now, &[160; 16]).unwrap());
        assert_eq!(monitor.changed_percent, 0.0);

        let calibrated = now + REBASELINE;
        assert!(!monitor.detect_motion(calibrated, &[0; 16]).unwrap());
        assert!(!monitor.detect_motion(calibrated, &[80; 16]).unwrap());
        assert!(monitor.detect_motion(calibrated, &[160; 16]).unwrap());
    }

    #[test]
    fn startup_quotes_paths_with_spaces_and_non_ascii_characters() {
        let actual = startup_command(Path::new(
            "C:\\Local Apps\\\u{c9}cran\\LighthouseKeeper.exe",
        ));
        assert_eq!(
            String::from_utf16(&actual[..actual.len() - 1]).unwrap(),
            "\"C:\\Local Apps\\\u{c9}cran\\LighthouseKeeper.exe\" --tray"
        );
        assert_eq!(actual.last(), Some(&0));
    }
}
