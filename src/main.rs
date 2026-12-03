#![windows_subsystem = "windows"]
mod corners;
mod desktop;
mod input;

use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use std::sync::mpsc;
use windows_sys::core::w;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Accessibility::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const TOGGLE: u32 = WM_APP + 1;
pub const HOVER: u32 = WM_APP + 2;
const TRAY: u32 = WM_APP + 3;
const LAYOUT_TIMER: usize = 1;
const HINT_TIMER: usize = 2;
const APP_ICON: *const u16 = 1 as _; // Resource ID assigned by winresource::set_icon
const CLASS: *const u16 = w!("SingleScreenDesktop.Rust.Window.0A7657EF");

thread_local! {
    static GROUPS:RefCell<desktop::Desktops>=RefCell::new(desktop::Desktops::new());
    static HINT:Cell<HWND>=const{Cell::new(null_mut())};
    static SHELL_RESTART:Cell<u32>=const{Cell::new(0)};
    static CONTROL:Cell<HWND>=const{Cell::new(null_mut())};
    static SCAN:RefCell<Option<mpsc::SyncSender<()>>>=const{RefCell::new(None)};
    static LAYOUT_EVENT:Cell<HWINEVENTHOOK>=const{Cell::new(null_mut())};
}

unsafe fn tray(hwnd: HWND, op: u32) -> bool {
    let mut icon = NOTIFYICONDATAW::default();
    icon.cbSize = std::mem::size_of_val(&icon) as u32;
    icon.hWnd = hwnd;
    icon.uID = 1;
    if op == NIM_DELETE {
        return Shell_NotifyIconW(op, &icon) != 0;
    }
    icon.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    icon.uCallbackMessage = TRAY;
    let taskbar = FindWindowW(w!("Shell_TrayWnd"), null());
    let dpi = GetDpiForWindow(taskbar);
    let dpi = if dpi == 0 { GetDpiForSystem() } else { dpi };
    icon.hIcon = LoadImageW(
        GetModuleHandleW(null()),
        APP_ICON,
        IMAGE_ICON,
        GetSystemMetricsForDpi(SM_CXSMICON, dpi),
        GetSystemMetricsForDpi(SM_CYSMICON, dpi),
        LR_DEFAULTCOLOR,
    );
    if icon.hIcon.is_null() {
        return false;
    }
    let tip: Vec<_> = "一屏归桌 · Win+D（右键退出）".encode_utf16().collect();
    icon.szTip[..tip.len()].copy_from_slice(&tip);
    let shown = Shell_NotifyIconW(op, &icon) != 0;
    DestroyIcon(icon.hIcon);
    shown
}
unsafe fn menu(hwnd: HWND) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    AppendMenuW(menu, MF_STRING, 1, w!("退出并还原收起的窗口"));
    let mut p = POINT::default();
    GetCursorPos(&mut p);
    SetForegroundWindow(hwnd);
    let chosen = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(menu);
    if chosen == 1 {
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
    } else {
        PostMessageW(hwnd, WM_NULL, 0, 0);
    }
}

unsafe extern "system" fn geometry_event(
    _: HWINEVENTHOOK,
    _: u32,
    bar: HWND,
    obj: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if obj == 0 && child == 0 && corners::known_bar(bar) {
        let hwnd = CONTROL.get();
        if !hwnd.is_null() {
            SetTimer(hwnd, LAYOUT_TIMER, 350, None);
        }
    }
}
unsafe fn watch_shell() {
    let prev = LAYOUT_EVENT.replace(null_mut());
    if !prev.is_null() {
        UnhookWinEvent(prev);
    }
    let mut pid = 0;
    GetWindowThreadProcessId(FindWindowW(w!("Shell_TrayWnd"), null()), &mut pid);
    if pid != 0 {
        LAYOUT_EVENT.set(SetWinEventHook(
            EVENT_OBJECT_LOCATIONCHANGE,
            EVENT_OBJECT_LOCATIONCHANGE,
            null_mut(),
            Some(geometry_event),
            pid,
            0,
            WINEVENT_OUTOFCONTEXT,
        ));
    }
}

unsafe fn update_hint(hwnd: HWND, show: bool) {
    let hint = HINT.get();
    if hint.is_null() {
        return;
    }
    let mut p = POINT::default();
    let area = if show && GetCursorPos(&mut p) != 0 {
        corners::hit(p, true).and_then(|c| c.area())
    } else {
        None
    };
    if let Some(r) = area {
        // A click-through line marks the secondary strip only while Explorer is under the pointer.
        SetWindowPos(
            hint,
            HWND_TOPMOST,
            r.left,
            r.top + 4,
            2,
            (r.bottom - r.top - 8).max(1),
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        SetTimer(hwnd, HINT_TIMER, 250, None);
    } else {
        KillTimer(hwnd, HINT_TIMER);
        ShowWindow(hint, SW_HIDE);
    }
}
unsafe extern "system" fn procedure(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        TOGGLE => {
            GROUPS.with_borrow_mut(|g| g.toggle(wparam as _));
            0
        }
        HOVER => {
            update_hint(hwnd, wparam != 0);
            0
        }
        TRAY if matches!(lparam as u32, WM_RBUTTONUP | WM_LBUTTONUP | WM_CONTEXTMENU) => {
            menu(hwnd);
            0
        }
        WM_CLOSE | WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
            tray(hwnd, NIM_MODIFY);
            SetTimer(hwnd, LAYOUT_TIMER, 300, None);
            0
        }
        WM_TIMER if wparam == LAYOUT_TIMER => {
            KillTimer(hwnd, LAYOUT_TIMER);
            GROUPS.with_borrow_mut(|g| g.displays_changed());
            SCAN.with_borrow(|s| {
                if let Some(s) = s {
                    let _ = s.try_send(());
                }
            });
            0
        }
        WM_TIMER if wparam == HINT_TIMER => {
            update_hint(hwnd, true);
            0
        }
        other if other != 0 && SHELL_RESTART.get() == other => {
            tray(hwnd, NIM_ADD);
            watch_shell();
            SetTimer(hwnd, LAYOUT_TIMER, 300, None);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn run() -> Result<(), String> {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let existing = FindWindowW(CLASS, null());
    if std::env::args().nth(1).as_deref() == Some("--exit") {
        if !existing.is_null() {
            PostMessageW(existing, WM_CLOSE, 0, 0);
        }
        return Ok(());
    }
    let mutex = CreateMutexW(null(), 0, w!("Local\\SingleScreenDesktop.Rust.0A7657EF"));
    if mutex.is_null() {
        return Err(std::io::Error::last_os_error().to_string());
    }
    if GetLastError() == ERROR_ALREADY_EXISTS {
        CloseHandle(mutex);
        return Ok(());
    }

    let instance = GetModuleHandleW(null());
    let wc = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: instance,
        lpszClassName: CLASS,
        ..Default::default()
    };
    if RegisterClassW(&wc) == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        CLASS,
        w!("一屏归桌"),
        WS_POPUP,
        0,
        0,
        0,
        0,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if hwnd.is_null() {
        return Err(std::io::Error::last_os_error().to_string());
    }
    CONTROL.set(hwnd);
    let hint = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
        w!("STATIC"),
        null(),
        WS_POPUP | 6,
        0,
        0,
        0,
        0,
        null_mut(),
        null_mut(),
        instance,
        null(),
    ); // SS_WHITERECT
    HINT.set(hint);
    if !hint.is_null() {
        SetLayeredWindowAttributes(hint, 0, 175, LWA_ALPHA);
    }

    // Discover the actual button before taking over input. Subsequent shell scans run off the hook thread.
    let (scans, requests) = mpsc::sync_channel(1);
    let (ready, init) = mpsc::channel();
    std::thread::Builder::new()
        .name("taskbar layout".into())
        .spawn(move || {
            corners::scan();
            let _ = ready.send(());
            while requests.recv().is_ok() {
                corners::scan();
            }
        })
        .map_err(|e| e.to_string())?;
    init.recv().map_err(|e| e.to_string())?;
    SCAN.with_borrow_mut(|s| *s = Some(scans));
    let hooks = input::Hooks::start(hwnd)?;
    SHELL_RESTART.set(RegisterWindowMessageW(w!("TaskbarCreated")));
    watch_shell();
    tray(hwnd, NIM_ADD);
    #[cfg(feature = "acceptance")]
    {
        let pid = std::env::var("SINGLE_SCREEN_FIXTURE_PID")
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(0);
        SetPropW(hwnd, w!("SingleScreenDesktop.TestScope"), pid as HANDLE);
    }
    SetPropW(hwnd, w!("SingleScreenDesktop.Ready"), 1usize as HANDLE);
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    drop(hooks);
    let event = LAYOUT_EVENT.replace(null_mut());
    if !event.is_null() {
        UnhookWinEvent(event);
    }
    SCAN.with_borrow_mut(|s| {
        s.take();
    });
    GROUPS.with_borrow_mut(|g| g.restore_all());
    tray(hwnd, NIM_DELETE);
    if !hint.is_null() {
        DestroyWindow(hint);
    }
    DestroyWindow(hwnd);
    CloseHandle(mutex);
    Ok(())
}

fn main() {
    if let Err(error) = unsafe { run() } {
        let message: Vec<_> = format!("一屏归桌启动失败。\n{error}\0")
            .encode_utf16()
            .collect();
        unsafe {
            MessageBoxW(null_mut(), message.as_ptr(), w!("一屏归桌"), MB_ICONERROR);
        }
    }
}
