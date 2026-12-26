use jiff::{SignedDuration, Timestamp};
use perigee_core::{permission::UserId, secret::Secret};
use rusqlite::{Connection, OptionalExtension};

use crate::{StoreError, columns::Columns, fingerprint::fingerprint};

const REMEMBERED_FOR: SignedDuration = SignedDuration::from_hours(180 * 24);
const MOST_PER_USER: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeviceId(pub i64);

/// Browsers in which someone signed in completely. This lets nobody in, but
/// strangers who guess passwords cannot slow such a browser down.
pub struct KnownDevices<'a> {
    connection: &'a Connection,
}

impl<'a> KnownDevices<'a> {
    pub const REMEMBERED_FOR: SignedDuration = REMEMBERED_FOR;

    pub(crate) fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }

    pub fn add(
        &self,
        token: &Secret,
        user: UserId,
        now: Timestamp,
    ) -> Result<DeviceId, StoreError> {
        let columns = Columns::new()
            .set("token_hash", fingerprint(token.expose()))
            .set("user_id", user.0)
            .set("last_used_at", now.as_second());
        let id = columns.insert_into("panel_known_devices", self.connection)?;
        self.connection.execute(
            "DELETE FROM panel_known_devices WHERE user_id = ?1 AND id NOT IN (
                SELECT id FROM panel_known_devices WHERE user_id = ?1
                ORDER BY last_used_at DESC, id DESC LIMIT ?2
            )",
            (user.0, MOST_PER_USER),
        )?;
        Ok(DeviceId(id))
    }

    pub fn find(
        &self,
        token: &Secret,
        user: UserId,
        now: Timestamp,
    ) -> Result<Option<DeviceId>, StoreError> {
        let query = "SELECT id FROM panel_known_devices
             WHERE token_hash = ? AND user_id = ? AND last_used_at > ?";
        let oldest = now.as_second() - REMEMBERED_FOR.as_secs();
        let values = (fingerprint(token.expose()), user.0, oldest);
        let id = self.connection.query_row(query, values, |row| row.get(0));
        Ok(id.optional()?.map(DeviceId))
    }

    pub fn forget_all(&self, user: UserId, except: Option<DeviceId>) -> Result<(), StoreError> {
        let query = "DELETE FROM panel_known_devices WHERE user_id = ? AND id IS NOT ?";
        let except = except.map(|device| device.0);
        self.connection.execute(query, (user.0, except))?;
        Ok(())
    }

    pub fn touch(&self, id: DeviceId, now: Timestamp) -> Result<(), StoreError> {
        let query = "UPDATE panel_known_devices SET last_used_at = ? WHERE id = ?";
        self.connection.execute(query, (now.as_second(), id.0))?;
        Ok(())
    }
}
