use std::fs::{File, TryLockError};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{private_options, write_atomic, Access};

const LOCK_FILE: &str = "state.lock";
const LOCK_PAUSES: usize = 250;
const LOCK_RETRY: Duration = Duration::from_millis(2);

pub(super) struct WatchedFile {
    path: PathBuf,
    access: Access,
    pause: fn(),
    understood: Option<String>,
}

pub(super) struct Locked {
    file: File,
}

impl Drop for Locked {
    // A child process being started shares the file until it execs, so closing
    // ours alone can leave the lock held.
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

pub(super) enum NotWritten {
    ChangedOutside(String),
    Unreadable(io::Error),
    Failed(String),
}

impl WatchedFile {
    pub(super) fn new(path: PathBuf, access: Access, pause: fn()) -> Self {
        Self {
            path,
            access,
            pause,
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

        match until_free(|| file.try_lock(), self.pause) {
            Ok(()) => Ok(Locked { file }),
            Err(TryLockError::WouldBlock) => Err("another running copy is still saving".into()),
            Err(TryLockError::Error(error)) => Err(explain(error)),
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

pub(super) fn pause_before_retrying() {
    std::thread::sleep(LOCK_RETRY);
}

fn until_free(
    mut attempt: impl FnMut() -> Result<(), TryLockError>,
    mut pause: impl FnMut(),
) -> Result<(), TryLockError> {
    for _ in 0..LOCK_PAUSES {
        match attempt() {
            Err(TryLockError::WouldBlock) => pause(),
            settled => return settled,
        }
    }

    attempt()
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = std::result::Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn a_lock_freed_during_the_wait_is_taken() -> TestResult {
        let dir = tempfile::tempdir()?;
        let file = WatchedFile::new(dir.path().join("accounts.json"), Access::Private, || {});
        let mut held = Some(file.lock()?);
        let waiting = File::open(dir.path().join(LOCK_FILE))?;

        until_free(|| waiting.try_lock(), || drop(held.take()))?;

        assert!(held.is_none());

        Ok(())
    }

    #[test]
    fn a_lock_is_freed_even_while_a_child_process_shares_its_file() -> TestResult {
        let dir = tempfile::tempdir()?;
        let file = WatchedFile::new(dir.path().join("accounts.json"), Access::Private, || {});
        let held = file.lock()?;
        let _inherited = held.file.try_clone()?;

        drop(held);

        assert!(file.lock().is_ok());

        Ok(())
    }

    #[test]
    fn a_lock_that_is_never_freed_is_given_up_on() {
        let mut pauses = 0;

        let outcome = until_free(|| Err(TryLockError::WouldBlock), || pauses += 1);

        assert!(matches!(outcome, Err(TryLockError::WouldBlock)));
        assert_eq!(pauses, LOCK_PAUSES);
    }
}
