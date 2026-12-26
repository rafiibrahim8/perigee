use std::{io, path::PathBuf};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("the database failed: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("cannot use {}: {source}", path.display())]
    File { path: PathBuf, source: io::Error },
    #[error("the database was saved by a newer version; start that version, or restore a backup")]
    NewerVersion,
    #[error("the upgrade would lose links between saved data, so nothing was changed")]
    BrokenReferences,
    #[error("the database is damaged and was not changed; repair it or restore a backup")]
    Damaged,
    #[error("the database has no {0}")]
    Missing(&'static str),
}
