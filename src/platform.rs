//! Integrated title bar with Windows' own caption buttons.

#[cfg(windows)]
mod native {
    use std::cell::Cell;
    use std::io;
    use std::mem::{size_of, zeroed};
    use std::ptr::{null, null_mut};
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Dwm::{
        DWMNCRP_ENABLED, DWMWA_CAPTION_BUTTON_BOUNDS, DWMWA_CAPTION_COLOR, DWMWA_COLOR_DEFAULT,
        DWMWA_NCRENDERING_POLICY, DwmDefWindowProc, DwmExtendFrameIntoClientArea,
        DwmGetWindowAttribute, DwmSetWindowAttribute,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        BLACKNESS, GetDC, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect,
        PatBlt, ReleaseDC, ScreenToClient,
    };
    use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
    use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    use windows_sys::Win32::UI::Controls::MARGINS;
    use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    use windows_sys::w;

    const INSTANCE_NAME: *const u16 = w!("Local\\QingTodo-490099f8-b9ae-48cc-9980-faa49522509d");
    const WINDOW_MARK: *const u16 = w!("QingTodo.MainWindow.490099f8-b9ae-48cc-9980-faa49522509d");
    const SUBCLASS_ID: usize = 1;

    #[derive(Clone, Copy, Default)]
    struct TitleBar {
        drag_left: f32,
        height: f32,
        modal_open: bool,
    }

    thread_local! {
        static WINDOW: Cell<HWND> = const { Cell::new(null_mut()) };
        static TITLE_BAR: Cell<TitleBar> = Cell::new(TitleBar::default());
        static FRAME_MARGINS: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
        static HIDDEN_TOP: Cell<i32> = const { Cell::new(0) };
        static WINDOW_ICONS: Cell<[HICON; 2]> = const { Cell::new([null_mut(); 2]) };
    }

    pub struct Instance(HANDLE);

    impl Drop for Instance {
        fn drop(&mut self) {
            // Only this value owns the handle returned by CreateMutexW.
            unsafe { CloseHandle(self.0) };
        }
    }

    pub fn single_instance(activate_existing: bool) -> io::Result<Option<Instance>> {
        let (mutex, last_error) = unsafe {
            let handle = CreateMutexW(null(), 0, INSTANCE_NAME);
            (handle, GetLastError())
        };
        if mutex.is_null() {
            return Err(io::Error::from_raw_os_error(last_error as i32));
        }
        let guard = Instance(mutex);
        if last_error != ERROR_ALREADY_EXISTS {
            return Ok(Some(guard));
        }
        drop(guard);
        if !activate_existing {
            return Ok(None);
        }

        // A second launch can arrive before the first one has painted its first frame.
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            let mut previous: HWND = null_mut();
            unsafe { EnumWindows(Some(find_previous), &mut previous as *mut HWND as LPARAM) };
            if !previous.is_null() {
                unsafe {
                    PostMessageW(previous, crate::tray::OPEN_WINDOW, 0, 0);
                    if IsIconic(previous) != 0 {
                        ShowWindowAsync(previous, SW_RESTORE);
                    } else if IsWindowVisible(previous) == 0 {
                        ShowWindowAsync(previous, SW_SHOW);
                    }
                    SetForegroundWindow(previous);
                }
                break;
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(60));
        }
        Ok(None)
    }

    unsafe extern "system" fn find_previous(hwnd: HWND, arg: LPARAM) -> BOOL {
        if unsafe { !GetPropW(hwnd, WINDOW_MARK).is_null() } {
            unsafe { *(arg as *mut HWND) = hwnd };
            return 0;
        }
        1
    }

    struct WindowSearch<'a> {
        title: &'a [u16],
        found: HWND,
    }

    unsafe extern "system" fn find_own_window(hwnd: HWND, arg: LPARAM) -> BOOL {
        // EnumThreadWindows enumerates only top-level windows of our own GUI thread.
        let search = unsafe { &mut *(arg as *mut WindowSearch<'_>) };
        let mut title = [0; 256];
        let len = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) };
        if len > 0 && &title[..len as usize] == search.title {
            search.found = hwnd;
            return 0;
        }
        1
    }

    pub fn window_chrome(title: &str, drag_left: f32, bar_height: f32, modal_open: bool) -> f32 {
        TITLE_BAR.set(TitleBar {
            drag_left,
            height: bar_height,
            modal_open,
        });
        let hwnd = WINDOW.get();
        if !hwnd.is_null() {
            update_frame(hwnd, false);
            return HIDDEN_TOP.get() as f32 * 96.0
                / unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
        }

        // CPUI creates the window hidden, builds its first frame, then shows it.
        // Install the subclass during that frame, on the window's owning thread.
        let title: Vec<u16> = title.encode_utf16().collect();
        let mut search = WindowSearch {
            title: &title,
            found: null_mut(),
        };
        unsafe {
            EnumThreadWindows(
                GetCurrentThreadId(),
                Some(find_own_window),
                &mut search as *mut WindowSearch<'_> as LPARAM,
            );
            let hwnd = search.found;
            if hwnd.is_null() || SetWindowSubclass(hwnd, Some(frame_proc), SUBCLASS_ID, 0) == 0 {
                return 0.0;
            }
            WINDOW.set(hwnd);
            SetPropW(hwnd, WINDOW_MARK, hwnd);
            set_window_icons(hwnd, GetDpiForWindow(hwnd));
            update_frame(hwnd, true);
            // Recalculate the frame while retaining the standard resizable window styles
            // for Aero Snap, the system menu and native minimize/maximize behavior.
            // CPUI requested a client size; carry it across removal of the old frame.
            let mut size: RECT = zeroed();
            let mut flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
            if GetClientRect(hwnd, &mut size) == 0 || IsZoomed(hwnd) != 0 || IsIconic(hwnd) != 0 {
                flags |= SWP_NOSIZE;
            }
            SetWindowPos(hwnd, null_mut(), 0, 0, size.right, size.bottom, flags);
            crate::window_placement::install(hwnd);
            crate::desktop::attach_tray(hwnd);
        }
        0.0
    }

    fn set_window_icons(hwnd: HWND, dpi: u32) {
        // Resource group 1 is the same multi-size ICO that Explorer reads from the EXE.
        let instance = unsafe { GetWindowLongPtrW(hwnd, GWLP_HINSTANCE) } as HINSTANCE;
        let mut icons = WINDOW_ICONS.get();
        for (slot, (kind, width, height)) in icons.iter_mut().zip([
            (ICON_SMALL, SM_CXSMICON, SM_CYSMICON),
            (ICON_BIG, SM_CXICON, SM_CYICON),
        ]) {
            unsafe {
                let icon = LoadImageW(
                    instance,
                    std::ptr::without_provenance::<u16>(1),
                    IMAGE_ICON,
                    GetSystemMetricsForDpi(width, dpi.max(96)),
                    GetSystemMetricsForDpi(height, dpi.max(96)),
                    0,
                );
                if !icon.is_null() {
                    SendMessageW(hwnd, WM_SETICON, kind as WPARAM, icon as LPARAM);
                    if !slot.is_null() {
                        DestroyIcon(*slot);
                    }
                    *slot = icon;
                }
            }
        }
        WINDOW_ICONS.set(icons);
    }

    fn update_frame(hwnd: HWND, force: bool) {
        let inset = i32::from(unsafe { IsZoomed(hwnd) } == 0);
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
        let top = (TITLE_BAR.get().height * dpi as f32 / 96.0).ceil() as i32 + HIDDEN_TOP.get();
        if FRAME_MARGINS.replace(Some((inset, top))) == Some((inset, top)) && !force {
            return;
        }
        let margins = MARGINS {
            cxLeftWidth: inset,
            cxRightWidth: inset,
            cyTopHeight: top,
            cyBottomHeight: inset,
        };
        let policy = DWMNCRP_ENABLED;
        unsafe {
            let mut contrast: HIGHCONTRASTW = zeroed();
            contrast.cbSize = size_of::<HIGHCONTRASTW>() as u32;
            SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                contrast.cbSize,
                (&mut contrast as *mut HIGHCONTRASTW).cast(),
                0,
            );
            let rgb = crate::ui::PAPER_RGB;
            let color = if contrast.dwFlags & HCF_HIGHCONTRASTON != 0 {
                DWMWA_COLOR_DEFAULT
            } else {
                rgb.swap_bytes() >> 8 // COLORREF uses 0x00BBGGRR.
            };
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_COLOR as u32,
                (&color as *const u32).cast(),
                size_of::<u32>() as u32,
            );
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_NCRENDERING_POLICY as u32,
                (&policy as *const i32).cast(),
                size_of::<i32>() as u32,
            );
            DwmExtendFrameIntoClientArea(hwnd, &margins);
        }
    }

    fn reveal_caption_buttons(hwnd: HWND) {
        // CPUI presents opaque pixels to the window DC. Clear only the system button
        // strip to transparent black so DWM can composite its glyphs and hover states.
        unsafe {
            let mut bounds: RECT = zeroed();
            let mut window: RECT = zeroed();
            let mut client: RECT = zeroed();
            if DwmGetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_BUTTON_BOUNDS as u32,
                (&mut bounds as *mut RECT).cast(),
                size_of::<RECT>() as u32,
            ) < 0
                || bounds.right <= bounds.left
                || bounds.bottom <= bounds.top
                || GetWindowRect(hwnd, &mut window) == 0
                || GetClientRect(hwnd, &mut client) == 0
            {
                return;
            }
            let mut origin = POINT {
                x: window.left + bounds.left,
                y: window.top + bounds.top,
            };
            if ScreenToClient(hwnd, &mut origin) != 0 {
                let dc = GetDC(hwnd);
                if !dc.is_null() {
                    PatBlt(
                        dc,
                        origin.x,
                        origin.y,
                        client.right - origin.x,
                        bounds.bottom - bounds.top + HIDDEN_TOP.get(),
                        BLACKNESS,
                    );
                    ReleaseDC(hwnd, dc);
                }
            }
        }
    }

    fn screen_point(lparam: LPARAM) -> POINT {
        POINT {
            x: lparam as i16 as i32,
            y: (lparam >> 16) as i16 as i32,
        }
    }

    fn hit_test(hwnd: HWND, lparam: LPARAM) -> LRESULT {
        let mut pt = screen_point(lparam);
        let mut client: RECT = unsafe { zeroed() };
        unsafe {
            if ScreenToClient(hwnd, &mut pt) == 0 || GetClientRect(hwnd, &mut client) == 0 {
                return HTCLIENT as LRESULT;
            }
        }
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
        if unsafe { IsZoomed(hwnd) } == 0 {
            let metrics = |index| unsafe { GetSystemMetricsForDpi(index, dpi) };
            let bx = metrics(SM_CXSIZEFRAME) + metrics(SM_CXPADDEDBORDER);
            let by = metrics(SM_CYSIZEFRAME) + metrics(SM_CXPADDEDBORDER);
            let left = pt.x < bx;
            let right = pt.x >= client.right - bx;
            let top = pt.y < by;
            let bottom = pt.y >= client.bottom - by;
            let edge = match (left, right, top, bottom) {
                (true, _, true, _) => HTTOPLEFT,
                (_, true, true, _) => HTTOPRIGHT,
                (true, _, _, true) => HTBOTTOMLEFT,
                (_, true, _, true) => HTBOTTOMRIGHT,
                (true, _, _, _) => HTLEFT,
                (_, true, _, _) => HTRIGHT,
                (_, _, true, _) => HTTOP,
                (_, _, _, true) => HTBOTTOM,
                _ => HTCLIENT,
            };
            if edge != HTCLIENT {
                return edge as LRESULT;
            }
        }
        let bar = TITLE_BAR.get();
        let pixels = |dip: f32| (dip * dpi as f32 / 96.0).round() as i32;
        if !bar.modal_open
            && pt.y < pixels(bar.height) + HIDDEN_TOP.get()
            && pt.x >= pixels(bar.drag_left)
        {
            return HTCAPTION as LRESULT;
        }
        HTCLIENT as LRESULT
    }

    unsafe extern "system" fn frame_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _: usize,
        _: usize,
    ) -> LRESULT {
        match msg {
            WM_DPICHANGED => set_window_icons(hwnd, (wparam & 0xffff) as u32),
            WM_DWMCOMPOSITIONCHANGED | WM_THEMECHANGED | WM_SETTINGCHANGE => {
                update_frame(hwnd, true)
            }
            WM_SIZE if wparam as u32 != SIZE_MINIMIZED => update_frame(hwnd, false),
            WM_NCCALCSIZE => {
                // The first field of NCCALCSIZE_PARAMS is the proposed window RECT;
                // with wparam == 0 the parameter is a RECT directly.
                HIDDEN_TOP.set(0);
                if lparam != 0 && unsafe { IsZoomed(hwnd) } != 0 {
                    let bounds = unsafe { &mut *(lparam as *mut RECT) };
                    let monitor = unsafe { MonitorFromRect(bounds, MONITOR_DEFAULTTONEAREST) };
                    let mut info: MONITORINFO = unsafe { zeroed() };
                    info.cbSize = size_of::<MONITORINFO>() as u32;
                    if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
                        // DWM only handles caption input if the client starts at the
                        // proposed outer top. Windows maximizes across the top border.
                        let top = bounds.top;
                        *bounds = info.rcWork;
                        bounds.top = top;
                        HIDDEN_TOP.set((info.rcWork.top - top).max(0));
                    }
                }
                return 0;
            }
            WM_PAINT => {
                let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
                reveal_caption_buttons(hwnd);
                return result;
            }
            WM_NCDESTROY => {
                WINDOW.set(null_mut());
                FRAME_MARGINS.set(None);
                HIDDEN_TOP.set(0);
                unsafe {
                    RemovePropW(hwnd, WINDOW_MARK);
                    RemoveWindowSubclass(hwnd, Some(frame_proc), SUBCLASS_ID);
                    let result = DefSubclassProc(hwnd, msg, wparam, lparam);
                    for icon in WINDOW_ICONS.replace([null_mut(); 2]) {
                        if !icon.is_null() {
                            DestroyIcon(icon);
                        }
                    }
                    return result;
                }
            }
            _ => {}
        }
        // Let Windows own button hit tests, tracking, clicks and mouse-leave cleanup.
        let mut result = 0;
        if unsafe { DwmDefWindowProc(hwnd, msg, wparam, lparam, &mut result) } != 0 {
            return result;
        }
        if msg == WM_NCHITTEST {
            return hit_test(hwnd, lparam);
        }
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }
}

#[cfg(not(windows))]
mod native {
    pub fn single_instance(_: bool) -> std::io::Result<Option<()>> {
        Ok(Some(()))
    }
    pub fn window_chrome(_: &str, _: f32, _: f32, _: bool) -> f32 {
        0.0
    }
}

pub use native::*;
