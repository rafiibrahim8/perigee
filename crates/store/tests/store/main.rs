#![allow(
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a failing test should stop loudly"
)]

mod dump;
mod opening;
mod recorded;
mod saving;
mod security;

use std::path::PathBuf;

use jiff::Timestamp;
use perigee_store::{Store, StoreError};
use tempfile::TempDir;

const NOW: Timestamp = Timestamp::constant(1_798_113_600, 0);

/// A database file in a folder of its own, deleted after the test.
struct Fixture {
    folder: TempDir,
}

impl Fixture {
    fn new() -> Self {
        Self {
            folder: TempDir::new().unwrap(),
        }
    }

    fn path(&self) -> PathBuf {
        self.folder.path().join("wg-easy.db")
    }

    fn connect(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.path()).unwrap()
    }

    fn try_open(&self) -> Result<Store, StoreError> {
        Store::open(&self.path(), "wg0".parse().unwrap(), true, NOW)
    }

    fn open(&self) -> Store {
        self.try_open().unwrap()
    }

    fn backups(&self) -> Vec<PathBuf> {
        let Ok(entries) = self.folder.path().join("backups").read_dir() else {
            return Vec::new();
        };
        entries.map(|entry| entry.unwrap().path()).collect()
    }
}
