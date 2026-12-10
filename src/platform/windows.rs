use std::ffi::c_void;
use std::mem;

use anyhow::{Context, Result};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW,
    MonitorFromWindow,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetClassNameW, GetWindowLongW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, IsIconic, IsWindowVisible, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    SetWindowPos, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};
use windows::core::BOOL;

use super::WindowScan;
use crate::monitor::{MonitorInfo, Rect};
use crate::snapshot::WindowSnapshot;
use crate::window::WindowInfo;

/// `HWND` stored as `isize`; converted only at the Win32 call site.
pub type WindowHandle = isize;

pub const SUPPORTS_ZOOM: bool = false;

pub fn init() -> Result<()> {
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    // Must run before any other Win32 call so coordinates are physical pixels.
    if let Err(e) =
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }
    {
        log::warn!(
            "Could not set per-monitor DPI awareness: {}. \
             Window positions may be inaccurate on mixed-DPI setups.",
            e
        );
    }
    Ok(())
}

fn rect_from_win32(r: &RECT) -> Rect {
    Rect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

fn hwnd(handle: isize) -> HWND {
    HWND(handle as *mut c_void)
}

pub fn enumerate_monitors() -> Result<Vec<MonitorInfo>> {
    let mut monitors: Vec<MonitorInfo> = Vec::new();

    unsafe {
        let result = EnumDisplayMonitors(
            None,
            None,
            Some(enum_monitors_callback),
            LPARAM(&mut monitors as *mut Vec<MonitorInfo> as isize),
        );
        if !result.as_bool() {
            anyhow::bail!("EnumDisplayMonitors failed");
        }
    }

    Ok(monitors)
}

unsafe extern "system" fn enum_monitors_callback(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _clip: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    unsafe {
        let monitors = &mut *(lparam.0 as *mut Vec<MonitorInfo>);

        let mut info: MONITORINFOEXW = mem::zeroed();
        info.monitorInfo.cbSize = mem::size_of::<MONITORINFOEXW>() as u32;

        if GetMonitorInfoW(hmonitor, &mut info as *mut MONITORINFOEXW as *mut _).as_bool() {
            let device_name_len = info
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(info.szDevice.len());
            let device_name = String::from_utf16_lossy(&info.szDevice[..device_name_len]);

            let is_primary = (info.monitorInfo.dwFlags & 1) != 0; // MONITORINFOF_PRIMARY

            monitors.push(MonitorInfo {
                handle: hmonitor.0 as isize,
                index: 0, // assigned after sorting
                device_name,
                rect: rect_from_win32(&info.monitorInfo.rcMonitor),
                work_area: rect_from_win32(&info.monitorInfo.rcWork),
                is_primary,
                // TODO(windows): detect internal panels via DisplayConfig output technology.
                is_builtin: false,
            });
        }

        BOOL(1)
    }
}

pub fn enumerate_windows(_monitors: &[MonitorInfo]) -> Result<WindowScan> {
    let mut windows: Vec<WindowInfo> = Vec::new();

    unsafe {
        EnumWindows(
            Some(enum_windows_callback),
            LPARAM(&mut windows as *mut Vec<WindowInfo> as isize),
        )
        .context("EnumWindows failed")?;
    }

    for w in &mut windows {
        let hmon = unsafe { MonitorFromWindow(hwnd(w.id), MONITOR_DEFAULTTONEAREST) };
        w.monitor_handle = hmon.0 as isize;
    }

    Ok(WindowScan {
        windows,
        skipped: Vec::new(),
    })
}

pub fn set_frame(window: &WindowInfo, x: i32, y: i32, size: Option<(i32, i32)>) -> Result<()> {
    let mut flags = SWP_NOZORDER | SWP_NOACTIVATE;
    let (w, h) = size.unwrap_or_else(|| {
        flags |= SWP_NOSIZE;
        (window.rect.width(), window.rect.height())
    });

    unsafe {
        SetWindowPos(hwnd(window.handle), None, x, y, w, h, flags)
            .context("SetWindowPos failed")?;
    }
    Ok(())
}

pub fn window_frame(window: &WindowInfo) -> Result<Rect> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd(window.handle), &mut rect).context("GetWindowRect failed")? };
    Ok(rect_from_win32(&rect))
}

pub fn zoom_window(_window: &WindowInfo) -> Result<bool> {
    // TODO(windows): ShowWindow(SW_MAXIMIZE) for native zoom; until then the core falls back to fill.
    Ok(false)
}

/// Re-locate a snapshotted window, validating HWND identity by comparing titles.
pub fn find_window(ws: &WindowSnapshot) -> std::result::Result<WindowInfo, String> {
    match get_window_title(ws.hwnd) {
        None => Err("window no longer exists".to_string()),
        Some(current) if current != ws.title => {
            Err(format!("HWND reused by different window \"{current}\""))
        }
        Some(title) => Ok(WindowInfo {
            id: ws.hwnd,
            pid: ws.pid,
            app: ws.app.clone(),
            title,
            rect: ws.rect,
            monitor_handle: 0,
            handle: ws.hwnd,
        }),
    }
}

fn get_window_title(handle: isize) -> Option<String> {
    unsafe {
        let len = GetWindowTextLengthW(hwnd(handle));
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let actual = GetWindowTextW(hwnd(handle), &mut buf);
        if actual == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..actual as usize]))
    }
}

unsafe extern "system" fn enum_windows_callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
    unsafe {
        let windows = &mut *(lparam.0 as *mut Vec<WindowInfo>);

        // Filter: must be visible
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }

        // Filter: must not be minimized
        if IsIconic(hwnd).as_bool() {
            return BOOL(1);
        }

        // Filter: check extended styles
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;

        // Skip tool windows (unless they also have WS_EX_APPWINDOW)
        if (ex_style & WS_EX_TOOLWINDOW.0 != 0) && (ex_style & WS_EX_APPWINDOW.0 == 0) {
            return BOOL(1);
        }

        // Skip no-activate windows
        if ex_style & WS_EX_NOACTIVATE.0 != 0 {
            return BOOL(1);
        }

        // Filter: skip cloaked windows (suspended UWP apps)
        let mut cloaked: u32 = 0;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            mem::size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
        {
            return BOOL(1);
        }

        // Filter: must have a non-empty title
        let title_len = GetWindowTextLengthW(hwnd);
        if title_len == 0 {
            return BOOL(1);
        }

        let mut title_buf = vec![0u16; (title_len + 1) as usize];
        let actual_len = GetWindowTextW(hwnd, &mut title_buf);
        let title = String::from_utf16_lossy(&title_buf[..actual_len as usize]);

        // Filter: skip known shell/system window classes
        let mut class_buf = [0u16; 256];
        let class_len = GetClassNameW(hwnd, &mut class_buf);
        if class_len > 0 {
            let class_name = String::from_utf16_lossy(&class_buf[..class_len as usize]);
            const SKIP_CLASSES: &[&str] = &[
                "Progman",
                "WorkerW",
                "Shell_TrayWnd",
                "Shell_SecondaryTrayWnd",
                "Windows.UI.Core.CoreWindow",
                "XamlExplorerHostIslandWindow",
                "TopLevelWindowForOverflowXamlIsland",
            ];
            if SKIP_CLASSES.iter().any(|&c| c == class_name) {
                return BOOL(1);
            }
        }

        // Get window rect
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return BOOL(1);
        }

        windows.push(WindowInfo {
            id: hwnd.0 as isize,
            pid: 0,
            app: String::new(),
            title,
            rect: rect_from_win32(&rect),
            monitor_handle: 0, // assigned after enumeration
            handle: hwnd.0 as isize,
        });

        BOOL(1)
    }
}

pub const MOVE_FAILURE_HINT: &str = " (try running as administrator)";
