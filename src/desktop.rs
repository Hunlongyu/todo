use crate::model::{self, DataDirectory};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[derive(Clone, Copy, Default)]
pub(crate) struct DesktopPreferences {
    pub minimize_to_tray: bool,
    pub autostart: bool,
    pub portable: bool,
    pub portable_active: bool,
}

struct Environment {
    directory: PathBuf,
    portable_active: bool,
    executable: PathBuf,
    start_hidden: bool,
}

const TRAY_PREFERENCE: &str = "minimize-to-tray";
static ENV: OnceLock<Environment> = OnceLock::new();

pub(crate) fn init(directory: &DataDirectory, start_hidden: bool) -> io::Result<()> {
    ENV.set(Environment {
        directory: directory.path.clone(),
        portable_active: directory.portable,
        executable: std::env::current_exe()?,
        start_hidden,
    })
    .map_err(|_| io::Error::other("桌面设置已初始化"))
}

fn environment() -> io::Result<&'static Environment> {
    ENV.get()
        .ok_or_else(|| io::Error::other("桌面设置尚未初始化"))
}

pub(crate) fn data_directory() -> Option<&'static Path> {
    ENV.get().map(|env| env.directory.as_path())
}

#[cfg(test)]
thread_local! {
    static TEST_PREFS: std::cell::Cell<DesktopPreferences> = std::cell::Cell::default();
}

#[cfg(windows)]
pub(crate) fn attach_tray(hwnd: windows_sys::Win32::Foundation::HWND) {
    if let Some(env) = ENV.get() {
        crate::tray::install(
            hwnd,
            env.start_hidden,
            env.directory.join(TRAY_PREFERENCE).is_file(),
        );
    }
}

pub(crate) fn preferences() -> io::Result<DesktopPreferences> {
    #[cfg(test)]
    if ENV.get().is_none() {
        return Ok(TEST_PREFS.get());
    }
    let env = environment()?;
    Ok(DesktopPreferences {
        minimize_to_tray: env.directory.join(TRAY_PREFERENCE).try_exists()?,
        autostart: startup::enabled(&env.executable)?,
        portable: model::portable_enabled(&env.executable)?,
        portable_active: env.portable_active,
    })
}

pub(crate) fn set_portable(enabled: bool) -> io::Result<()> {
    #[cfg(test)]
    if ENV.get().is_none() {
        TEST_PREFS.set(DesktopPreferences {
            portable: enabled,
            ..TEST_PREFS.get()
        });
        return Ok(());
    }
    model::set_portable_mode(&environment()?.executable, enabled, |name| {
        std::env::var_os(name)
    })
}

pub(crate) fn set_minimize_to_tray(enabled: bool) -> io::Result<()> {
    #[cfg(test)]
    if ENV.get().is_none() {
        TEST_PREFS.set(DesktopPreferences {
            minimize_to_tray: enabled,
            ..TEST_PREFS.get()
        });
        return Ok(());
    }
    let path = environment()?.directory.join(TRAY_PREFERENCE);
    if enabled {
        fs::write(path, [])?;
    } else if let Err(error) = fs::remove_file(path)
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(error);
    }
    #[cfg(windows)]
    crate::tray::set_enabled(enabled);
    Ok(())
}

pub(crate) fn set_autostart(enabled: bool) -> io::Result<()> {
    #[cfg(test)]
    if ENV.get().is_none() {
        TEST_PREFS.set(DesktopPreferences {
            autostart: enabled,
            ..TEST_PREFS.get()
        });
        return Ok(());
    }
    startup::set(&environment()?.executable, enabled)
}

#[cfg(windows)]
mod startup {
    use std::{
        io,
        os::windows::ffi::OsStrExt,
        path::Path,
        ptr::{null, null_mut},
    };
    use windows_sys::{
        Win32::{
            Foundation::{
                ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS,
            },
            System::Registry::*,
        },
        w,
    };

    const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    const NAME: *const u16 = w!("Hunlongyu.todo");

    fn command(exe: &Path) -> Vec<u16> {
        std::iter::once(b'"' as u16)
            .chain(exe.as_os_str().encode_wide())
            .chain("\" --startup\0".encode_utf16())
            .collect()
    }

    struct Key(HKEY);

    impl Drop for Key {
        fn drop(&mut self) {
            unsafe {
                RegCloseKey(self.0);
            }
        }
    }

    fn check(code: u32) -> io::Result<()> {
        if code == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(code as i32))
        }
    }

    fn read(subkey: *const u16, name: *const u16, exe: &Path) -> io::Result<bool> {
        // Windows limits Run commands to 260 characters. A longer entry cannot be ours.
        let mut buf = [0u16; 261];
        let mut size = size_of_val(&buf) as u32;
        let code = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                subkey,
                name,
                RRF_RT_REG_SZ,
                null_mut(),
                buf.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if matches!(
            code,
            ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND | ERROR_MORE_DATA
        ) {
            return Ok(false);
        }
        check(code)?;
        Ok(buf.get(..size as usize / 2) == Some(&command(exe)[..]))
    }

    pub(super) fn enabled(exe: &Path) -> io::Result<bool> {
        read(RUN, NAME, exe)
    }

    pub(super) fn set(exe: &Path, enabled: bool) -> io::Result<()> {
        write(RUN, NAME, exe, enabled)
    }

    fn write(subkey: *const u16, name: *const u16, exe: &Path, enabled: bool) -> io::Result<()> {
        if !enabled {
            let code = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, subkey, name) };
            if matches!(code, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
                return Ok(());
            }
            return check(code);
        }
        let cmd = command(exe);
        if cmd.len() > 261 {
            return Err(io::Error::other("程序路径过长，Windows 无法登记启动项"));
        }
        let mut handle = null_mut();
        check(unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey,
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                null(),
                &mut handle,
                null_mut(),
            )
        })?;
        let key = Key(handle);
        check(unsafe {
            RegSetValueExW(
                key.0,
                name,
                0,
                REG_SZ,
                cmd.as_ptr().cast(),
                (cmd.len() * 2) as u32,
            )
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn quoted_login_command_round_trips_without_touching_windows_startup_settings() {
            let temp = tempfile::tempdir().unwrap();
            let name = temp.path().file_name().unwrap().to_string_lossy();
            let path: Vec<_> = format!("Software\\todo-test-{name}\0")
                .encode_utf16()
                .collect();
            let subkey = path.as_ptr();
            let exe = Path::new(r"C:\待办 软件\todo.exe");
            assert_eq!(
                String::from_utf16(&command(exe)).unwrap(),
                "\"C:\\待办 软件\\todo.exe\" --startup\0"
            );
            assert!(!read(subkey, NAME, exe).unwrap());
            write(subkey, NAME, exe, true).unwrap();
            assert!(read(subkey, NAME, exe).unwrap());
            write(subkey, NAME, exe, false).unwrap();
            assert!(!read(subkey, NAME, exe).unwrap());
            check(unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, subkey) }).unwrap();
        }
    }
}

#[cfg(not(windows))]
mod startup {
    use std::{io, path::Path};
    pub(super) fn enabled(_: &Path) -> io::Result<bool> {
        Ok(false)
    }
    pub(super) fn set(_: &Path, _: bool) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "仅 Windows 支持开机自启",
        ))
    }
}
