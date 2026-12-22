use std::fs::{File, TryLockError};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::{private_options, write_atomic, Access};

const LOCK_FILE: &str = "state.lock";
const LOCK_WAIT: Duration = Duration::from_millis(500);
const LOCK_RETRY: Duration = Duration::from_millis(2);

pub(super) struct WatchedFile {
    path: PathBuf,
    access: Access,
    understood: Option<String>,
}

pub(super) struct Locked {
    _file: File,
}

pub(super) enum NotWritten {
    ChangedOutside(String),
    Unreadable(io::Error),
    Failed(String),
}

impl WatchedFile {
    pub(super) fn new(path: PathBuf, access: Access) -> Self {
        Self {
            path,
            access,
            understood: None,
        }
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn read(&self) -> io::Result<Option<String>> {
        match std::fs::read_to_string(&self.path) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(super) fn understood(&self) -> Option<&str> {
        self.understood.as_deref()
    }

    pub(super) fn understand(&mut self, text: Option<String>) {
        self.understood = text;
    }

    pub(super) fn lock(&self) -> Result<Locked, String> {
        let path = self.path.with_file_name(LOCK_FILE);
        let explain = |error: io::Error| format!("{}: {error}", path.display());

        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(explain)?;
        }

        let file = private_options()
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(explain)?;
        let started = Instant::now();

        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Locked { _file: file }),
                Err(TryLockError::WouldBlock) if started.elapsed() < LOCK_WAIT => {
                    std::thread::sleep(LOCK_RETRY);
                }
                Err(TryLockError::WouldBlock) => {
                    return Err("another running copy is still saving".into())
                }
                Err(TryLockError::Error(error)) => return Err(explain(error)),
            }
        }
    }

    pub(super) fn write(&mut self, text: String, _locked: &Locked) -> Result<(), NotWritten> {
        match self.read().map_err(NotWritten::Unreadable)? {
            Some(on_disk) if self.understood.as_ref() != Some(&on_disk) => {
                return Err(NotWritten::ChangedOutside(on_disk))
            }
            Some(_) | None => {}
        }

        write_atomic(&self.path, &text, self.access).map_err(NotWritten::Failed)?;
        self.understood = Some(text);

        Ok(())
    }
}
