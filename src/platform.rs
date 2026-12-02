//! Attach the application icon, tray and placement to the standard Windows frame.

#[cfg(windows)]
mod native {
    use std::cell::Cell;
    use std::io;
    use std::ptr::{null, null_mut};
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Gdi::InvalidateRect;
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW,
    };
    use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
    use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    use windows_sys::w;

    const INSTANCE_NAME: *const u16 = w!("Local\\QingTodo-490099f8-b9ae-48cc-9980-faa49522509d");
    const WINDOW_MARK: *const u16 = w!("QingTodo.MainWindow.490099f8-b9ae-48cc-9980-faa49522509d");
    const SUBCLASS_ID: usize = 1;

    thread_local! {
        static WINDOW: Cell<HWND> = const { Cell::new(null_mut()) };
        static WINDOW_ICONS: Cell<[HICON; 2]> = const { Cell::new([null_mut(); 2]) };
        static MOTION_PREFERENCE: Cell<Option<bool>> = const { Cell::new(None) };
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

    pub fn attach_window(title: &str) {
        if !WINDOW.get().is_null() {
            return;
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
            if hwnd.is_null() || SetWindowSubclass(hwnd, Some(window_proc), SUBCLASS_ID, 0) == 0 {
                return;
            }
            WINDOW.set(hwnd);
            MOTION_PREFERENCE.set(Some(client_animations_enabled()));
            SetPropW(hwnd, WINDOW_MARK, hwnd);
            set_window_icons(hwnd, GetDpiForWindow(hwnd));
            crate::window_placement::install(hwnd);
            crate::desktop::attach_tray(hwnd);
        }
    }

    pub fn take_motion_preference() -> Option<bool> {
        MOTION_PREFERENCE.take()
    }

    fn client_animations_enabled() -> bool {
        // Remote Desktop can turn off session effects even when the user's saved
        // animation preference is on. Use that preference for our UI in this case.
        if unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0
            && let Some(enabled) = saved_client_animations()
        {
            return enabled;
        }
        let mut enabled: BOOL = 1;
        unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut enabled as *mut BOOL).cast(),
                0,
            );
        }
        enabled != 0
    }

    fn saved_client_animations() -> Option<bool> {
        let mut mask = [0u8; 8];
        let mut size = mask.len() as u32;
        let result = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!("Control Panel\\Desktop"),
                w!("UserPreferencesMask"),
                RRF_RT_REG_BINARY,
                null_mut(),
                mask.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if result != ERROR_SUCCESS {
            return None;
        }
        client_animations_from_mask(mask.get(..size as usize)?)
    }

    fn client_animations_from_mask(mask: &[u8]) -> Option<bool> {
        // UserPreferencesMask stores UIEffects in bit 31 and ClientAreaAnimation in bit 33.
        let [_, _, _, effects, animations, ..] = mask else {
            return None;
        };
        Some(effects & 0x80 != 0 && animations & 0x02 != 0)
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

    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _: usize,
        _: usize,
    ) -> LRESULT {
        match msg {
            WM_DPICHANGED => set_window_icons(hwnd, (wparam & 0xffff) as u32),
            WM_SETTINGCHANGE | WM_DISPLAYCHANGE => {
                MOTION_PREFERENCE.set(Some(client_animations_enabled()));
                unsafe { InvalidateRect(hwnd, null(), 0) };
            }
            WM_NCDESTROY => {
                WINDOW.set(null_mut());
                unsafe {
                    RemovePropW(hwnd, WINDOW_MARK);
                    RemoveWindowSubclass(hwnd, Some(window_proc), SUBCLASS_ID);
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
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }

    #[cfg(test)]
    mod tests {
        use super::client_animations_from_mask;

        #[test]
        fn remote_motion_respects_saved_effects_and_animation_flags() {
            let mut profile = [0x9e, 0x1e, 0x07, 0x80, 0x12, 0, 0, 0];
            assert_eq!(client_animations_from_mask(&profile), Some(true));
            assert_eq!(client_animations_from_mask(&profile[..4]), None);
            profile[4] &= !0x02;
            assert_eq!(client_animations_from_mask(&profile), Some(false));
            profile[4] |= 0x02;
            profile[3] &= !0x80;
            assert_eq!(client_animations_from_mask(&profile), Some(false));
        }
    }
}

#[cfg(not(windows))]
mod native {
    pub fn single_instance(_: bool) -> std::io::Result<Option<()>> {
        Ok(Some(()))
    }
    pub fn attach_window(_: &str) {}
    pub fn take_motion_preference() -> Option<bool> {
        None
    }
}

pub use native::*;
