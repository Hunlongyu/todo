//! Synchronous HTTPS for the updater's background worker.

#[cfg(windows)]
pub(super) use windows::get;

#[cfg(not(windows))]
pub(super) fn get(_: &str, _: usize) -> std::io::Result<Vec<u8>> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "仅 Windows 支持自动更新",
    ))
}

#[cfg(windows)]
mod windows {
    use std::{
        ffi::c_void,
        io::{self, ErrorKind},
        ptr::{null, null_mut},
        time::{Duration, Instant},
    };
    use windows_sys::Win32::Networking::WinHttp::*;

    struct Handle(*mut c_void);

    impl Handle {
        fn new(raw: *mut c_void) -> io::Result<Self> {
            if raw.is_null() {
                Err(io::Error::last_os_error())
            } else {
                Ok(Self(raw))
            }
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }

    fn check(success: i32) -> io::Result<()> {
        if success == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn github_target(url: &str) -> io::Result<(&str, &str)> {
        let invalid = || io::Error::new(ErrorKind::InvalidData, "更新文件地址无效");
        let rest = url.strip_prefix("https://").ok_or_else(invalid)?;
        let (host, path) = rest.split_at(rest.find('/').ok_or_else(invalid)?);
        if !matches!(
            host,
            "github.com"
                | "api.github.com"
                | "release-assets.githubusercontent.com"
                | "objects.githubusercontent.com"
        ) || !path
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'\\' | b'#'))
            || path.starts_with("//")
        {
            return Err(invalid());
        }
        Ok((host, path))
    }

    fn location(request: &Handle) -> io::Result<String> {
        // GitHub's signed asset URLs can be a few kilobytes. Reject oversized headers.
        let mut buf = [0u16; 8192];
        let mut bytes = size_of_val(&buf) as u32;
        check(unsafe {
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_LOCATION,
                null(),
                buf.as_mut_ptr().cast(),
                &mut bytes,
                null_mut(),
            )
        })?;
        String::from_utf16(&buf[..bytes as usize / 2])
            .map_err(|_| io::Error::new(ErrorKind::InvalidData, "更新下载重定向无效"))
    }

    pub(crate) fn get(url: &str, limit: usize) -> io::Result<Vec<u8>> {
        let agent = wide(concat!("todo/", env!("CARGO_PKG_VERSION")));
        let session = Handle::new(unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            )
        })?;
        check(unsafe { WinHttpSetTimeouts(session.0, 8_000, 10_000, 10_000, 20_000) })?;
        // Validate each redirect before following it, including its HTTPS scheme and host.
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        check(unsafe {
            WinHttpSetOption(
                session.0,
                WINHTTP_OPTION_REDIRECT_POLICY,
                (&raw const policy).cast(),
                size_of_val(&policy) as u32,
            )
        })?;
        let deadline = Instant::now() + Duration::from_secs(120);
        let mut target = url.to_owned();
        for _ in 0..6 {
            let (host, path) = github_target(&target)?;
            let connection =
                Handle::new(unsafe { WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0) })?;
            let accept = [windows_sys::w!("*/*"), null()];
            let request = Handle::new(unsafe {
                WinHttpOpenRequest(
                    connection.0,
                    windows_sys::w!("GET"),
                    wide(path).as_ptr(),
                    null(),
                    null(),
                    accept.as_ptr(),
                    WINHTTP_FLAG_SECURE,
                )
            })?;
            check(unsafe { WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) })?;
            check(unsafe { WinHttpReceiveResponse(request.0, null_mut()) })?;
            let mut status = 0u32;
            let mut bytes = size_of_val(&status) as u32;
            check(unsafe {
                WinHttpQueryHeaders(
                    request.0,
                    WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                    null(),
                    (&raw mut status).cast(),
                    &mut bytes,
                    null_mut(),
                )
            })?;
            match status {
                301 | 302 | 303 | 307 | 308 => {
                    let next = location(&request)?;
                    target = if next.starts_with('/') {
                        format!("https://{host}{next}")
                    } else {
                        next
                    };
                }
                200 => {
                    let mut result = Vec::new();
                    let mut chunk = [0u8; 16 * 1024];
                    loop {
                        if Instant::now() > deadline {
                            return Err(io::Error::new(ErrorKind::TimedOut, "下载更新超时"));
                        }
                        let mut read = 0;
                        check(unsafe {
                            WinHttpReadData(
                                request.0,
                                chunk.as_mut_ptr().cast(),
                                chunk.len() as u32,
                                &mut read,
                            )
                        })?;
                        if read == 0 {
                            return Ok(result);
                        }
                        if read as usize > limit - result.len() {
                            return Err(io::Error::new(
                                ErrorKind::InvalidData,
                                "更新文件超出大小限制",
                            ));
                        }
                        result.extend_from_slice(&chunk[..read as usize]);
                    }
                }
                _ => return Err(io::Error::other(format!("更新服务器返回 HTTP {status}"))),
            }
        }
        Err(io::Error::new(ErrorKind::InvalidData, "更新下载重定向过多"))
    }

    #[cfg(test)]
    mod tests {
        use super::github_target;

        #[test]
        fn accepts_only_https_github_update_targets() {
            assert!(
                github_target("https://release-assets.githubusercontent.com/a/b?sig=a%2Fb").is_ok()
            );
            for invalid in [
                "http://github.com/file",
                "https://github.com.example/file",
                "https://github.com@other.example/file",
                "https://github.com//other.example/file",
                "https://github.com/file\0suffix",
            ] {
                assert!(github_target(invalid).is_err(), "{invalid:?}");
            }
        }
    }
}
