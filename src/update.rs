use std::{
    fs, io,
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use cpui::Waker;
use semver::Version;
use serde::Deserialize;

use crate::{model, update_http, update_install};

const RELEASES: &str = "https://github.com/Hunlongyu/todo/releases";
const MAX_EXE_BYTES: usize = 32 * 1024 * 1024;
const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Default, PartialEq)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    Current,
    Available(String),
    Installing,
    Installed(String),
    Failed(String),
}

#[derive(Clone, Deserialize)]
struct Release {
    version: String,
    size: usize,
    sha256: String,
}

fn available_release(manifest: &[u8], current: &str) -> io::Result<Option<Release>> {
    let release: Release = serde_json::from_slice(manifest)?;
    let parse = |v: &str| Version::parse(v).map_err(io::Error::other);
    let version = parse(&release.version)?;
    if !version.pre.is_empty() || !version.build.is_empty() || version <= parse(current)? {
        return Ok(None);
    }
    if !(64..=MAX_EXE_BYTES).contains(&release.size)
        || release.sha256.len() != 64
        || !release.sha256.bytes().all(|ch| ch.is_ascii_hexdigit())
    {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "更新清单无效"));
    }
    Ok(Some(release))
}

enum Reply {
    Checked(Option<Release>),
    Downloaded(Vec<u8>),
}

pub struct Updater {
    status: UpdateStatus,
    offer: Option<Release>,
    receiver: Option<Receiver<io::Result<Reply>>>,
    preference: Option<PathBuf>,
    automatic: bool,
    background: bool,
    next_check: Instant,
}

impl Default for Updater {
    fn default() -> Self {
        let dir = if cfg!(test) {
            None
        } else {
            model::default_data_dir().ok()
        };
        Self::new(dir)
    }
}

impl Updater {
    fn new(directory: Option<PathBuf>) -> Self {
        let preference = directory.map(|dir| dir.join("automatic-updates.off"));
        let automatic = preference
            .as_ref()
            .is_some_and(|file| matches!(file.try_exists(), Ok(false)));
        Self {
            status: UpdateStatus::Idle,
            offer: None,
            receiver: None,
            preference,
            automatic,
            background: false,
            next_check: Instant::now(),
        }
    }

    pub fn status(&self) -> &UpdateStatus {
        &self.status
    }

    pub fn automatic(&self) -> bool {
        self.automatic
    }

    pub fn set_automatic(&mut self, enabled: bool) -> io::Result<()> {
        if enabled == self.automatic {
            return Ok(());
        }
        if let Some(path) = &self.preference {
            if enabled {
                match fs::remove_file(path) {
                    Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                    result => result?,
                }
            } else {
                fs::create_dir_all(path.parent().expect("preference has a parent"))?;
                fs::write(path, [])?;
            }
        }
        self.automatic = enabled;
        self.next_check = Instant::now();
        if self.background && !enabled {
            // An in-flight download may finish, but its result can no longer be installed.
            self.receiver = None;
            self.offer = None;
            if !matches!(self.status, UpdateStatus::Installed(_)) {
                self.status = UpdateStatus::Idle;
            }
            self.background = false;
        }
        Ok(())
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
                    if self.background && self.automatic {
                        self.download(waker);
                    }
                }
                Ok(Reply::Checked(None)) => self.status = UpdateStatus::Current,
                Ok(Reply::Downloaded(bytes)) => {
                    // Commit the verified file on the GUI thread. A normal window close can
                    // cancel a download but cannot interrupt the actual replacement.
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
            return;
        }
        if self.automatic
            && Instant::now() >= self.next_check
            && !matches!(self.status, UpdateStatus::Installed(_))
        {
            self.start_check(waker, true);
        }
    }

    pub fn check(&mut self, waker: Waker) {
        if matches!(self.status, UpdateStatus::Checking) {
            self.background = false;
        } else if self.receiver.is_none() && !matches!(self.status, UpdateStatus::Installed(_)) {
            self.start_check(waker, false);
        }
    }

    fn start_check(&mut self, waker: Waker, background: bool) {
        self.next_check = Instant::now() + CHECK_INTERVAL;
        self.offer = None;
        self.background = background;
        self.status = UpdateStatus::Checking;
        self.spawn(waker, || {
            let url = format!("{RELEASES}/latest/download/update.json");
            let bytes = update_http::get(&url, 8 * 1024)?;
            available_release(&bytes, env!("CARGO_PKG_VERSION")).map(Reply::Checked)
        });
    }

    pub fn install(&mut self, waker: Waker) {
        if self.receiver.is_none() && matches!(self.status, UpdateStatus::Available(_)) {
            self.background = false;
            self.download(waker);
        }
    }

    fn download(&mut self, waker: Waker) {
        let release = self.offer.clone().expect("available release to download");
        self.status = UpdateStatus::Installing;
        self.spawn(waker, move || {
            let url = format!("{RELEASES}/download/v{}/todo.exe", release.version);
            let bytes = update_http::get(&url, release.size)?;
            update_install::verify(&bytes, release.size, &release.sha256)?;
            Ok(Reply::Downloaded(bytes))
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
                    Ok(Reply::Checked(None)) // GUI tests use an offscreen window and no network.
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
        self.status = if self.background && self.offer.is_none() {
            UpdateStatus::Idle
        } else {
            UpdateStatus::Failed(error.to_string())
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(version: &str) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "version": version, "size": 2048, "sha256": "da".repeat(32)
        }))
        .unwrap()
    }

    #[test]
    fn selects_only_newer_stable_release_versions() {
        for v in ["1.2.0", "1.0.0", "1.3.0-beta.1"] {
            assert!(available_release(&manifest(v), "1.2.0").unwrap().is_none());
        }
        assert!(
            available_release(&manifest("1.10.0"), "1.2.0")
                .unwrap()
                .is_some()
        );
        assert!(available_release(&manifest("../2"), "1.2.0").is_err());
        assert!(
            available_release(br#"{"version":"1.3.0","size":3,"sha256":"00"}"#, "1.2.0").is_err()
        );
    }

    #[test]
    fn opting_out_survives_a_restart_and_discards_pending_background_install() {
        let temp = tempfile::tempdir().unwrap();
        let dir = Some(temp.path().to_path_buf());
        let mut updates = Updater::new(dir.clone());
        assert!(updates.automatic());
        let (send, receive) = mpsc::channel();
        updates.receiver = Some(receive);
        updates.background = true;
        updates.status = UpdateStatus::Installing;
        updates.set_automatic(false).unwrap();
        assert!(send.send(Ok(Reply::Downloaded(vec![]))).is_err());
        assert_eq!(updates.status(), &UpdateStatus::Idle);
        let mut reopened = Updater::new(dir.clone());
        assert!(!reopened.automatic());
        reopened.set_automatic(true).unwrap();
        assert!(Updater::new(dir).automatic());
    }
}
