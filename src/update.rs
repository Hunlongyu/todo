//! Discover signed releases silently. Only an explicit click starts an installation.

use std::{
    io,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use cpui::Waker;
use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use serde::Deserialize;

use crate::{model, update_http, update_install};

const MAX_EXE_BYTES: usize = 32 * 1024 * 1024;
const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
const PUBLIC_KEY: &str = include_str!("../assets/update-key.hex");

#[derive(Debug, Default, PartialEq)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    Current,
    CheckFailed(String),
    Available(String),
    Installing,
    Installed(String),
    InstallFailed(String),
}

#[derive(Clone, Deserialize)]
struct Release {
    version: String,
    size: usize,
    sha256: String,
    signature: String,
}

fn invalid_manifest() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "更新清单格式或签名无效")
}

fn decode_hex<const N: usize>(text: &str) -> io::Result<[u8; N]> {
    if text.len() != 2 * N || !text.bytes().all(|ch| ch.is_ascii_hexdigit()) {
        return Err(invalid_manifest());
    }
    let mut bytes = [0; N];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).map_err(|_| invalid_manifest())?;
    }
    Ok(bytes)
}

fn available_release(manifest: &[u8], current: &str, key: &str) -> io::Result<Option<Release>> {
    let release: Release = serde_json::from_slice(manifest)?;
    let version = Version::parse(&release.version).map_err(|_| invalid_manifest())?;
    if !version.pre.is_empty()
        || !version.build.is_empty()
        || !(64..=MAX_EXE_BYTES).contains(&release.size)
        || release.sha256.len() != 64
        || !release.sha256.bytes().all(|ch| ch.is_ascii_hexdigit())
    {
        return Err(invalid_manifest());
    }
    // Signed even for a non-upgrade, so bogus mirror responses trigger failover.
    let message = format!(
        "todo-windows-x64\n{}\n{}\n{}\n",
        release.version, release.size, release.sha256
    );
    let key = VerifyingKey::from_bytes(&decode_hex(key.trim())?).map_err(|_| invalid_manifest())?;
    key.verify_strict(
        message.as_bytes(),
        &Signature::from_bytes(&decode_hex(&release.signature)?),
    )
    .map_err(|_| invalid_manifest())?;
    let current = Version::parse(current).map_err(io::Error::other)?;
    Ok((version > current).then_some(release))
}

enum Reply {
    Checked(Option<Release>),
    Downloaded(Vec<u8>),
}

pub struct Updater {
    status: UpdateStatus,
    offer: Option<Release>,
    receiver: Option<Receiver<io::Result<Reply>>>,
    check_enabled: bool,
    next_check: Instant,
}

impl Default for Updater {
    fn default() -> Self {
        // Respect an explicit opt-out saved by v0.2.0. Unit-test frames stay offline.
        let check_enabled = !cfg!(test)
            && model::default_data_dir().ok().is_some_and(|dir| {
                matches!(dir.join("automatic-updates.off").try_exists(), Ok(false))
            });
        Self {
            status: UpdateStatus::Idle,
            offer: None,
            receiver: None,
            check_enabled,
            next_check: Instant::now(),
        }
    }
}

impl Updater {
    pub fn status(&self) -> &UpdateStatus {
        &self.status
    }

    pub fn poll(&mut self, waker: Waker) {
        if let Some(receiver) = &self.receiver {
            let result = match receiver.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Err(io::Error::other("更新任务已中断")),
            };
            self.receiver = None;
            match result {
                Ok(Reply::Checked(Some(release))) => {
                    self.status = UpdateStatus::Available(release.version.clone());
                    self.offer = Some(release);
                }
                Ok(Reply::Checked(None)) => self.status = UpdateStatus::Current,
                Ok(Reply::Downloaded(bytes)) => {
                    // Window events cannot interrupt the short final replacement.
                    match update_install::replace(&bytes) {
                        Ok(()) => {
                            let release = self.offer.take().expect("download has a release");
                            self.status = UpdateStatus::Installed(release.version);
                        }
                        Err(error) => self.fail(error),
                    }
                }
                Err(error) => self.fail(error),
            }
        } else if self.check_enabled && Instant::now() >= self.next_check {
            self.check(waker);
        }
    }

    pub fn check(&mut self, waker: Waker) {
        if !matches!(
            self.status,
            UpdateStatus::Idle | UpdateStatus::Current | UpdateStatus::CheckFailed(_)
        ) {
            return;
        }
        self.next_check = Instant::now() + CHECK_INTERVAL;
        self.status = UpdateStatus::Checking;
        self.spawn(waker, || {
            update_http::manifest(|bytes| {
                available_release(bytes, env!("CARGO_PKG_VERSION"), PUBLIC_KEY)
            })
            .map(Reply::Checked)
        });
    }

    pub fn install(&mut self, waker: Waker) {
        if self.receiver.is_some()
            || !matches!(
                self.status,
                UpdateStatus::Available(_) | UpdateStatus::InstallFailed(_)
            )
        {
            return;
        }
        let Some(release) = self.offer.clone() else {
            return;
        };
        self.status = UpdateStatus::Installing;
        self.spawn(waker, move || {
            update_http::executable(&release.version, release.size, |bytes| {
                update_install::verify(bytes, release.size, &release.sha256)
            })
            .map(Reply::Downloaded)
        });
    }

    fn spawn(
        &mut self,
        waker: Waker,
        operation: impl FnOnce() -> io::Result<Reply> + Send + 'static,
    ) {
        let (send, receive) = mpsc::channel();
        self.receiver = Some(receive);
        let result = thread::Builder::new()
            .name("todo-update".into())
            .spawn(move || {
                let result = if cfg!(test) {
                    Err(io::Error::other("离线测试"))
                } else if cfg!(all(windows, target_arch = "x86_64")) {
                    operation()
                } else {
                    Err(io::Error::other("自动更新仅支持 Windows x64"))
                };
                if send.send(result).is_ok() {
                    waker.wake();
                }
            });
        if let Err(err) = result {
            self.receiver = None;
            self.fail(err);
        }
    }

    fn fail(&mut self, error: io::Error) {
        self.status = if matches!(self.status, UpdateStatus::Checking) {
            UpdateStatus::CheckFailed(error.to_string())
        } else {
            UpdateStatus::InstallFailed(error.to_string())
        };
    }

    #[cfg(test)]
    pub(crate) fn offer_for_test(&mut self, version: &str) {
        self.offer = Some(Release {
            version: version.into(),
            size: 2048,
            sha256: "da".repeat(32),
            signature: String::new(),
        });
        self.status = UpdateStatus::Available(version.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use std::fmt::Write;

    fn hex(bytes: &[u8]) -> String {
        let mut out = String::new();
        for byte in bytes {
            write!(out, "{byte:02x}").unwrap();
        }
        out
    }

    fn signed_manifest() -> (serde_json::Value, String) {
        let key = SigningKey::from_bytes(&[42; 32]);
        let digest = "da".repeat(32);
        let sig = key.sign(format!("todo-windows-x64\n1.10.0\n2048\n{digest}\n").as_bytes());
        (
            serde_json::json!({"version":"1.10.0","size":2048,"sha256":digest,"signature":hex(&sig.to_bytes())}),
            hex(key.verifying_key().as_bytes()),
        )
    }

    #[test]
    fn only_an_authentic_newer_stable_manifest_can_offer_an_install() {
        let (manifest, key) = signed_manifest();
        let bytes = serde_json::to_vec(&manifest).unwrap();
        assert!(available_release(&bytes, "1.9.0", &key).unwrap().is_some());
        assert!(available_release(&bytes, "1.10.0", &key).unwrap().is_none());
        assert!(available_release(&bytes, "2.0.0", &key).unwrap().is_none());
        assert!(available_release(&bytes, "1.0.0", PUBLIC_KEY).is_err());
        for (field, value) in [
            ("version", serde_json::json!("0.0.1")),
            ("size", serde_json::json!(2047)),
            ("sha256", serde_json::json!("bb".repeat(32))),
            ("signature", serde_json::json!("00".repeat(64))),
        ] {
            let mut changed = manifest.clone();
            changed[field] = value;
            assert!(
                available_release(&serde_json::to_vec(&changed).unwrap(), "1.0.0", &key).is_err()
            );
        }
    }

    #[test]
    fn manual_check_works_with_background_checks_off_and_retries_after_failure() {
        let mut updates = Updater {
            check_enabled: false,
            next_check: Instant::now() + CHECK_INTERVAL,
            ..Updater::default()
        };
        let waker = Waker::new(|| {});
        updates.poll(waker.clone());
        assert_eq!(updates.status(), &UpdateStatus::Idle);

        for (reply, expected) in [
            (
                Err(io::Error::other("离线")),
                UpdateStatus::CheckFailed("离线".into()),
            ),
            (Ok(Reply::Checked(None)), UpdateStatus::Current),
        ] {
            updates.check(waker.clone());
            assert_eq!(updates.status(), &UpdateStatus::Checking);
            // Keep the same in-flight request when the button is activated again.
            let (tx, rx) = mpsc::channel();
            updates.receiver = Some(rx);
            updates.check(waker.clone());
            tx.send(reply).unwrap();
            updates.poll(waker.clone());
            assert_eq!(updates.status(), &expected);
        }
        assert!(updates.offer.is_none() && updates.receiver.is_none());
    }

    #[test]
    fn discovery_waits_for_a_click_even_when_automatic_checks_are_enabled() {
        let mut updates = Updater {
            check_enabled: true,
            ..Updater::default()
        };
        let (tx, rx) = mpsc::channel();
        updates.receiver = Some(rx);
        let (manifest, _) = signed_manifest();
        tx.send(Ok(Reply::Checked(Some(
            serde_json::from_value(manifest).unwrap(),
        ))))
        .unwrap();
        updates.poll(Waker::new(|| {}));
        updates.poll(Waker::new(|| {}));
        assert_eq!(updates.status(), &UpdateStatus::Available("1.10.0".into()));
        assert!(updates.receiver.is_none());
        updates.install(Waker::new(|| {}));
        assert_eq!(updates.status(), &UpdateStatus::Installing);
    }
}
