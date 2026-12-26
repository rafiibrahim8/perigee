//! Copies of the database from before it was changed. They are never deleted
//! or overwritten here. Callers hold the lock from [`file::lock_opening`].

use std::{
    fs::{self, File},
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    time::Duration,
};

use jiff::Timestamp;
use rusqlite::{Connection, backup::Backup};

use crate::{StoreError, file};

const FOLDER: &str = "backups";
const NAME_START: &str = "perigee-";
const UNFINISHED: &str = "unfinished.partial";
const PAGES_PER_STEP: i32 = 1024;
const NO_PAUSE: Duration = Duration::ZERO;

pub fn exists(database: &Path) -> Result<bool, StoreError> {
    Ok(!all(&database.with_file_name(FOLDER))?.is_empty())
}

/// Writes and checks the copy under a temporary name, so that a file with a
/// final name is always complete.
pub fn create(source: &Connection, database: &Path, now: Timestamp) -> Result<(), StoreError> {
    let folder = database.with_file_name(FOLDER);
    let unfinished = folder.join(UNFINISHED);
    let prepare = || {
        file::create_private_directory(&folder)?;
        remove_if_present(&unfinished)?;
        file::create_private(&unfinished)
    };
    prepare().map_err(|error| file::failure(&unfinished, error))?;

    let result = copy(source, &unfinished).and_then(|()| keep(&unfinished, &folder, now));
    if result.is_err() {
        // The first failure matters more than one while tidying up.
        let _ = remove_if_present(&unfinished);
    }
    result
}

fn copy(source: &Connection, target: &Path) -> Result<(), StoreError> {
    let mut copy = Connection::open(target)?;
    Backup::new(source, &mut copy)?.run_to_completion(PAGES_PER_STEP, NO_PAUSE, None)?;
    copy.pragma_update(None, "journal_mode", "delete")?;
    let verdict: String = copy.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    if verdict == "ok" {
        Ok(())
    } else {
        // Copies are exact, so the damage is in the database itself.
        Err(StoreError::Damaged)
    }
}

fn keep(unfinished: &Path, folder: &Path, now: Timestamp) -> Result<(), StoreError> {
    for backup in all(folder)? {
        // A service that restarts after every failed upgrade would otherwise
        // fill the disk with equal copies.
        let is_equal = have_equal_contents(unfinished, &backup);
        if is_equal.map_err(|error| file::failure(&backup, error))? {
            return remove_if_present(unfinished).map_err(|error| file::failure(unfinished, error));
        }
    }
    let finished = unused_name(folder, now);
    let publish = || {
        File::open(unfinished)?.sync_all()?;
        fs::rename(unfinished, &finished)?;
        File::open(folder)?.sync_all()
    };
    publish().map_err(|error| file::failure(&finished, error))
}

/// Backups that this panel made. Users may keep other files beside them.
fn all(folder: &Path) -> Result<Vec<PathBuf>, StoreError> {
    let read = || {
        let entries = match fs::read_dir(folder) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries?,
        };
        let paths = entries.map(|entry| entry.map(|entry| entry.path()));
        paths.collect::<io::Result<Vec<_>>>()
    };
    let mut paths = read().map_err(|error| file::failure(folder, error))?;
    paths.retain(|path| is_backup(path));
    Ok(paths)
}

fn is_backup(path: &Path) -> bool {
    let is_database = path.extension().is_some_and(|extension| extension == "db");
    let name = path.file_name().and_then(|name| name.to_str());
    is_database && name.is_some_and(|name| name.starts_with(NAME_START))
}

fn unused_name(folder: &Path, now: Timestamp) -> PathBuf {
    let time = now.strftime("%Y%m%dT%H%M%SZ");
    let mut path = folder.join(format!("{NAME_START}{time}.db"));
    let mut copies = 1;
    while path.exists() {
        copies += 1;
        path = folder.join(format!("{NAME_START}{time}-{copies}.db"));
    }
    path
}

fn have_equal_contents(one: &Path, other: &Path) -> io::Result<bool> {
    let have_equal_size = fs::metadata(one)?.len() == fs::metadata(other)?.len();
    Ok(have_equal_size && fs::read(one)? == fs::read(other)?)
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        result => result,
    }
}
