use std::{
    fs::{self, DirBuilder, File, OpenOptions, Permissions},
    io::{self, ErrorKind},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::Path,
};

use crate::StoreError;

const ONLY_OWNER_FILE: u32 = 0o600;
const ONLY_OWNER_DIRECTORY: u32 = 0o700;

/// The database holds private keys. SQLite gives its temporary files the same
/// permissions.
pub fn create_or_restrict(database: &Path) -> Result<(), StoreError> {
    match create_private(database) {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => restrict(database),
        result => result.map(drop),
    }
    .map_err(|error| failure(database, error))
}

/// Waits until no other process is opening the database. The lock ends when the
/// returned file is dropped, even after a crash.
pub fn lock_opening(database: &Path) -> Result<File, StoreError> {
    let path = database.with_extension("lock");
    let lock = || {
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(ONLY_OWNER_FILE)
            .open(&path)?;
        file.lock()?;
        Ok(file)
    };
    lock().map_err(|error| failure(&path, error))
}

/// Fails if the file exists, so no other file is overwritten.
pub fn create_private(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(ONLY_OWNER_FILE)
        .open(path)
}

pub fn create_private_directory(path: &Path) -> io::Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(ONLY_OWNER_DIRECTORY)
        .create(path)?;
    fs::set_permissions(path, Permissions::from_mode(ONLY_OWNER_DIRECTORY))
}

pub fn failure(path: &Path, source: io::Error) -> StoreError {
    StoreError::File {
        path: path.to_owned(),
        source,
    }
}

fn restrict(path: &Path) -> io::Result<()> {
    fs::set_permissions(path, Permissions::from_mode(ONLY_OWNER_FILE))
}
