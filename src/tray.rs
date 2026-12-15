use crate::schedule::{self, Outcome};
use std::{
    env,
    process::Command,
    sync::atomic::{AtomicU32, Ordering},
};
use windows::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

const CLASS: PCWSTR = w!("DaylightResidentWindow");
const SETTINGS: PCWSTR = w!("DaylightSettingsWindow");
const ICON_MESSAGE: u32 = WM_APP + 1;
const EDIT: u32 = WM_APP + 2;
const RESCHEDULE: u32 = WM_APP + 3;
const COLORS: u32 = WM_APP + 4;
static TASKBAR: AtomicU32 = AtomicU32::new(0);

pub fn icon() -> windows::core::Result<HICON> {
    unsafe {
        LoadIconW(
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            PCWSTR(1 as *const u16),
        )
    }
}
fn notify(hwnd: HWND, action: NOTIFY_ICON_MESSAGE) {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: ICON_MESSAGE,
        hIcon: icon().unwrap_or_default(),
        ..Default::default()
    };
    for (dst, c) in data
        .szTip
        .iter_mut()
        .zip("Daylight · 自动切换外观".encode_utf16())
    {
        *dst = c
    }
    unsafe {
        let _ = Shell_NotifyIconW(action, &data);
    }
}

pub fn notify_colors() {
    unsafe {
        if let Ok(hwnd) = FindWindowW(CLASS, None)
            && PostMessageW(Some(hwnd), COLORS, WPARAM(0), LPARAM(0)).is_ok()
        {
            return;
        }
    }
    schedule::broadcast_colors();
}

pub fn refresh() {
    unsafe {
        if let Ok(hwnd) = FindWindowW(CLASS, None) {
            let _ = PostMessageW(Some(hwnd), RESCHEDULE, WPARAM(0), LPARAM(0));
        }
    }
}
fn edit() {
    unsafe {
        if let Ok(hwnd) = FindWindowW(SETTINGS, None) {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        } else if let Ok(path) = env::current_exe() {
            let _ = Command::new(path).arg("--settings").spawn();
        }
    }
}

// Sleep until the next actual boundary. Wake and clock changes re-arm this timer.
fn arm(hwnd: HWND, apply_now: bool) -> Outcome<()> {
    unsafe {
        let _ = KillTimer(Some(hwnd), 1);
    }
    let (times, _) = schedule::load()?;
    let fields: Vec<_> = times.split_whitespace().collect();
    let [day, night, "1"] = fields.as_slice() else {
        return Ok(());
    };
    let now = unsafe { GetLocalTime() };
    let elapsed = (now.wHour as u32 * 3600 + now.wMinute as u32 * 60 + now.wSecond as u32) * 1000
        + now.wMilliseconds as u32;
    let delay = |s: &str| {
        let target = u32::from(schedule::minutes(s).unwrap()) * 60000;
        if target > elapsed {
            target - elapsed
        } else {
            86400000 - elapsed + target
        }
    };
    unsafe {
        SetTimer(Some(hwnd), 1, delay(day).min(delay(night)) + 150, None);
    }
    if apply_now {
        schedule::apply(day, night)?
    }
    Ok(())
}
fn reset(hwnd: HWND, apply_now: bool) {
    if arm(hwnd, apply_now).is_err() {
        unsafe {
            SetTimer(Some(hwnd), 1, 60000, None);
        }
    }
}
unsafe extern "system" fn handler(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if msg != 0 && msg == TASKBAR.load(Ordering::Relaxed) {
            notify(hwnd, NIM_ADD);
            return LRESULT(0);
        }
        match msg {
            EDIT => edit(),
            RESCHEDULE => reset(hwnd, false),
            COLORS => {
                if std::thread::Builder::new()
                    .spawn(schedule::broadcast_colors)
                    .is_err()
                {
                    schedule::broadcast_colors();
                }
            }
            WM_TIMER | WM_TIMECHANGE => reset(hwnd, true),
            WM_POWERBROADCAST if w.0 == 18 || w.0 == 7 => reset(hwnd, true),
            ICON_MESSAGE if l.0 as u32 == WM_LBUTTONUP => edit(),
            ICON_MESSAGE if l.0 as u32 == WM_RBUTTONUP => {
                if let Ok(menu) = CreatePopupMenu() {
                    let _ = AppendMenuW(menu, MF_STRING, 1, w!("打开设置"));
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
                    let _ = AppendMenuW(menu, MF_STRING, 2, w!("退出 Daylight"));
                    let mut point = POINT::default();
                    let _ = GetCursorPos(&mut point);
                    let _ = SetForegroundWindow(hwnd);
                    let item = TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        point.x,
                        point.y,
                        None,
                        hwnd,
                        None,
                    );
                    let _ = DestroyMenu(menu);
                    let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
                    if item.0 == 1 {
                        edit()
                    }
                    if item.0 == 2 {
                        if let Ok(ui) = FindWindowW(SETTINGS, None) {
                            let _ = PostMessageW(Some(ui), WM_CLOSE, WPARAM(0), LPARAM(0));
                        }
                        let _ = DestroyWindow(hwnd);
                    }
                }
            }
            WM_DESTROY => {
                notify(hwnd, NIM_DELETE);
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
        LRESULT(0)
    }
}
pub fn run(interactive: bool) -> Outcome<()> {
    unsafe {
        if let Ok(existing) = FindWindowW(CLASS, None) {
            if interactive {
                PostMessageW(Some(existing), EDIT, WPARAM(0), LPARAM(0))?;
            }
            return Ok(());
        }

        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(handler),
            hInstance: instance,
            lpszClassName: CLASS,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            Default::default(),
            CLASS,
            w!("Daylight"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?;
        TASKBAR.store(
            RegisterWindowMessageW(w!("TaskbarCreated")),
            Ordering::Relaxed,
        );
        notify(hwnd, NIM_ADD);
        reset(hwnd, true);
        if interactive {
            edit()
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}
