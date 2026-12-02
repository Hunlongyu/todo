//! Verify a release before replacing the running Windows executable.

use sha2::{Digest, Sha256};
use std::io;

use crate::update::UpdateTarget;

pub(super) fn verify(
    target: UpdateTarget,
    bytes: &[u8],
    expected_size: usize,
    expected_sha256: &str,
) -> io::Result<()> {
    if bytes.len() != expected_size {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "更新文件大小不符",
        ));
    }
    let actual_digest = format!("{:x}", Sha256::digest(bytes));
    if !actual_digest.eq_ignore_ascii_case(expected_sha256) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "更新文件 SHA-256 校验失败",
        ));
    }
    if !is_gui_executable(bytes, target.pe_machine) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "更新文件与当前 Windows 程序的架构或可执行格式不符",
        ));
    }
    Ok(())
}

fn is_gui_executable(bytes: &[u8], machine: u16) -> bool {
    // Offsets below are within bounded DOS, COFF, PE32+ optional and section headers.
    let word = |s: &[u8], i: usize| u16::from_le_bytes([s[i], s[i + 1]]);
    let dword = |s: &[u8], i: usize| u32::from_le_bytes([s[i], s[i + 1], s[i + 2], s[i + 3]]);
    if bytes.len() < 64 || !bytes.starts_with(b"MZ") {
        return false;
    }
    let offset = dword(bytes, 60) as usize;
    let Some(pe) = bytes
        .get(offset..)
        .filter(|s| offset >= 64 && s.len() >= 24)
    else {
        return false;
    };
    let sections = usize::from(word(pe, 6));
    let optional_size = usize::from(word(pe, 20));
    let characteristics = word(pe, 22);
    if !pe.starts_with(b"PE\0\0") || word(pe, 4) != machine || !(1..=96).contains(&sections)
        || characteristics & 0x2002 != 0x0002 // executable image, not a DLL
        || optional_size < 112 || pe.len() < 24 + optional_size + sections * 40
    {
        return false;
    }
    let optional = &pe[24..24 + optional_size];
    if word(optional, 0) != 0x20b || word(optional, 68) != 2 {
        return false;
    }
    let entry = dword(optional, 16);
    let table = &pe[24 + optional_size..][..sections * 40];
    table.as_chunks::<40>().0.iter().any(|section| {
        let address = dword(section, 12);
        let raw_size = dword(section, 16);
        let raw_offset = dword(section, 20);
        dword(section, 36) & 0x2000_0000 != 0
            && entry >= address
            && entry - address < raw_size
            && u64::from(raw_offset) + u64::from(raw_size) <= bytes.len() as u64
    })
}

#[cfg(windows)]
pub(super) fn replace(bytes: &[u8]) -> io::Result<()> {
    use std::{env, fs::File, io::Write};

    let executable = env::current_exe()?.canonicalize()?;
    let directory = executable
        .parent()
        .ok_or_else(|| io::Error::other("无法确定程序目录"))?;
    let mut staged = tempfile::Builder::new()
        .prefix(".todo-update-")
        .tempfile_in(directory)?;
    staged.write_all(bytes)?;
    staged.as_file().sync_all()?;
    let staged = staged.into_temp_path();

    // self-replace relocates the running image before it copies the replacement.
    // Keep a separate original in case either its cleanup helper or its copy fails.
    let mut backup = tempfile::Builder::new()
        .prefix(".todo-previous-")
        .suffix(".exe")
        .tempfile_in(directory)?;
    io::copy(&mut File::open(&executable)?, &mut backup)?;
    backup.as_file().sync_all()?;
    let backup = backup.into_temp_path();
    self_replace::self_replace(&staged)
        .map_err(|error| restore_on_error(&executable, backup, error))
}

#[cfg(windows)]
fn restore_on_error(
    executable: &std::path::Path,
    backup: tempfile::TempPath,
    cause: io::Error,
) -> io::Error {
    use std::fs;

    if let Ok(existing) = fs::read(executable)
        && fs::read(&backup).is_ok_and(|saved| saved == existing)
    {
        return cause;
    }
    match backup.persist_noclobber(executable) {
        Ok(()) => io::Error::new(cause.kind(), format!("更新失败，已恢复原程序：{cause}")),
        Err(mut restore) => {
            restore.path.disable_cleanup(true);
            io::Error::new(
                cause.kind(),
                format!(
                    "更新失败（{cause}），恢复原程序失败（{}）。备份位于 {}",
                    restore.error,
                    restore.path.display()
                ),
            )
        }
    }
}

#[cfg(not(windows))]
pub(super) fn replace(_: &[u8]) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "仅 Windows 支持自动更新",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_digest_size_and_windows_executable_type() {
        // Synthetic PE32+ with one executable section at RVA 0x1000 and file offset 512.
        let mut exe = vec![0; 513];
        exe[..2].copy_from_slice(b"MZ");
        exe[60] = 64;
        let pe = &mut exe[64..];
        pe[..6].copy_from_slice(b"PE\0\0\x64\x86");
        pe[6] = 1;
        pe[20] = 112;
        pe[22] = 2;
        pe[24..26].copy_from_slice(&0x20bu16.to_le_bytes());
        pe[40..44].copy_from_slice(&0x1000u32.to_le_bytes());
        pe[92] = 2;
        let section = &mut pe[136..176];
        section[12..16].copy_from_slice(&0x1000u32.to_le_bytes());
        section[16] = 1;
        section[20..24].copy_from_slice(&512u32.to_le_bytes());
        section[39] = 0x20;

        let hash = format!("{:x}", Sha256::digest(&exe));
        verify(UpdateTarget::X64, &exe, exe.len(), &hash).unwrap();
        assert!(verify(UpdateTarget::ARM64, &exe, exe.len(), &hash).is_err());
        assert!(verify(UpdateTarget::X64, &exe, exe.len() - 1, &hash).is_err());
        assert!(verify(UpdateTarget::X64, &exe, exe.len(), &"0".repeat(64)).is_err());
        for (offset, value) in [(60, 0xff), (68, 0x4c), (87, 0x20), (156, 3), (239, 0)] {
            let mut invalid = exe.clone();
            invalid[offset] = value;
            let hash = format!("{:x}", Sha256::digest(&invalid));
            assert!(verify(UpdateTarget::X64, &invalid, invalid.len(), &hash).is_err());
        }
        exe[68..70].copy_from_slice(&0xaa64u16.to_le_bytes());
        let hash = format!("{:x}", Sha256::digest(&exe));
        verify(UpdateTarget::ARM64, &exe, exe.len(), &hash).unwrap();
        assert!(verify(UpdateTarget::X64, &exe, exe.len(), &hash).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn restores_missing_executable_and_preserves_backup_on_conflict() -> io::Result<()> {
        use std::{fs, io::Write};
        let temp = tempfile::tempdir()?;
        let executable = temp.path().join("todo.exe");
        let backup = || -> io::Result<tempfile::TempPath> {
            let mut file = tempfile::NamedTempFile::new_in(temp.path())?;
            file.write_all(b"old executable")?;
            Ok(file.into_temp_path())
        };
        let _error = restore_on_error(&executable, backup()?, io::Error::other("模拟安装失败"));
        assert_eq!(fs::read(&executable)?, b"old executable");
        fs::write(&executable, b"other executable")?;
        let original = backup()?;
        let path = original.to_path_buf();
        let error = restore_on_error(&executable, original, io::Error::other("模拟安装失败"));
        assert!(error.to_string().contains(&*path.to_string_lossy()));
        assert_eq!(fs::read(path)?, b"old executable");
        assert_eq!(fs::read(executable)?, b"other executable");
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "starts a disposable copy of the test EXE and replaces only that copy"]
    fn updates_a_running_executable_copy() -> io::Result<()> {
        use std::{env, fs, process::Command};
        const COPY_ENV: &str = "TODO_UPDATE_TEST_DISPOSABLE_EXE";
        const COPY_NAME: &str = "临时更新测试.exe";
        const PREFIX: &str = "todo-replacement-test-";
        const MARKER: &[u8] = b"todo test update overlay";
        let running = env::current_exe()?.canonicalize()?;
        if let Some(expected) = env::var_os(COPY_ENV) {
            let parent = running.parent().unwrap();
            assert_eq!(running, std::path::PathBuf::from(expected).canonicalize()?);
            assert_eq!(running.file_name().unwrap(), COPY_NAME);
            assert_eq!(parent.parent().unwrap(), env::temp_dir().canonicalize()?);
            assert!(
                parent
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(PREFIX)
            );
            let mut new_bytes = fs::read(&running)?;
            new_bytes.extend_from_slice(MARKER);
            return replace(&new_bytes);
        }
        let directory = tempfile::Builder::new().prefix(PREFIX).tempdir()?;
        let copy = directory.path().join(COPY_NAME);
        fs::copy(&running, &copy)?;
        let child = Command::new(&copy)
            .args(["--ignored", "updates_a_running_executable_copy"])
            .env(COPY_ENV, &copy)
            .output()?;
        assert!(
            child.status.success(),
            "{}",
            String::from_utf8_lossy(&child.stdout)
        );
        let mut expected = fs::read(running)?;
        expected.extend_from_slice(MARKER);
        assert_eq!(Sha256::digest(fs::read(&copy)?), Sha256::digest(expected));
        assert!(Command::new(&copy).arg("--list").output()?.status.success());

        // Windows removes the relocated image and helper only after the old process exits.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let files: Vec<_> = fs::read_dir(directory.path())?
                .map(|entry| entry.map(|entry| entry.path()))
                .collect::<io::Result<_>>()?;
            if files == [copy.as_path()] {
                return Ok(());
            }
            assert!(
                std::time::Instant::now() < deadline,
                "临时程序尚未清理：{files:?}"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
}
