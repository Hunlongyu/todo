//! Synchronous HTTPS for the updater's background worker.

use std::{io, time::SystemTime};

use crate::update::UpdateTarget;

const RELEASES: &str = "https://github.com/Hunlongyu/todo/releases";
const MIRRORS: [&str; 3] = ["", "https://gh-proxy.org/", "https://gh-proxy.com/"];

// Accept a source only after validation. Some proxies serve HTTP 200 with a
// login page or a truncated file when their upstream download fails.
fn from_sources<T>(path: &str, mut attempt: impl FnMut(&str) -> io::Result<T>) -> io::Result<T> {
    let mut last = None;
    // Proxies cache the mutable "latest" redirect independently of GitHub. Share
    // a key for one minute, while leaving immutable versioned assets cacheable.
    let mirror_query = if path.starts_with("latest/download/") {
        let age = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default();
        format!("?check={}", age.as_secs() / 60)
    } else {
        String::new()
    };
    for prefix in MIRRORS {
        let query = if prefix.is_empty() { "" } else { &mirror_query };
        match attempt(&format!("{prefix}{RELEASES}/{path}{query}")) {
            Ok(value) => return Ok(value),
            Err(error) => last = Some(error),
        }
    }
    let error = last.expect("at least one update source");
    Err(io::Error::new(
        error.kind(),
        format!("官方源和备用镜像均未返回有效更新：{error}"),
    ))
}

pub(super) fn manifest<T>(
    target: UpdateTarget,
    validate: impl Fn(&[u8]) -> io::Result<T>,
) -> io::Result<T> {
    from_sources(target.manifest_path, |url| validate(&get(url, 8 * 1024)?))
}

pub(super) fn executable(
    target: UpdateTarget,
    version: &str,
    limit: usize,
    validate: impl Fn(&[u8]) -> io::Result<()>,
) -> io::Result<Vec<u8>> {
    let path = format!("download/v{version}/{}", target.executable);
    from_sources(&path, |url| {
        let bytes = get(url, limit)?;
        validate(&bytes)?;
        Ok(bytes)
    })
}

#[cfg(windows)]
use windows::get;

#[cfg(not(windows))]
fn get(_: &str, _: usize) -> std::io::Result<Vec<u8>> {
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

    fn update_target<'a>(url: &'a str, source: &str) -> io::Result<(&'a str, &'a str)> {
        let invalid = || io::Error::new(ErrorKind::InvalidData, "更新文件地址无效");
        let rest = url.strip_prefix("https://").ok_or_else(invalid)?;
        let (host, path) = rest.split_at(rest.find('/').ok_or_else(invalid)?);
        let github = matches!(host, "github.com" | "release-assets.githubusercontent.com");
        let same_mirror = host == source && matches!(host, "gh-proxy.org" | "gh-proxy.com");
        if !(github || same_mirror)
            || !path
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

    pub(super) fn get(url: &str, limit: usize) -> io::Result<Vec<u8>> {
        let (source, _) = url
            .strip_prefix("https://")
            .and_then(|rest| rest.split_once('/'))
            .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "更新文件地址无效"))?;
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
        let receive_timeout = if limit <= 8 * 1024 { 8_000 } else { 20_000 };
        check(unsafe { WinHttpSetTimeouts(session.0, 4_000, 5_000, 5_000, receive_timeout) })?;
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
        let deadline =
            Instant::now() + Duration::from_secs(if limit <= 8 * 1024 { 20 } else { 120 });
        let mut target = url.to_owned();
        for _ in 0..6 {
            if Instant::now() > deadline {
                return Err(io::Error::new(ErrorKind::TimedOut, "下载更新超时"));
            }
            let (host, path) = update_target(&target, source)?;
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
        use super::update_target;

        #[test]
        fn accepts_only_https_github_update_targets() {
            assert!(
                update_target(
                    "https://release-assets.githubusercontent.com/a/b?sig=a%2Fb",
                    "github.com"
                )
                .is_ok()
            );
            for mirror in ["gh-proxy.org", "gh-proxy.com"] {
                let url = format!(
                    "https://{mirror}/https://github.com/Hunlongyu/todo/releases/download/v0.2.0/todo.exe"
                );
                assert!(update_target(&url, mirror).is_ok());
                assert!(update_target(&url, "github.com").is_err());
            }
            for invalid in [
                "http://github.com/file",
                "https://github.com.example/file",
                "https://github.com@other.example/file",
                "https://github.com//other.example/file",
                "https://github.com/file\0suffix",
                "https://gh-proxy.org.example/file",
            ] {
                assert!(update_target(invalid, "github.com").is_err(), "{invalid:?}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_rate_limits_and_invalid_payloads_in_order() {
        let mut calls = vec![];
        let value = from_sources(UpdateTarget::ARM64.manifest_path, |url| {
            calls.push(url.to_owned());
            match calls.len() {
                1 => Err(io::Error::other("HTTP 429")),
                2 => Err(io::Error::new(io::ErrorKind::InvalidData, "清单签名错误")),
                _ => Ok(7),
            }
        })
        .unwrap();
        assert_eq!(value, 7);
        assert!(calls[0].starts_with("https://github.com/"));
        assert!(calls[0].ends_with("/latest/download/update-arm64.json"));
        assert!(calls[1].starts_with("https://gh-proxy.org/"));
        assert!(calls[2].starts_with("https://gh-proxy.com/"));
        let first_query = calls[1].split_once("?check=").unwrap().1;
        assert!(first_query.parse::<u64>().is_ok());
        assert_eq!(calls[2].split_once("?check=").unwrap().1, first_query);
    }

    #[test]
    fn returns_on_first_valid_response_and_reports_total_failure() {
        let mut calls = 0;
        from_sources("download/v1.0.0/todo.exe", |_| {
            calls += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(calls, 1);
        let final_error = from_sources::<()>("download/v1.0.0/todo.exe", |url| {
            assert!(url.ends_with("/download/v1.0.0/todo.exe"));
            calls += 1;
            Err(io::Error::new(io::ErrorKind::InvalidData, "文件校验失败"))
        })
        .unwrap_err();
        assert_eq!(calls, 4);
        assert_eq!(final_error.kind(), io::ErrorKind::InvalidData);
        assert!(final_error.to_string().contains("文件校验失败"));
    }
}
