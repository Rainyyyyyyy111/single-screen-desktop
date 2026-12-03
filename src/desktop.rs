use std::collections::HashMap;
use std::mem::size_of;
use std::time::{Duration, Instant};
use windows_sys::core::{w, BOOL};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const OWNER_MARK: *const u16 = w!("SingleScreenDesktop.Rust.HiddenWindow.0A7657EF");
pub struct Desktops {
    groups: HashMap<usize, Vec<Saved>>,
    next: usize,
    // Exercised by the integration harness against real Explorer on a shared desktop.
    #[cfg(feature = "acceptance")]
    fixture_pid: u32,
}

struct Saved {
    hwnd: HWND,
    pid: u32,
    marker: usize,
    maximized: bool,
    when: Instant,
}

fn cloaked(hwnd: HWND) -> bool {
    let mut flag: u32 = 0;
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            (&mut flag as *mut u32).cast(),
            4,
        )
    };
    flag != 0
}

impl Saved {
    fn owned(&self) -> bool {
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(self.hwnd, &mut pid);
            pid == self.pid && GetPropW(self.hwnd, OWNER_MARK) as usize == self.marker
        }
    }

    fn restore(&self) {
        if !self.owned() {
            return;
        }
        unsafe {
            RemovePropW(self.hwnd, OWNER_MARK);
            // A quick second activation may arrive before the asynchronous minimize is applied.
            if IsIconic(self.hwnd) != 0 || self.when.elapsed() < Duration::from_millis(150) {
                let cmd = if self.maximized {
                    SW_SHOWMAXIMIZED
                } else {
                    SW_SHOWNOACTIVATE
                };
                ShowWindowAsync(self.hwnd, cmd);
            }
        }
    }
}

unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
    let out = &mut *(data as *mut Vec<HWND>);
    out.push(hwnd);
    1
}

fn candidates(monitor: HMONITOR) -> Vec<(HWND, u32)> {
    let mut handles: Vec<HWND> = Vec::new();
    unsafe { EnumWindows(Some(collect), (&mut handles as *mut Vec<HWND>) as isize) };
    handles
        .into_iter()
        .filter_map(|hwnd| unsafe {
            if IsWindowVisible(hwnd) == 0
                || IsIconic(hwnd) != 0
                || MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL) != monitor
            {
                return None;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
            if pid == GetCurrentProcessId()
                || hwnd == GetShellWindow()
                || style & WS_CHILD != 0
                || ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0
                || (!GetWindow(hwnd, GW_OWNER).is_null() && ex & WS_EX_APPWINDOW == 0)
                || cloaked(hwnd)
            {
                return None;
            }
            let mut buf = [0u16; 128];
            let n = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            let class = String::from_utf16_lossy(&buf[..n as usize]);
            if matches!(
                class.as_str(),
                "Progman"
                    | "WorkerW"
                    | "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "NotifyIconOverflowWindow"
                    | "#32768"
                    | "tooltips_class32"
                    | "Windows.UI.Core.CoreWindow"
                    | "MultitaskingViewFrame"
            ) {
                return None;
            }
            Some((hwnd, pid))
        })
        .collect()
}

impl Desktops {
    pub fn new() -> Self {
        Self {
            groups: HashMap::new(),
            next: 1,
            #[cfg(feature = "acceptance")]
            fixture_pid: std::env::var("SINGLE_SCREEN_FIXTURE_PID")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0),
        }
    }

    pub fn toggle(&mut self, monitor: HMONITOR) {
        if monitor.is_null() {
            return;
        }
        let key = monitor as usize;
        let group = self.groups.entry(key).or_default();
        group.retain(Saved::owned);
        // Inactive virtual desktops are cloaked by DWM. Keep their records until they are visible.
        if group.iter().any(|s| !cloaked(s.hwnd)) {
            for s in group.iter().rev().filter(|s| !cloaked(s.hwnd)) {
                s.restore()
            }
            group.retain(Saved::owned);
            return;
        }
        for (hwnd, pid) in candidates(monitor) {
            #[cfg(feature = "acceptance")]
            if pid != self.fixture_pid {
                continue;
            }
            unsafe {
                let marker = self.next;
                self.next = self.next.wrapping_add(1).max(1);
                let saved = Saved {
                    hwnd,
                    pid,
                    marker,
                    maximized: IsZoomed(hwnd) != 0,
                    when: Instant::now(),
                };
                if SetPropW(hwnd, OWNER_MARK, marker as HANDLE) == 0 {
                    continue;
                }
                if ShowWindowAsync(hwnd, SW_SHOWMINNOACTIVE) != 0 {
                    group.push(saved);
                } else {
                    RemovePropW(hwnd, OWNER_MARK);
                }
            }
        }
    }

    pub fn displays_changed(&mut self) {
        self.groups.retain(|&monitor, group| {
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if unsafe { GetMonitorInfoW(monitor as HMONITOR, &mut info) } != 0 {
                return true;
            }
            for s in group.iter().rev() {
                s.restore()
            }
            false
        });
    }
    pub fn restore_all(&mut self) {
        for group in self.groups.values() {
            for s in group.iter().rev() {
                s.restore()
            }
        }
        self.groups.clear();
    }
}
