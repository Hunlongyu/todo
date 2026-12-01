//! Hand off an update restart to main after the GUI and its single-instance lock close.

use serde::{Serialize, de::DeserializeOwned};
use std::{
    cell::Cell,
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
};

#[derive(Clone)]
pub struct Restart(Rc<Handoff>);

struct Handoff {
    executable: PathBuf,
    session: PathBuf,
    requested: Cell<bool>,
}

impl Restart {
    pub fn new(data_directory: &Path) -> io::Result<Self> {
        // On Windows self-replace renames the running image. Querying its path after
        // installation might launch that relocated old version instead of the update.
        Ok(Self(Rc::new(Handoff {
            executable: env::current_exe()?,
            session: data_directory.canonicalize()?.join("update-session.json"),
            requested: Cell::new(false),
        })))
    }

    pub fn request(&self, session: &impl Serialize) -> io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(self.0.session.parent().unwrap())?;
        serde_json::to_writer(&mut file, session)?;
        file.as_file().sync_all()?;
        file.persist(&self.0.session)?;
        self.0.requested.set(true);
        Ok(())
    }

    pub fn recover<T: DeserializeOwned>(&self) -> io::Result<Option<T>> {
        let bytes = match fs::read(&self.0.session) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let session = serde_json::from_slice(&bytes)?;
        fs::remove_file(&self.0.session)?;
        Ok(Some(session))
    }

    pub fn launch_if_requested(&self) -> io::Result<()> {
        if self.0.requested.replace(false) {
            // Command inherits the original working directory and data-directory override.
            Command::new(&self.0.executable).spawn().map_err(|error| {
                io::Error::new(
                    error.kind(),
                    format!(
                        "新版已安装，但无法自动重启。请打开 {} 继续使用。\n{error}",
                        self.0.executable.display()
                    ),
                )
            })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_handoff_survives_failed_launch_and_is_consumed_once() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let mut restart = Restart::new(directory.path())?;
        Rc::get_mut(&mut restart.0).unwrap().executable = directory.path().join("missing.exe");
        // An ordinary close must not start another instance.
        restart.launch_if_requested()?;
        restart.clone().request(&"未提交的任务")?;
        assert!(restart.launch_if_requested().is_err());
        let reopened = Restart::new(directory.path())?;
        assert_eq!(
            reopened.recover::<String>()?.as_deref(),
            Some("未提交的任务")
        );
        assert_eq!(reopened.recover::<String>()?, None);
        Ok(())
    }
}
