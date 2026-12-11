use lighthouse_keeper::settings::DisplayMode;
use std::mem::size_of;
use windows::{
    core::{w, Error, BOOL},
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{EnumDisplayMonitors, GetStockObject, BLACK_BRUSH, HBRUSH, HDC, HMONITOR},
        System::Power::{
            SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
            EXECUTION_STATE,
        },
        UI::{
            Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
            WindowsAndMessaging::*,
        },
    },
};

const COVER: windows::core::PCWSTR = w!("LighthouseKeeperRust.Blackout");

pub struct Display {
    covers: Vec<HWND>,
    instance: HINSTANCE,
    screen_saver: Option<bool>,
    monitor_off: bool,
    power_held: bool,
}

impl Display {
    pub fn new(instance: HINSTANCE) -> windows::core::Result<Self> {
        // The class uses only a stock brush and a static window procedure.
        unsafe {
            if RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(cover_proc),
                hInstance: instance,
                hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                lpszClassName: COVER,
                ..Default::default()
            }) == 0
            {
                return Err(Error::from_thread());
            }
        }
        Ok(Self {
            covers: Vec::new(),
            instance,
            screen_saver: None,
            monitor_off: false,
            power_held: false,
        })
    }

    pub fn input_time() -> windows::core::Result<u32> {
        let mut input = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // The caller supplies a valid LASTINPUTINFO for the duration of the call.
        unsafe { GetLastInputInfo(&mut input).ok()? };
        Ok(input.dwTime)
    }

    pub fn hold_screen_saver(&mut self) -> Result<(), String> {
        let active =
            screen_saver_active().map_err(|error| format!("Read screen saver state: {error}"))?;
        self.screen_saver.get_or_insert(active);
        if active {
            set_screen_saver(false)?;
        }
        Ok(())
    }

    fn hold(&mut self, display: bool) -> Result<(), String> {
        let mut flags = ES_CONTINUOUS | ES_SYSTEM_REQUIRED;
        if display {
            flags |= ES_DISPLAY_REQUIRED;
        }
        execution_state(flags).map_err(|error| format!("Keep Windows awake: {error}"))?;
        self.power_held = true;
        Ok(())
    }

    fn wake(&mut self) -> Result<(), String> {
        self.hold(true)?;
        execution_state(ES_DISPLAY_REQUIRED)
            .map_err(|error| format!("Wake the display: {error}"))?;
        self.monitor_off = false;
        Ok(())
    }

    pub fn activate(&mut self) -> Result<(), String> {
        self.clear_covers();
        self.wake()
    }

    pub fn deactivate(&mut self, mode: DisplayMode, window: HWND) -> Result<(), String> {
        match mode {
            DisplayMode::Blackout => self.refresh_blackout(),
            DisplayMode::MonitorOff => {
                self.hold(false)?;
                // Let our own window's default procedure handle the system command.
                self.monitor_off = true;
                let result = unsafe {
                    SendMessageTimeoutW(
                        window,
                        WM_SYSCOMMAND,
                        WPARAM(SC_MONITORPOWER as usize),
                        LPARAM(2),
                        SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
                        250,
                        None,
                    )
                };
                if result.0 == 0 {
                    return Err(format!(
                        "Request monitor power-off: {}",
                        Error::from_thread()
                    ));
                }
                Ok(())
            }
        }
    }

    pub fn refresh_blackout(&mut self) -> Result<(), String> {
        self.clear_covers();
        let mut monitors = Vec::<RECT>::new();
        // EnumDisplayMonitors invokes the callback synchronously with the passed Vec pointer.
        unsafe {
            EnumDisplayMonitors(
                None,
                None,
                Some(collect_monitor),
                LPARAM(&mut monitors as *mut _ as isize),
            )
            .ok()
            .map_err(|error| format!("List displays: {error}"))?;
            if monitors.is_empty() {
                return Err("Windows did not report any displays.".to_owned());
            }
            for rect in monitors {
                let window = CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                    COVER,
                    w!(""),
                    WS_POPUP,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    None,
                    None,
                    Some(self.instance),
                    None,
                )
                .map_err(|error| format!("Create blackout window: {error}"))?;
                self.covers.push(window);
                SetWindowPos(
                    window,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )
                .map_err(|error| format!("Show blackout window: {error}"))?;
            }
        }
        Ok(())
    }

    fn clear_covers(&mut self) {
        for window in self.covers.drain(..) {
            // Owned windows are destroyed on their creating thread.
            if let Err(error) = unsafe { DestroyWindow(window) } {
                super::log(&format!("Close blackout window: {error}"));
            }
        }
    }

    pub fn release(&mut self) -> Result<(), String> {
        self.clear_covers();
        let mut errors = Vec::new();
        if self.monitor_off {
            if let Err(error) = self.wake() {
                errors.push(error);
            }
        }
        if self.power_held {
            match execution_state(ES_CONTINUOUS) {
                Ok(()) => self.power_held = false,
                Err(error) => errors.push(format!("Release awake request: {error}")),
            }
        }
        if let Some(original) = self.screen_saver {
            match set_screen_saver(original) {
                Ok(()) => self.screen_saver = None,
                Err(error) => errors.push(error),
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join(" "))
        }
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        if let Err(error) = self.release() {
            super::log(&error);
        }
    }
}

fn execution_state(flags: EXECUTION_STATE) -> windows::core::Result<()> {
    if unsafe { SetThreadExecutionState(flags) }.0 == 0 {
        Err(Error::from_thread())
    } else {
        Ok(())
    }
}

fn screen_saver_active() -> windows::core::Result<bool> {
    let mut active = BOOL(0);
    unsafe {
        SystemParametersInfoW(
            SPI_GETSCREENSAVEACTIVE,
            0,
            Some((&mut active as *mut BOOL).cast()),
            Default::default(),
        )?
    };
    Ok(active.as_bool())
}

fn set_screen_saver(active: bool) -> Result<(), String> {
    // Do not write the user's saved settings (no SPIF_UPDATEINIFILE).
    unsafe {
        SystemParametersInfoW(
            SPI_SETSCREENSAVEACTIVE,
            u32::from(active),
            None,
            Default::default(),
        )
    }
    .map_err(|error| format!("Change session screen saver: {error}"))?;
    if screen_saver_active().map_err(|error| format!("Verify screen saver state: {error}"))?
        != active
    {
        return Err("Windows policy prevented the session screen saver change.".to_owned());
    }
    Ok(())
}

unsafe extern "system" fn collect_monitor(
    _: HMONITOR,
    _: HDC,
    rect: *mut RECT,
    data: LPARAM,
) -> BOOL {
    // Windows supplies a valid RECT; data is the Vec borrowed by the enumeration call.
    unsafe { (*(data.0 as *mut Vec<RECT>)).push(*rect) };
    BOOL(1)
}

unsafe extern "system" fn cover_proc(window: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_SETCURSOR {
        unsafe { SetCursor(None) };
        return LRESULT(1);
    }
    unsafe { DefWindowProcW(window, msg, wp, lp) }
}
