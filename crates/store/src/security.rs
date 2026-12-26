use jiff::{SignedDuration, Timestamp};
use perigee_core::permission::UserId;
use rusqlite::{Connection, Row};

use crate::{StoreError, columns::Columns, session::moment};

const MOST_FAILURES_PER_KIND: u32 = 1000;
const MOST_SUCCESSES_PER_USER: u32 = 1000;
const REPEATED_WITHIN: SignedDuration = SignedDuration::from_hours(1);

/// Something an administrator may want to know about later. It never contains
/// a password, a key or a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecurityEvent {
    pub happened_at: Timestamp,
    pub kind: String,
    pub is_failure: bool,
    pub detail: Option<String>,
    pub username: Option<String>,
    pub address: String,
}

/// Equal failures within an hour are saved once, with the latest moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedSecurityEvent {
    pub event: SecurityEvent,
    pub times: u32,
}

pub struct SecurityLog<'a> {
    connection: &'a Connection,
}

impl<'a> SecurityLog<'a> {
    pub(crate) fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }

    /// Keeps only the newest events, so nobody can fill the disk. Every kind of
    /// failure counts for itself, and so does every user, so nobody can push out
    /// what others did, or what they did themselves.
    pub fn add(&self, event: &SecurityEvent) -> Result<(), StoreError> {
        if event.is_failure && self.repeat(event)? {
            return Ok(());
        }
        let columns = Columns::new()
            .set("happened_at", event.happened_at.as_second())
            .set("kind", &event.kind)
            .set("is_failure", event.is_failure)
            .set("detail", &event.detail)
            .set("username", &event.username)
            .set("address", &event.address)
            .set("times", 1);
        columns.insert_into("panel_security_events", self.connection)?;
        if event.is_failure {
            self.connection.execute(
                "DELETE FROM panel_security_events
                 WHERE is_failure AND kind = ?1 AND id NOT IN (
                    SELECT id FROM panel_security_events WHERE is_failure AND kind = ?1
                    ORDER BY happened_at DESC, id DESC LIMIT ?2
                )",
                (&event.kind, MOST_FAILURES_PER_KIND),
            )?;
        } else {
            self.connection.execute(
                "DELETE FROM panel_security_events
                 WHERE NOT is_failure AND username IS ?1 AND id NOT IN (
                    SELECT id FROM panel_security_events
                    WHERE NOT is_failure AND username IS ?1
                    ORDER BY happened_at DESC, id DESC LIMIT ?2
                )",
                (&event.username, MOST_SUCCESSES_PER_USER),
            )?;
        }
        Ok(())
    }

    /// Counts the failure if the same one is already there.
    fn repeat(&self, event: &SecurityEvent) -> Result<bool, StoreError> {
        let changed = self.connection.execute(
            "UPDATE panel_security_events SET times = times + 1, happened_at = ?1
             WHERE is_failure AND kind = ?2 AND username IS ?3 AND address = ?4
             AND happened_at > ?1 - ?5",
            (
                event.happened_at.as_second(),
                &event.kind,
                &event.username,
                &event.address,
                REPEATED_WITHIN.as_secs(),
            ),
        )?;
        Ok(changed > 0)
    }

    /// How often this kind of failure happened to someone lately, but only since
    /// they last did what makes the earlier ones harmless.
    pub fn failures_since(
        &self,
        username: &str,
        kind: &str,
        remedy: &str,
        since: Timestamp,
    ) -> Result<u32, StoreError> {
        let query = "SELECT COALESCE(SUM(times), 0) FROM panel_security_events
             WHERE is_failure AND username = ?1 AND kind = ?2 AND happened_at > ?4
             AND happened_at > COALESCE((
                SELECT MAX(happened_at) FROM panel_security_events
                WHERE NOT is_failure AND username = ?1 AND kind = ?3
             ), 0)";
        let parameters = (username, kind, remedy, since.as_second());
        let mut query = self.connection.prepare(query)?;
        Ok(query.query_row(parameters, |row| row.get(0))?)
    }

    pub fn newest_first(&self) -> Result<Vec<SavedSecurityEvent>, StoreError> {
        let query = "SELECT * FROM panel_security_events ORDER BY happened_at DESC, id DESC";
        let mut query = self.connection.prepare(query)?;
        let events = query.query_map([], event_from)?;
        Ok(events.collect::<Result<_, _>>()?)
    }
}

fn event_from(row: &Row) -> rusqlite::Result<SavedSecurityEvent> {
    let event = SecurityEvent {
        happened_at: moment(row, "happened_at")?,
        kind: row.get("kind")?,
        is_failure: row.get("is_failure")?,
        detail: row.get("detail")?,
        username: row.get("username")?,
        address: row.get("address")?,
    };
    let times = row.get("times")?;
    Ok(SavedSecurityEvent { event, times })
}

/// Remembers the latest two-factor code of every user, because a code stays
/// valid for a while and someone may have watched it being typed.
pub struct UsedCodes<'a> {
    connection: &'a Connection,
}

impl<'a> UsedCodes<'a> {
    pub(crate) fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }

    /// Returns false if this code, or a later one, was used before.
    pub fn use_once(&self, user: UserId, period: u64) -> Result<bool, StoreError> {
        let period = i64::try_from(period).unwrap_or(i64::MAX);
        let changed = self.connection.execute(
            "INSERT INTO panel_used_codes (user_id, latest_period) VALUES (?, ?)
             ON CONFLICT (user_id) DO UPDATE SET latest_period = excluded.latest_period
             WHERE excluded.latest_period > latest_period",
            (user.0, period),
        )?;
        Ok(changed > 0)
    }

    /// A new second factor starts from the beginning.
    pub fn forget(&self, user: UserId) -> Result<(), StoreError> {
        let query = "DELETE FROM panel_used_codes WHERE user_id = ?";
        self.connection.execute(query, [user.0])?;
        Ok(())
    }
}
