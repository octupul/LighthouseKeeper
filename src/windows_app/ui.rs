use lighthouse_keeper::{
    camera::Device,
    settings::{DisplayMode, Settings},
};
use std::{
    cell::{Cell, RefCell},
    mem::size_of,
};
use windows::{
    core::{w, Error, PCWSTR},
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM},
        Graphics::Gdi::{GetStockObject, COLOR_BTNFACE, DEFAULT_GUI_FONT, HBRUSH},
        UI::{
            Shell::{
                Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_WARNING, NIM_ADD,
                NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
            },
            WindowsAndMessaging::*,
        },
    },
};

const CLASS: PCWSTR = w!("LighthouseKeeperRust.Settings");
const TITLE: PCWSTR = w!("Lighthouse Keeper");
const TRAY_MESSAGE: u32 = WM_APP + 1;
const SAVE: usize = 101;
const REFRESH: usize = 102;
const HIDE: usize = 103;
const MODE: usize = 104;
const SETTINGS: usize = 201;
const TOGGLE: usize = 202;
const INACTIVE: usize = 203;
const EXIT: usize = 204;

pub enum Event {
    Tick,
    Save,
    Refresh,
    SwitchMode,
    Show,
    Hide,
    Menu,
    RestoreTray,
    DisplaysChanged,
    Suspend,
    Resume,
    Exit,
}

thread_local! {
    // Window procedures can reenter while USER32 is called. They only queue UI events
    // and do not borrow the application or hold a borrow across dispatch.
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

pub fn events() -> Vec<Event> {
    EVENTS.with(|events| events.take())
}

pub struct Ui {
    pub window: HWND,
    icon: HICON,
    tray_added: bool,
    cameras: HWND,
    timeout: HWND,
    motion: HWND,
    mode: HWND,
    startup: HWND,
    hint: HWND,
    status: HWND,
}

impl Ui {
    pub fn new(
        instance: HINSTANCE,
        settings: &Settings,
        start_with_windows: bool,
    ) -> Result<Self, Error> {
        let mut ui = Self {
            window: HWND::default(),
            icon: HICON::default(),
            tray_added: false,
            cameras: HWND::default(),
            timeout: HWND::default(),
            motion: HWND::default(),
            mode: HWND::default(),
            startup: HWND::default(),
            hint: HWND::default(),
            status: HWND::default(),
        };
        ui.icon = load_icon()?;
        // Handles are owned by this window/event loop, with no cross-thread access.
        unsafe {
            let taskbar = RegisterWindowMessageW(w!("TaskbarCreated"));
            if taskbar == 0 {
                return Err(Error::from_thread());
            }
            TASKBAR_CREATED.set(taskbar);
            if RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                hIcon: ui.icon,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                hbrBackground: HBRUSH((COLOR_BTNFACE.0 as usize + 1) as *mut _),
                lpszClassName: CLASS,
                ..Default::default()
            }) == 0
            {
                return Err(Error::from_thread());
            }
            ui.window = CreateWindowExW(
                WS_EX_CONTROLPARENT,
                CLASS,
                TITLE,
                WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                525,
                414,
                None,
                None,
                Some(instance),
                None,
            )?;
            let _ = SendMessageW(
                ui.window,
                WM_SETICON,
                Some(WPARAM(ICON_SMALL as usize)),
                Some(LPARAM(ui.icon.0 as isize)),
            );
            let controls = WS_CHILD | WS_VISIBLE;
            let tab = controls | WS_TABSTOP;
            let label =
                |text, y| child(ui.window, w!("STATIC"), text, controls, [16, y, 165, 22], 0);
            label(w!("Camera"), 19)?;
            ui.cameras = child(
                ui.window,
                w!("COMBOBOX"),
                w!(""),
                tab | WINDOW_STYLE(CBS_DROPDOWNLIST as u32) | WS_VSCROLL,
                [187, 15, 218, 180],
                0,
            )?;
            child(
                ui.window,
                w!("BUTTON"),
                w!("Refresh"),
                tab,
                [414, 15, 78, 25],
                REFRESH,
            )?;
            label(w!("Inactivity (seconds)"), 58)?;
            ui.timeout = child(
                ui.window,
                w!("EDIT"),
                PCWSTR(wide(&settings.timeout_seconds.to_string()).as_ptr()),
                tab | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                [187, 54, 95, 25],
                0,
            )?;
            label(w!("Motion threshold (%)"), 96)?;
            ui.motion = child(
                ui.window,
                w!("EDIT"),
                PCWSTR(wide(&settings.motion_percent.to_string()).as_ptr()),
                tab | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                [187, 92, 95, 25],
                0,
            )?;
            child(
                ui.window,
                w!("STATIC"),
                w!("Lower = more sensitive."),
                controls,
                [295, 96, 190, 22],
                0,
            )?;
            label(w!("When inactive"), 134)?;
            ui.mode = child(
                ui.window,
                w!("COMBOBOX"),
                w!(""),
                tab | WINDOW_STYLE(CBS_DROPDOWNLIST as u32),
                [187, 130, 305, 120],
                MODE,
            )?;
            add_choice(ui.mode, "Black out screens (recommended)")?;
            add_choice(ui.mode, "Turn off monitors")?;
            select(
                ui.mode,
                Some(usize::from(
                    settings.display_mode == DisplayMode::MonitorOff,
                )),
            );
            ui.hint = child(
                ui.window,
                w!("STATIC"),
                w!(""),
                controls,
                [16, 168, 473, 45],
                0,
            )?;
            ui.update_hint()?;
            ui.startup = child(
                ui.window,
                w!("BUTTON"),
                w!("Start in the tray when I sign in to Windows"),
                tab | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
                [16, 219, 470, 25],
                0,
            )?;
            let _ = SendMessageW(
                ui.startup,
                BM_SETCHECK,
                Some(WPARAM(usize::from(start_with_windows))),
                None,
            );
            ui.status = child(
                ui.window,
                w!("STATIC"),
                w!("Looking for cameras..."),
                controls,
                [16, 251, 470, 75],
                0,
            )?;
            child(
                ui.window,
                w!("BUTTON"),
                w!("Save && apply"),
                tab,
                [277, 337, 107, 28],
                SAVE,
            )?;
            child(
                ui.window,
                w!("BUTTON"),
                w!("Hide to tray"),
                tab,
                [393, 337, 99, 28],
                HIDE,
            )?;
            if SetTimer(Some(ui.window), 1, 100, None) == 0 {
                return Err(Error::from_thread());
            }
        }
        ui.add_tray()?;
        Ok(ui)
    }

    pub fn update_hint(&self) -> Result<(), Error> {
        let hint = if choice(self.mode) == Some(1) {
            "Monitor-off can stop the camera on Modern Standby PCs. If frames stop, the app attempts to wake the monitors and pauses."
        } else {
            "Blackout keeps the screens powered so the camera can keep watching. It does not lock Windows or save display power."
        };
        set_text(self.hint, hint)
    }

    pub fn selected_camera(&self) -> Option<usize> {
        choice(self.cameras)
    }

    pub fn set_startup(&self, enabled: bool) {
        let _ = unsafe {
            SendMessageW(
                self.startup,
                BM_SETCHECK,
                Some(WPARAM(usize::from(enabled))),
                None,
            )
        };
    }

    pub fn list_cameras(&self, devices: &[Device], selected: Option<usize>) -> Result<(), Error> {
        let _ = unsafe { SendMessageW(self.cameras, CB_RESETCONTENT, None, None) };
        for device in devices {
            add_choice(self.cameras, &device.name)?;
        }
        select(self.cameras, selected);
        Ok(())
    }

    pub fn read_settings(&self, devices: &[Device]) -> Result<(Settings, bool), String> {
        let camera_id = self
            .selected_camera()
            .and_then(|index| devices.get(index))
            .ok_or("Select a camera first. Use Refresh to update the list.")?
            .id
            .clone();
        let timeout_seconds = text(self.timeout)
            .trim()
            .parse()
            .map_err(|_| "Enter a whole number of seconds for inactivity.")?;
        let motion_percent = text(self.motion)
            .trim()
            .parse()
            .map_err(|_| "Enter a motion threshold such as 2.0.")?;
        let display_mode = if choice(self.mode) == Some(1) {
            DisplayMode::MonitorOff
        } else {
            DisplayMode::Blackout
        };
        let startup = unsafe { SendMessageW(self.startup, BM_GETCHECK, None, None) }.0 == 1;
        Ok((
            Settings {
                camera_id: Some(camera_id),
                timeout_seconds,
                motion_percent,
                display_mode,
            },
            startup,
        ))
    }

    pub fn show(&self) {
        unsafe {
            let _ = ShowWindow(self.window, SW_RESTORE);
            let _ = SetForegroundWindow(self.window);
        }
    }

    pub fn hide(&self) {
        let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
    }

    pub fn status(&self, status: &str) -> Result<(), Error> {
        if text(self.status) == status {
            return Ok(());
        }
        set_text(self.status, status)
    }

    fn tray_data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            ..Default::default()
        }
    }

    pub fn add_tray(&mut self) -> Result<(), Error> {
        let mut tray = self.tray_data();
        tray.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        tray.uCallbackMessage = TRAY_MESSAGE;
        tray.hIcon = self.icon;
        copy_text("Lighthouse Keeper", &mut tray.szTip);
        unsafe { Shell_NotifyIconW(NIM_ADD, &tray).ok()? };
        self.tray_added = true;
        Ok(())
    }

    pub fn warning(&self, text: &str) {
        let mut tray = self.tray_data();
        tray.uFlags = NIF_INFO;
        tray.dwInfoFlags = NIIF_WARNING;
        copy_text("Lighthouse Keeper", &mut tray.szInfoTitle);
        copy_text(text, &mut tray.szInfo);
        if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &tray) }.as_bool() {
            super::log("Could not show the tray notification.");
        }
    }

    pub fn menu(&self, running: bool, ready: bool, mode: DisplayMode) -> Result<MenuChoice, Error> {
        // The menu is exclusively owned here and destroyed before performing an action.
        unsafe {
            let menu = CreatePopupMenu()?;
            let result = (|| -> Result<MenuChoice, Error> {
                AppendMenuW(menu, MF_STRING, SETTINGS, w!("Settings..."))?;
                AppendMenuW(
                    menu,
                    MF_STRING,
                    TOGGLE,
                    if running {
                        w!("Pause monitoring")
                    } else {
                        w!("Resume monitoring")
                    },
                )?;
                AppendMenuW(
                    menu,
                    MF_STRING | if ready { MF_ENABLED } else { MF_GRAYED },
                    INACTIVE,
                    if mode == DisplayMode::MonitorOff {
                        w!("Turn off monitors now")
                    } else {
                        w!("Black out screens now")
                    },
                )?;
                AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())?;
                AppendMenuW(menu, MF_STRING, EXIT, w!("Exit"))?;
                let mut pos = POINT::default();
                GetCursorPos(&mut pos)?;
                let _ = SetForegroundWindow(self.window);
                let command = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                    pos.x,
                    pos.y,
                    None,
                    self.window,
                    None,
                )
                .0 as usize;
                PostMessageW(Some(self.window), WM_NULL, WPARAM(0), LPARAM(0))?;
                Ok(match command {
                    SETTINGS => MenuChoice::Settings,
                    TOGGLE => MenuChoice::Toggle,
                    INACTIVE => MenuChoice::Inactive,
                    EXIT => MenuChoice::Exit,
                    _ => MenuChoice::Dismissed,
                })
            })();
            if let Err(error) = DestroyMenu(menu) {
                super::log(&format!("Close tray menu: {error}"));
            }
            result
        }
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        unsafe {
            if self.tray_added {
                let _ = Shell_NotifyIconW(NIM_DELETE, &self.tray_data());
            }
            if !self.window.is_invalid() {
                let _ = DestroyWindow(self.window);
            }
            if !self.icon.is_invalid() {
                let _ = DestroyIcon(self.icon);
            }
        }
    }
}

pub enum MenuChoice {
    Settings,
    Toggle,
    Inactive,
    Exit,
    Dismissed,
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn copy_text(text: &str, buffer: &mut [u16]) {
    let capacity = buffer.len() - 1;
    for (out, value) in buffer[..capacity].iter_mut().zip(text.encode_utf16()) {
        *out = value;
    }
}

fn set_text(window: HWND, text: &str) -> Result<(), Error> {
    unsafe { SetWindowTextW(window, PCWSTR(wide(text).as_ptr())) }
}

fn text(window: HWND) -> String {
    let capacity = unsafe { GetWindowTextLengthW(window) } as usize + 1;
    let mut buffer = vec![0; capacity];
    let length = unsafe { GetWindowTextW(window, &mut buffer) };
    String::from_utf16_lossy(&buffer[..length as usize])
}

fn child(
    parent: HWND,
    class: PCWSTR,
    title: PCWSTR,
    style: WINDOW_STYLE,
    [x, y, width, height]: [i32; 4],
    id: usize,
) -> Result<HWND, Error> {
    unsafe {
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            title,
            style,
            x,
            y,
            width,
            height,
            Some(parent),
            Some(HMENU(id as *mut _)),
            None,
            None,
        )?;
        let _ = SendMessageW(
            window,
            WM_SETFONT,
            Some(WPARAM(GetStockObject(DEFAULT_GUI_FONT).0 as usize)),
            Some(LPARAM(1)),
        );
        Ok(window)
    }
}

fn add_choice(window: HWND, title: &str) -> Result<(), Error> {
    let result = unsafe {
        SendMessageW(
            window,
            CB_ADDSTRING,
            None,
            Some(LPARAM(wide(title).as_ptr() as isize)),
        )
    };
    if result.0 < 0 {
        Err(Error::from_thread())
    } else {
        Ok(())
    }
}

fn select(window: HWND, index: Option<usize>) {
    let _ = unsafe {
        SendMessageW(
            window,
            CB_SETCURSEL,
            Some(WPARAM(index.unwrap_or(usize::MAX))),
            None,
        )
    };
}

fn choice(window: HWND) -> Option<usize> {
    usize::try_from(unsafe { SendMessageW(window, CB_GETCURSEL, None, None) }.0).ok()
}

fn load_icon() -> Result<HICON, Error> {
    let icon = include_bytes!("../../assets/LighthouseKeeper.ico");
    let count = u16::from_le_bytes([icon[4], icon[5]]) as usize;
    let entry = icon[6..6 + 16 * count]
        .as_chunks::<16>()
        .0
        .iter()
        .find(|entry| entry[0] == 32 && entry[1] == 32)
        .ok_or_else(|| {
            Error::new(
                windows::core::HRESULT(-2147467259),
                "Tray icon is missing its 32x32 image.",
            )
        })?;
    let size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
    let offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
    // The checked-in ICO contains 32-bit icon resources, with a directory in front.
    unsafe {
        CreateIconFromResourceEx(
            &icon[offset..offset + size],
            true,
            0x30000,
            32,
            32,
            IMAGE_FLAGS::default(),
        )
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    let event = match message {
        WM_TIMER => Some(Event::Tick),
        WM_CLOSE => Some(Event::Hide),
        WM_ENDSESSION if wp.0 != 0 => Some(Event::Exit),
        WM_DISPLAYCHANGE => Some(Event::DisplaysChanged),
        WM_POWERBROADCAST => match wp.0 as u32 {
            PBT_APMSUSPEND => Some(Event::Suspend),
            PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => Some(Event::Resume),
            _ => None,
        },
        WM_COMMAND => match (wp.0 & 0xffff, wp.0 >> 16) {
            (SAVE, 0) => Some(Event::Save),
            (REFRESH, 0) => Some(Event::Refresh),
            (HIDE, 0) => Some(Event::Hide),
            (MODE, code) if code == CBN_SELCHANGE as usize => Some(Event::SwitchMode),
            _ => None,
        },
        TRAY_MESSAGE => match lp.0 as u32 {
            WM_RBUTTONUP | WM_CONTEXTMENU => Some(Event::Menu),
            WM_LBUTTONDBLCLK => Some(Event::Show),
            _ => None,
        },
        message if message != 0 && TASKBAR_CREATED.get() == message => Some(Event::RestoreTray),
        _ => None,
    };
    if let Some(event) = event {
        EVENTS.with(|events| events.borrow_mut().push(event));
        return LRESULT(isize::from(message == WM_POWERBROADCAST));
    }
    unsafe { DefWindowProcW(window, message, wp, lp) }
}
