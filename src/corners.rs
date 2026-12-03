use std::ptr::null_mut;
use std::sync::RwLock;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows_sys::core::w;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy)]
pub struct Corner {
    pub bar: usize,
    monitor: RECT,
    width: i32,
    pub synthetic: bool,
}
static CORNERS: RwLock<Vec<Corner>> = RwLock::new(Vec::new());

fn native_width(bar: HWND, api: &IUIAutomation) -> Option<i32> {
    unsafe {
        let root = api
            .ElementFromHandle(windows::Win32::Foundation::HWND(bar))
            .ok()?;
        let name = VARIANT::from("SystemTray.ShowDesktopButton");
        let condition = api
            .CreatePropertyCondition(UIA_ClassNamePropertyId, &name)
            .ok()?;
        let element = root.FindFirst(TreeScope_Descendants, &condition).ok()?;
        let r = element.CurrentBoundingRectangle().ok()?;
        (r.right > r.left).then_some(r.right - r.left)
    }
}

pub fn scan() {
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let api: Option<IUIAutomation> =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok();
        let mut corners = Vec::new();
        for (class, secondary) in [
            (w!("Shell_TrayWnd"), false),
            (w!("Shell_SecondaryTrayWnd"), true),
        ] {
            let mut bar = null_mut();
            loop {
                bar = FindWindowExW(null_mut(), bar, class, std::ptr::null());
                if bar.is_null() {
                    break;
                }
                let mon = MonitorFromWindow(bar, MONITOR_DEFAULTTONEAREST);
                let mut info = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(mon, &mut info) == 0 {
                    continue;
                }
                let dpi = GetDpiForWindow(bar).max(96) as i32;
                let width = api.as_ref().and_then(|u| native_width(bar, u));
                // Windows 11's standard corner is 12 DIPs on our test build. When UIA
                // is unavailable the secondary strip is 8 DIPs. Honor a disabled primary.
                if width.is_none() && !secondary && !primary_enabled() {
                    continue;
                }
                let fallback = if secondary { 8 } else { 12 };
                corners.push(Corner {
                    bar: bar as usize,
                    monitor: info.rcMonitor,
                    width: width.unwrap_or((dpi * fallback + 48) / 96),
                    synthetic: secondary && width.is_none(),
                });
            }
        }
        if let Ok(mut list) = CORNERS.write() {
            *list = corners;
        }
        drop(api);
        if initialized {
            CoUninitialize()
        }
    }
}

fn primary_enabled() -> bool {
    use windows_sys::Win32::System::Registry::*;
    let mut value = 1u32;
    let mut size = 4;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced"),
            w!("TaskbarSd"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        )
    };
    value != 0
}

impl Corner {
    pub fn area(&self) -> Option<RECT> {
        let bar = self.bar as HWND;
        let mut r = RECT::default();
        unsafe {
            if IsWindowVisible(bar) == 0 || GetWindowRect(bar, &mut r) == 0 {
                return None;
            }
        }
        if r.right - r.left <= r.bottom - r.top {
            return None;
        }
        let top = r.top.max(self.monitor.top);
        let bottom = r.bottom.min(self.monitor.bottom);
        if bottom - top < (r.bottom - r.top) / 2 {
            return None;
        }
        Some(RECT {
            left: r.right - self.width,
            right: r.right,
            top,
            bottom,
        })
    }
}

pub fn hit(point: POINT, hover_only: bool) -> Option<Corner> {
    // Publish a scan with one short swap. Never let that swap send a click
    // through to Explorer's all-monitors action.
    let list = CORNERS.read().ok()?;
    for c in list.iter() {
        if hover_only && !c.synthetic {
            continue;
        }
        // Fast rejection for mouse movement. The taskbar spans this monitor horizontally.
        if point.x < c.monitor.right - c.width || point.x >= c.monitor.right {
            continue;
        }
        let Some(r) = c.area() else { continue };
        if point.x < r.left || point.x >= r.right || point.y < r.top || point.y >= r.bottom {
            continue;
        }
        let root = unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) };
        if root as usize == c.bar {
            return Some(*c);
        }
    }
    None
}

pub fn known_bar(hwnd: HWND) -> bool {
    CORNERS
        .try_read()
        .is_ok_and(|cs| cs.iter().any(|c| c.bar == hwnd as usize))
}
