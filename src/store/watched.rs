use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use super::write_atomic;

pub(super) struct WatchedFile {
    path: PathBuf,
    understood: Option<String>,
}

pub(super) enum NotWritten {
    ChangedOutside(String),
    Unreadable(io::Error),
    Failed(String),
}

impl WatchedFile {
    pub(super) fn new(path: PathBuf) -> Self {
        Self {
            path,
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

    pub(super) fn write(&mut self, text: String) -> Result<(), NotWritten> {
        match self.read().map_err(NotWritten::Unreadable)? {
            Some(on_disk) if self.understood.as_ref() != Some(&on_disk) => {
                return Err(NotWritten::ChangedOutside(on_disk))
            }
            Some(_) | None => {}
        }

        write_atomic(&self.path, &text).map_err(NotWritten::Failed)?;
        self.understood = Some(text);

        Ok(())
    }
}
