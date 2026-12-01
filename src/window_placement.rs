//! Remember normal window bounds and the display they belong to, independently of task data.

use std::{
    cell::RefCell,
    fs, io,
    mem::zeroed,
    path::{Path, PathBuf},
    ptr::null_mut,
};

use serde::{Deserialize, Serialize};
use windows_sys::Win32::{
    Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::*,
    UI::{
        HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

// The coordinates are physical pixels relative to the monitor's work area at saved_dpi.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Placement {
    monitor: String,
    saved_dpi: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    maximized: bool,
}

struct State {
    path: PathBuf,
    latest: Option<Placement>,
    saved: Option<Placement>,
    maximize_on_show: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub fn init(directory: &Path) {
    let path = directory.join("window.json");
    let saved = fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Placement>(&b).ok())
        .filter(|p| p.width > 0 && p.height > 0 && (48..=960).contains(&p.saved_dpi));
    STATE.with(|state| {
        state.replace(Some(State {
            path,
            latest: saved.clone(),
            maximize_on_show: saved.as_ref().is_some_and(|p| p.maximized),
            saved,
        }));
    });
}

struct Monitor {
    device: String,
    info: MONITORINFO,
    dpi: u32,
}

impl Monitor {
    fn from_handle(handle: HMONITOR) -> Option<Self> {
        unsafe {
            let mut details: MONITORINFOEXW = zeroed();
            details.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(handle, &mut details.monitorInfo) == 0 {
                return None;
            }
            let device = &details.szDevice;
            let end = device.iter().position(|&c| c == 0).unwrap_or(device.len());
            let (mut dpi, mut vertical) = (96, 96);
            if GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical) < 0 {
                dpi = 96;
            }
            Some(Self {
                device: String::from_utf16_lossy(&device[..end]),
                info: details.monitorInfo,
                dpi: dpi.max(48),
            })
        }
    }
}

unsafe extern "system" fn collect_monitor(
    monitor: HMONITOR,
    _: HDC,
    _: *mut RECT,
    data: LPARAM,
) -> BOOL {
    if let Some(info) = Monitor::from_handle(monitor) {
        unsafe { &mut *(data as *mut Vec<Monitor>) }.push(info);
    }
    1
}

fn restore_rect(saved: &Placement, work: RECT, dpi: u32) -> Option<RECT> {
    let w = i64::from(work.right) - i64::from(work.left);
    let h = i64::from(work.bottom) - i64::from(work.top);
    if w <= 0 || h <= 0 {
        return None;
    }
    let scale =
        |v: i32| (f64::from(v) * f64::from(dpi) / f64::from(saved.saved_dpi)).round() as i64;
    let minimum = (320 * i64::from(dpi) + 48) / 96;
    let width = scale(saved.width).clamp(minimum.min(w), w);
    let height = scale(saved.height).clamp(minimum.min(h), h);
    let left = i64::from(work.left) + scale(saved.x).clamp(0, w - width);
    let top = i64::from(work.top) + scale(saved.y).clamp(0, h - height);
    Some(RECT {
        left: left as i32,
        top: top as i32,
        right: (left + width) as i32,
        bottom: (top + height) as i32,
    })
}

pub fn install(hwnd: HWND) {
    let saved = STATE.with_borrow(|state| state.as_ref().and_then(|s| s.saved.clone()));
    if let Some(saved) = saved {
        let mut monitors: Vec<Monitor> = Vec::new();
        unsafe {
            EnumDisplayMonitors(
                null_mut(),
                std::ptr::null(),
                Some(collect_monitor),
                (&mut monitors as *mut Vec<Monitor>) as LPARAM,
            )
        };
        let monitor = monitors
            .iter()
            .find(|m| m.device == saved.monitor)
            .or_else(|| {
                monitors
                    .iter()
                    .find(|m| m.info.dwFlags & MONITORINFOF_PRIMARY != 0)
            });
        if let Some(monitor) = monitor
            && let Some(r) = restore_rect(&saved, monitor.info.rcWork, monitor.dpi)
        {
            // CPUI has not shown the window yet. Do not activate it or unhide a tray launch.
            unsafe {
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                )
            };
        }
    }
    unsafe { SetWindowSubclass(hwnd, Some(placement_proc), 0x544F4402, 0) };
}

fn capture(hwnd: HWND) -> Option<Placement> {
    unsafe {
        if IsIconic(hwnd) != 0 || IsWindowVisible(hwnd) == 0 {
            return None;
        }
        let monitor = Monitor::from_handle(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST))?;
        let maximized = IsZoomed(hwnd) != 0;
        let (rect, reference) = if maximized {
            let mut placement: WINDOWPLACEMENT = zeroed();
            placement.length = size_of::<WINDOWPLACEMENT>() as u32;
            if GetWindowPlacement(hwnd, &mut placement) == 0 {
                return None;
            }
            // NormalPosition is in workspace coordinates (screen minus the taskbar offset).
            (placement.rcNormalPosition, monitor.info.rcMonitor)
        } else {
            let mut rect: RECT = zeroed();
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return None;
            }
            (rect, monitor.info.rcWork)
        };
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        if width <= 0 || height <= 0 {
            return None;
        }
        Some(Placement {
            monitor: monitor.device,
            saved_dpi: GetDpiForWindow(hwnd).max(48),
            x: rect.left - reference.left,
            y: rect.top - reference.top,
            width,
            height,
            maximized,
        })
    }
}

fn remember(hwnd: HWND) {
    if let Some(current) = capture(hwnd) {
        STATE.with_borrow_mut(|state| {
            if let Some(state) = state {
                state.latest = Some(current);
            }
        });
    }
}

// winit may finish the event loop before destroying the last native window when
// CPUI closes it programmatically (tray quit or update restart).
pub fn save() {
    STATE.with_borrow_mut(|state| {
        let Some(state) = state else {
            return;
        };
        if state.latest == state.saved {
            return;
        }
        if let Some(current) = &state.latest
            && write(&state.path, current).is_ok()
        {
            state.saved = Some(current.clone());
        }
    });
}

fn write(path: &Path, current: &Placement) -> io::Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    serde_json::to_writer(&mut temp, current)?;
    temp.persist(path)?;
    Ok(())
}

unsafe extern "system" fn placement_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    const SHOW_SAVED_MAXIMIZED: u32 = WM_APP + 0x2c9;
    match msg {
        SHOW_SAVED_MAXIMIZED => {
            let maximize = STATE.with_borrow_mut(|state| {
                state
                    .as_mut()
                    .is_some_and(|s| std::mem::take(&mut s.maximize_on_show))
            });
            if maximize {
                unsafe { ShowWindow(hwnd, SW_MAXIMIZE) };
            }
            return 0;
        }
        WM_CLOSE | WM_QUERYENDSESSION | WM_ENDSESSION | WM_DESTROY | WM_EXITSIZEMOVE => {
            remember(hwnd);
            save();
        }
        WM_NCDESTROY => {
            unsafe { RemoveWindowSubclass(hwnd, Some(placement_proc), id) };
        }
        _ => {}
    }
    let result = unsafe { DefSubclassProc(hwnd, msg, wp, lp) };
    if msg == WM_STYLECHANGING && wp == GWL_STYLE as usize && lp != 0 {
        // winit synchronizes WS_VISIBLE directly after its initial ShowWindow.
        if STATE.with_borrow(|state| state.as_ref().is_some_and(|s| s.maximize_on_show)) {
            unsafe { (*(lp as *mut STYLESTRUCT)).styleNew &= !WS_VISIBLE };
        }
    } else if msg == WM_WINDOWPOSCHANGING && lp != 0 {
        let pos = unsafe { &mut *(lp as *mut WINDOWPOS) };
        let pending = STATE.with_borrow(|state| state.as_ref().is_some_and(|s| s.maximize_on_show));
        // winit's first set_visible() also changes window styles after ShowWindow.
        // Defer our one show until it has finished, leaving the window hidden meanwhile.
        // A tray launch can suppress SWP_SHOWWINDOW before it reaches this hook.
        if pending
            && pos.flags & SWP_SHOWWINDOW != 0
            && unsafe { PostMessageW(hwnd, SHOW_SAVED_MAXIMIZED, 0, 0) != 0 }
        {
            pos.flags &= !SWP_SHOWWINDOW;
        }
    } else if msg == WM_WINDOWPOSCHANGED {
        remember(hwnd);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_scales_relative_to_work_area_and_fits_a_replacement_monitor() {
        let saved = Placement {
            monitor: "old".into(),
            saved_dpi: 120,
            x: 125,
            y: 50,
            width: 875,
            height: 625,
            maximized: false,
        };
        let work = RECT {
            left: -1980,
            top: 40,
            right: -60,
            bottom: 1120,
        };
        let r = restore_rect(&saved, work, 144).unwrap();
        assert_eq!((r.left, r.top, r.right, r.bottom), (-1830, 100, -780, 850));
        let offscreen = Placement {
            x: i32::MAX,
            y: i32::MIN,
            width: i32::MAX,
            height: 1,
            ..saved
        };
        let small = RECT {
            left: 0,
            top: 0,
            right: 800,
            bottom: 560,
        };
        let r = restore_rect(&offscreen, small, 96).unwrap();
        assert_eq!((r.left, r.top, r.right, r.bottom), (0, 0, 800, 320));
    }
}
