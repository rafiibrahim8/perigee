//! The panel's database. wg-easy can open the same file, so its tables and its
//! migration history stay exactly as wg-easy expects them.

mod backup;
mod client;
mod columns;
mod error;
mod file;
mod fingerprint;
mod general;
mod interface;
mod known_device;
mod migration;
mod one_time_link;
mod row;
mod security;
mod session;
mod user;

use std::{path::Path, time::Duration};

use jiff::Timestamp;
use perigee_core::interface_name::InterfaceName;
use rusqlite::{Connection, TransactionBehavior};

pub use client::{ClientPage, Clients, NewClient, SavedClient};
pub use error::StoreError;
pub use general::{General, MetricsSettings, SetupStep};
pub use interface::{Interfaces, SettingsGroup, Times};
pub use known_device::{DeviceId, KnownDevices};
pub use one_time_link::{OneTimeLink, OneTimeLinks};
pub use security::{SavedSecurityEvent, SecurityEvent, SecurityLog, UsedCodes};
pub use session::{NewSession, Session, SessionId, Sessions};
pub use user::{NewUser, Users};

/// How long a change waits for another one, for example from the command line.
const LONGEST_WAIT: Duration = Duration::from_secs(5);

pub struct Store {
    connection: Connection,
    interface: InterfaceName,
}

impl Store {
    /// Opens the database, or creates it. An existing one is backed up before
    /// it is changed for the first time and before every upgrade.
    pub fn open(
        path: &Path,
        interface: InterfaceName,
        ipv6: bool,
        now: Timestamp,
    ) -> Result<Self, StoreError> {
        file::create_or_restrict(path)?;
        let _opening = file::lock_opening(path)?;
        let mut connection = Connection::open(path)?;
        connection.busy_timeout(LONGEST_WAIT)?;
        connection.pragma_update(None, "trusted_schema", false)?;
        connection.pragma_update(None, "secure_delete", true)?;

        let needs_upgrade = !migration::pending(&connection)?.is_empty();
        let has_data = migration::has_tables(&connection)?;
        // Like wg-easy. In the other mode, a copy of this file alone could miss
        // recent changes, and leftovers beside it could undo a restored backup.
        connection.pragma_update(None, "journal_mode", "delete")?;
        if has_data && (needs_upgrade || !backup::exists(path)?) {
            backup::create(&connection, path, now)?;
        }
        migration::run(&mut connection)?;
        connection.pragma_update(None, "foreign_keys", true)?;

        let mut store = Self {
            connection,
            interface,
        };
        store.change(|tables| {
            tables.interfaces().adopt_configured_name()?;
            if ipv6 {
                Ok(())
            } else {
                tables.interfaces().remove_default_ipv6_hooks()
            }
        })?;
        Ok(store)
    }

    /// Reads from one unchanging view of the data.
    pub fn read<T, E: From<StoreError>>(
        &mut self,
        operation: impl FnOnce(&Tables) -> Result<T, E>,
    ) -> Result<T, E> {
        let transaction = self.connection.transaction().map_err(StoreError::from)?;
        operation(&Tables::new(&transaction, &self.interface))
    }

    /// Saves everything the operation did, or nothing if it fails.
    pub fn change<T, E: From<StoreError>>(
        &mut self,
        operation: impl FnOnce(&Tables) -> Result<T, E>,
    ) -> Result<T, E> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(StoreError::from)?;
        let result = operation(&Tables::new(&transaction, &self.interface))?;
        transaction.commit().map_err(StoreError::from)?;
        Ok(result)
    }
}

/// Access to the saved data within one transaction.
pub struct Tables<'a> {
    connection: &'a Connection,
    interface: &'a InterfaceName,
}

impl<'a> Tables<'a> {
    fn new(connection: &'a Connection, interface: &'a InterfaceName) -> Self {
        Self {
            connection,
            interface,
        }
    }

    pub fn clients(&self) -> Clients<'a> {
        Clients::new(self.connection, self.interface)
    }

    pub fn interfaces(&self) -> Interfaces<'a> {
        Interfaces::new(self.connection, self.interface)
    }

    pub fn users(&self) -> Users<'a> {
        Users::new(self.connection)
    }

    pub fn general(&self) -> General<'a> {
        General::new(self.connection)
    }

    pub fn known_devices(&self) -> KnownDevices<'a> {
        KnownDevices::new(self.connection)
    }

    pub fn sessions(&self) -> Sessions<'a> {
        Sessions::new(self.connection)
    }

    pub fn used_codes(&self) -> UsedCodes<'a> {
        UsedCodes::new(self.connection)
    }

    pub fn security_log(&self) -> SecurityLog<'a> {
        SecurityLog::new(self.connection)
    }

    pub fn one_time_links(&self) -> OneTimeLinks<'a> {
        OneTimeLinks::new(self.connection)
    }
}
