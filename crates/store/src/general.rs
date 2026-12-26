use perigee_core::{form::GeneralUpdate, secret::Secret};
use rusqlite::{Connection, OptionalExtension, Row};

use crate::{StoreError, columns::Columns, row::secret};

/// Where the first-run setup stands. wg-easy numbers the open steps 1 and 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupStep {
    CreateAdministrator,
    ConfigureServer,
    Done,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MetricsSettings {
    pub prometheus: bool,
    pub json: bool,
    /// A hash, or nothing when metrics are open to everyone.
    pub password_hash: Option<Secret>,
}

pub struct General<'a> {
    connection: &'a Connection,
}

impl<'a> General<'a> {
    pub(crate) fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }

    pub fn setup_step(&self) -> Result<SetupStep, StoreError> {
        match self.find(|row| row.get("setup_step"))? {
            0 => Ok(SetupStep::Done),
            1 => Ok(SetupStep::CreateAdministrator),
            3 => Ok(SetupStep::ConfigureServer),
            _ => Err(StoreError::Missing("valid setup step")),
        }
    }

    /// Seconds after which a remembered session ends.
    pub fn session_timeout(&self) -> Result<f64, StoreError> {
        self.find(|row| row.get("session_timeout"))
    }

    pub fn metrics(&self) -> Result<MetricsSettings, StoreError> {
        self.find(|row| {
            Ok(MetricsSettings {
                prometheus: row.get("metrics_prometheus")?,
                json: row.get("metrics_json")?,
                password_hash: secret(row, "metrics_password")?,
            })
        })
    }

    pub fn update_setup_step(&self, step: SetupStep) -> Result<(), StoreError> {
        let number = match step {
            SetupStep::Done => 0,
            SetupStep::CreateAdministrator => 1,
            SetupStep::ConfigureServer => 3,
        };
        self.save(Columns::new().set("setup_step", number))
    }

    /// Takes the hash separately, so a plain password is never saved.
    pub fn update(
        &self,
        update: &GeneralUpdate,
        metrics_password_hash: Option<&Secret>,
    ) -> Result<(), StoreError> {
        let columns = Columns::new()
            .set("session_timeout", update.session_timeout)
            .set("metrics_prometheus", update.metrics_prometheus)
            .set("metrics_json", update.metrics_json)
            .set(
                "metrics_password",
                metrics_password_hash.map(Secret::expose),
            );
        self.save(columns)
    }

    fn find<T>(&self, read: impl FnOnce(&Row) -> rusqlite::Result<T>) -> Result<T, StoreError> {
        let query = "SELECT * FROM general_table WHERE id = 1";
        let found = self.connection.query_row(query, [], read).optional()?;
        found.ok_or(StoreError::Missing("general settings"))
    }

    fn save(&self, columns: Columns) -> Result<(), StoreError> {
        let what = "general settings";
        columns.update_one("general_table", "id = ?", 1, self.connection, what)
    }
}
