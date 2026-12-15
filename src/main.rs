#![windows_subsystem = "windows"]
mod schedule;
mod tray;
use schedule::Outcome;
use std::{env, fs, sync::mpsc};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Dwm::*,
        System::{Com::*, LibraryLoader::GetModuleHandleW},
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::*,
};

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("--settings") {
        if let Err(e) = tray::run(args.is_empty()) {
            unsafe {
                MessageBoxW(
                    None,
                    &HSTRING::from(e.to_string()),
                    w!("Daylight"),
                    MB_ICONERROR,
                );
            }
        }
        return;
    }
    if let Err(err) = window() {
        unsafe {
            MessageBoxW(
                None,
                &HSTRING::from(format!("无法打开设置，请检查 WebView2 运行环境。\n{err}")),
                w!("Daylight"),
                MB_ICONERROR,
            );
        }
    }
}

unsafe extern "system" fn proc_window(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if matches!(
            msg,
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_TIMECHANGE | WM_SETFOCUS
        ) {
            let _ = PostMessageW(Some(hwnd), WM_APP + 10, WPARAM(0), LPARAM(0));
        }
        if msg == WM_DESTROY {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, w, l)
    }
}

fn request(text: &str) -> Outcome<String> {
    if text == "day" || text == "night" {
        if schedule::is_light() == (text == "day") {
            return Ok(text.to_string());
        }
        schedule::manual(text == "day")?;
        let (times, login) = schedule::load()?;
        return Ok(format!("manual {text} {times} {}", u8::from(login)));
    }
    if text == "mode" {
        return Ok(if schedule::is_light() { "day" } else { "night" }.into());
    }
    let parts: Vec<_> = text.split_whitespace().collect();
    match parts.as_slice() {
        ["read"] => {
            let (times, login) = schedule::load()?;
            Ok(format!("state {times} {}", u8::from(login)))
        }
        ["save", day, night, enabled, startup] => {
            let automatic = *enabled == "1";
            let changed = schedule::save(day, night, automatic, *startup == "1")?;
            tray::refresh();
            if changed && automatic && schedule::apply(day, night).is_err() {
                return Ok("partial".into());
            }
            Ok("saved".into())
        }
        _ => Err("无效请求".into()),
    }
}

fn window() -> Outcome<()> {
    let data = schedule::home()?.join("WebView");
    fs::create_dir_all(&data)?;
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        let dpi = GetDpiForSystem() as i32;
        let mut area = RECT::default();
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut area as *mut RECT).cast()),
            Default::default(),
        )?;
        let height = (512 * dpi / 96).min(area.bottom - area.top);
        let width = (390 * dpi / 96).min(area.right - area.left);
        let class = w!("DaylightSettingsWindow");
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc_window),
            hInstance: instance,
            lpszClassName: class,
            hIcon: tray::icon()?,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            class,
            w!("Daylight · 自动切换外观"),
            WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
            (area.left + area.right - width) / 2,
            (area.top + area.bottom - height) / 2,
            width,
            height,
            None,
            None,
            Some(instance),
            None,
        )?;
        let backdrop = DWMSBT_TRANSIENTWINDOW;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&backdrop as *const DWM_SYSTEMBACKDROP_TYPE).cast(),
            4,
        );
        #[link(name = "dwmapi")]
        unsafe extern "system" {
            fn DwmExtendFrameIntoClientArea(hwnd: HWND, margins: *const [i32; 4]) -> i32;
        }
        DwmExtendFrameIntoClientArea(hwnd, &[-1; 4]);
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&corner as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
            4,
        );
        let (tx, rx) = mpsc::channel();
        let folder = HSTRING::from(data.as_os_str());
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| {
                CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &folder, None, &handler)
                    .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |hr, env| {
                hr?;
                let _ = tx.send(env);
                Ok(())
            }),
        )?;
        let environment = rx.recv()?.ok_or("WebView2 不可用")?;
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| {
                environment
                    .CreateCoreWebView2Controller(hwnd, &handler)
                    .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |hr, controller| {
                hr?;
                let _ = tx.send(controller);
                Ok(())
            }),
        )?;
        let controller = rx.recv()?.ok_or("无法创建页面")?;
        let mut rect = RECT::default();
        GetClientRect(hwnd, &mut rect)?;
        controller.SetBounds(rect)?;
        if let Ok(glass) = controller.cast::<ICoreWebView2Controller2>() {
            let _ = glass.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                A: 0,
                R: 0,
                G: 0,
                B: 0,
            });
        }
        controller.SetIsVisible(true)?;
        let view = controller.CoreWebView2()?;
        let settings = view.Settings()?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetIsZoomControlEnabled(false)?;
        settings.SetIsStatusBarEnabled(false)?;
        if let Ok(extra) = settings.cast::<ICoreWebView2Settings3>() {
            extra.SetAreBrowserAcceleratorKeysEnabled(false)?;
        }
        if let Ok(regions) = settings.cast::<ICoreWebView2Settings9>() {
            regions.SetIsNonClientRegionSupportEnabled(true)?;
        }
        let mut token = 0;
        view.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |sender, args| {
                if let (Some(sender), Some(args)) = (sender, args) {
                    let mut source = PWSTR::null();
                    args.Source(&mut source)?;
                    if CoTaskMemPWSTR::from(source).to_string() != "about:blank" {
                        return Ok(());
                    }
                    let mut msg = PWSTR::null();
                    args.TryGetWebMessageAsString(&mut msg)?;
                    let text = CoTaskMemPWSTR::from(msg).to_string();
                    match text.as_str() {
                        "close" => {
                            PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))?;
                        }
                        "min" => {
                            let _ = ShowWindow(hwnd, SW_MINIMIZE);
                        }
                        _ => {
                            let response = request(&text).unwrap_or_else(|e| format!("error {e}"));
                            sender.PostWebMessageAsString(&HSTRING::from(response))?;
                        }
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        view.NavigateToString(&HSTRING::from(concat!(
            include_str!("ui.html"),
            "<!--",
            include_str!("../LICENSE-Amicro.txt"),
            "-->"
        )))?;
        let _ = ShowWindow(hwnd, SW_SHOW);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_APP + 10 && msg.hwnd == hwnd {
                let mode = if schedule::is_light() { "day" } else { "night" };
                let _ = view.PostWebMessageAsString(&HSTRING::from(mode));
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        controller.Close()?;
    }
    Ok(())
}
