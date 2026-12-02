//! Windows notification-area icon for background startup and minimize-to-tray.

use std::{cell::Cell, mem::zeroed, ptr::null};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    UI::{Shell::*, WindowsAndMessaging::*},
};
use windows_sys::w;

const SUBCLASS: usize = 0x544f4403;
const ICON_ID: u32 = 1;
const TRAY_EVENT: u32 = WM_APP + 0x510;
const HIDE_MINIMIZED: u32 = WM_APP + 0x511;
pub(crate) const OPEN_WINDOW: u32 = WM_APP + 0x512;
const EXIT_FROM_TRAY: u32 = WM_APP + 0x513;

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static ICON_PRESENT: Cell<bool> = const { Cell::new(false) };
    static START_HIDDEN: Cell<bool> = const { Cell::new(false) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

pub(crate) fn set_enabled(enabled: bool) {
    ENABLED.set(enabled);
}

pub(crate) fn install(hwnd: HWND, start_hidden: bool, enabled: bool) {
    if unsafe { SetWindowSubclass(hwnd, Some(tray_proc), SUBCLASS, 0) } == 0 {
        return;
    }
    ENABLED.set(enabled);
    TASKBAR_CREATED.set(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
    if start_hidden && ensure_icon(hwnd) {
        // CPUI unconditionally shows the HWND after its first frame.
        START_HIDDEN.set(true);
        if unsafe { IsWindowVisible(hwnd) } != 0 {
            unsafe { ShowWindow(hwnd, SW_HIDE) };
        }
    }
}

fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: ICON_ID,
        ..unsafe { zeroed() }
    }
}

fn ensure_icon(hwnd: HWND) -> bool {
    if ICON_PRESENT.get() {
        return true;
    }
    let mut icon = icon_data(hwnd);
    icon.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    icon.uCallbackMessage = TRAY_EVENT;
    icon.hIcon = unsafe { SendMessageW(hwnd, WM_GETICON, ICON_SMALL as usize, 0) } as HICON;
    if icon.hIcon.is_null() {
        icon.hIcon = unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) };
    }
    let tip = concat!(env!("CARGO_PKG_NAME"), "\r\nv", env!("CARGO_PKG_VERSION"));
    let capacity = icon.szTip.len() - 1;
    for (dest, ch) in icon.szTip[..capacity].iter_mut().zip(tip.encode_utf16()) {
        *dest = ch;
    }
    if unsafe { Shell_NotifyIconW(NIM_ADD, &icon) } == 0 {
        return false;
    }
    icon.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    unsafe { Shell_NotifyIconW(NIM_SETVERSION, &icon) };
    ICON_PRESENT.set(true);
    true
}

fn remove_icon(hwnd: HWND) {
    if ICON_PRESENT.replace(false) {
        unsafe { Shell_NotifyIconW(NIM_DELETE, &icon_data(hwnd)) };
    }
}

fn show(hwnd: HWND) {
    START_HIDDEN.set(false);
    unsafe {
        let command = if IsIconic(hwnd) != 0 {
            SW_RESTORE
        } else {
            SW_SHOW
        };
        ShowWindow(hwnd, command);
        SetForegroundWindow(hwnd);
    }
    remove_icon(hwnd);
}

fn menu(hwnd: HWND, point: POINT) {
    unsafe {
        let popup = CreatePopupMenu();
        if popup.is_null() {
            return;
        }
        AppendMenuW(popup, MF_STRING, 1, w!("打开 todo"));
        AppendMenuW(popup, MF_STRING, 2, w!("退出"));
        SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(
            popup,
            TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(popup);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        match command {
            1 => show(hwnd),
            2 => {
                PostMessageW(hwnd, EXIT_FROM_TRAY, 0, 0);
            }
            _ => {
                Shell_NotifyIconW(NIM_SETFOCUS, &icon_data(hwnd));
            }
        }
    }
}

unsafe extern "system" fn tray_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    match msg {
        WM_STYLECHANGING if START_HIDDEN.get() && wp as i32 == GWL_STYLE && lp != 0 => {
            // winit also reapplies its visible style after its first ShowWindow.
            // ShowWindow suppression alone leaves a visible window on some hosts.
            unsafe { (*(lp as *mut STYLESTRUCT)).styleNew &= !WS_VISIBLE };
        }
        WM_WINDOWPOSCHANGING if START_HIDDEN.get() && lp != 0 => {
            let pos = unsafe { &mut *(lp as *mut WINDOWPOS) };
            if pos.flags & SWP_SHOWWINDOW != 0 {
                pos.flags = (pos.flags & !SWP_SHOWWINDOW) | SWP_NOACTIVATE;
            }
        }
        WM_CLOSE if ENABLED.get() => {
            // Follow the minimize button, including its taskbar fallback if Explorer is unavailable.
            return unsafe { SendMessageW(hwnd, WM_SYSCOMMAND, SC_MINIMIZE as WPARAM, 0) };
        }
        EXIT_FROM_TRAY => {
            // Let CPUI save pending edits and decide whether the window can close.
            return unsafe { DefSubclassProc(hwnd, WM_CLOSE, 0, 0) };
        }
        WM_SYSCOMMAND if wp & 0xfff0 == SC_MINIMIZE as usize && ENABLED.get() => {
            if ensure_icon(hwnd) {
                unsafe { ShowWindow(hwnd, SW_HIDE) };
                return 0;
            }
        }
        WM_SIZE if wp == SIZE_MINIMIZED as usize && ENABLED.get() => {
            // Direct ShowWindow(SW_MINIMIZE) may bypass WM_SYSCOMMAND.
            unsafe { PostMessageW(hwnd, HIDE_MINIMIZED, 0, 0) };
        }
        HIDE_MINIMIZED => {
            if ENABLED.get() && unsafe { IsIconic(hwnd) } != 0 && ensure_icon(hwnd) {
                unsafe { ShowWindow(hwnd, SW_HIDE) };
            }
            return 0;
        }
        OPEN_WINDOW => {
            show(hwnd);
            return 0;
        }
        TRAY_EVENT if ICON_PRESENT.get() => {
            let event = lp as u32 & 0xffff;
            let v4 = (lp as u32 >> 16) == ICON_ID;
            if (v4 && (event == NIN_SELECT || event == (NIN_SELECT | NINF_KEY)))
                || (!v4 && event == WM_LBUTTONUP)
            {
                show(hwnd);
            } else if (v4 && event == WM_CONTEXTMENU) || (!v4 && event == WM_RBUTTONUP) {
                let mut point = POINT {
                    x: wp as i16 as i32,
                    y: (wp >> 16) as i16 as i32,
                };
                if !v4 {
                    unsafe { GetCursorPos(&mut point) };
                }
                menu(hwnd, point);
            }
            return 0;
        }
        WM_WINDOWPOSCHANGED if lp != 0 => {
            if unsafe { (*(lp as *const WINDOWPOS)).flags & SWP_SHOWWINDOW != 0 }
                && unsafe { IsIconic(hwnd) } == 0
            {
                remove_icon(hwnd);
            }
        }
        WM_NCDESTROY => {
            remove_icon(hwnd);
            START_HIDDEN.set(false);
            unsafe { RemoveWindowSubclass(hwnd, Some(tray_proc), id) };
        }
        m if m != 0 && TASKBAR_CREATED.get() == m && ICON_PRESENT.replace(false) => {
            if !ensure_icon(hwnd) {
                // Explorer no longer owns the old icon. Keep the program reachable.
                show(hwnd);
            }
            return 0;
        }
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;

    #[test]
    fn close_keeps_the_window_alive_until_tray_quit_or_the_option_is_disabled() {
        for exit_message in [EXIT_FROM_TRAY, WM_CLOSE] {
            unsafe {
                let hwnd = CreateWindowExW(
                    0,
                    w!("STATIC"),
                    null(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    null_mut(),
                    null_mut(),
                    null(),
                );
                assert!(!hwnd.is_null());
                install(hwnd, false, true);
                // A message-only window exercises our real subclass without using the desktop tray.
                ICON_PRESENT.set(true);
                SendMessageW(hwnd, WM_CLOSE, 0, 0);
                assert_ne!(IsWindow(hwnd), 0);
                ICON_PRESENT.set(false);
                if exit_message == WM_CLOSE {
                    set_enabled(false);
                }
                SendMessageW(hwnd, exit_message, 0, 0);
                assert_eq!(IsWindow(hwnd), 0);
            }
        }
    }
}
