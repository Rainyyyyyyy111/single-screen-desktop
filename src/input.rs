use crate::{corners, HOVER, TOGGLE};
use std::cell::Cell;
use std::mem::size_of;
use std::ptr::null_mut;
use std::sync::mpsc;
use std::thread;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

thread_local! {
    static TARGET:Cell<HWND>=const{Cell::new(null_mut())};
    static D_DOWN:Cell<bool>=const{Cell::new(false)};
    static PRESSED:Cell<usize>=const{Cell::new(0)};
    static HOVERED:Cell<usize>=const{Cell::new(0)};
}

fn notify(msg: u32, arg: usize) -> bool {
    unsafe { PostMessageW(TARGET.get(), msg, arg, 0) != 0 }
}
fn held(v: u16) -> bool {
    unsafe { GetAsyncKeyState(v as i32) < 0 }
}

// Explorer treats a lone Windows key as Start. Mark the chord as used even
// though the application consumes D; the reserved mask key has no assigned action.
fn mask_start_menu() {
    let mut events = [INPUT::default(); 2];
    for (i, event) in events.iter_mut().enumerate() {
        event.r#type = INPUT_KEYBOARD;
        event.Anonymous.ki = KEYBDINPUT {
            wVk: 0xe8,
            dwFlags: if i == 1 { KEYEVENTF_KEYUP } else { 0 },
            ..Default::default()
        };
    }
    unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
}
unsafe extern "system" fn keyboard(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && (*(l as *const KBDLLHOOKSTRUCT)).vkCode == b'D' as u32 {
        let up = matches!(w as u32, WM_KEYUP | WM_SYSKEYUP);
        if D_DOWN.get() {
            if up {
                D_DOWN.set(false)
            }
            return 1;
        }
        if !up
            && (held(VK_LWIN) || held(VK_RWIN))
            && !held(VK_CONTROL)
            && !held(VK_MENU)
            && !held(VK_SHIFT)
        {
            let mut p = POINT::default();
            if GetCursorPos(&mut p) != 0
                && notify(
                    TOGGLE,
                    MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST) as usize,
                )
            {
                D_DOWN.set(true);
                mask_start_menu();
                return 1;
            }
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}
unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let p = (*(l as *const MSLLHOOKSTRUCT)).pt;
        match w as u32 {
            WM_MOUSEMOVE => {
                let bar = corners::hit(p, true).map_or(0, |c| c.bar);
                if HOVERED.replace(bar) != bar {
                    notify(HOVER, bar);
                }
            }
            WM_LBUTTONDOWN => {
                PRESSED.set(0);
                if let Some(c) = corners::hit(p, false) {
                    PRESSED.set(c.bar);
                    return 1;
                }
            }
            WM_LBUTTONUP if PRESSED.get() != 0 => {
                let pressed = PRESSED.replace(0);
                if corners::hit(p, false).is_some_and(|c| c.bar == pressed) {
                    notify(
                        TOGGLE,
                        MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST) as usize,
                    );
                }
                return 1;
            }
            _ => {}
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}

pub struct Hooks {
    thread: Option<thread::JoinHandle<()>>,
    id: u32,
}
impl Hooks {
    pub fn start(window: HWND) -> Result<Self, String> {
        let window = window as usize;
        let (tx, rx) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("input".into())
            .spawn(move || unsafe {
                TARGET.set(window as HWND);
                let mut msg = MSG::default();
                PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
                let module = GetModuleHandleW(std::ptr::null());
                let k = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), module, 0);
                let m = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), module, 0);
                if k.is_null() || m.is_null() {
                    let _ = tx.send(Err(std::io::Error::last_os_error().to_string()));
                } else if tx.send(Ok(GetCurrentThreadId())).is_ok() {
                    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                if !m.is_null() {
                    UnhookWindowsHookEx(m);
                }
                if !k.is_null() {
                    UnhookWindowsHookEx(k);
                }
            })
            .map_err(|e| e.to_string())?;
        let id = rx.recv().map_err(|e| e.to_string())??;
        Ok(Self {
            thread: Some(thread),
            id,
        })
    }
}
impl Drop for Hooks {
    fn drop(&mut self) {
        unsafe {
            PostThreadMessageW(self.id, WM_QUIT, 0, 0);
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
