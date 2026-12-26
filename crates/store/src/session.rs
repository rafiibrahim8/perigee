use jiff::{SignedDuration, Timestamp};
use perigee_core::{model::User, permission::UserId, secret::Secret};
use rusqlite::{Connection, OptionalExtension, Row};

use crate::{
    StoreError, columns::Columns, fingerprint::fingerprint, row::unreadable, user::user_from,
};

/// How long a session without "remember me" survives without being used.
const LONGEST_PAUSE: SignedDuration = SignedDuration::from_hours(24);
/// Saving every single use would write to the disk on every request.
const USE_PRECISION: SignedDuration = SignedDuration::from_mins(1);
const MOST_PER_USER: u32 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionId(pub i64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: SessionId,
    pub created_at: Timestamp,
    pub last_used_at: Timestamp,
    /// Absent when the session ends with the browser.
    pub expires_at: Option<Timestamp>,
    /// When the user last proved who they are.
    pub confirmed_at: Timestamp,
    pub address: String,
    pub browser: String,
}

pub struct NewSession<'a> {
    pub token: &'a Secret,
    pub user: &'a User,
    pub expires_at: Option<Timestamp>,
    pub address: &'a str,
    pub browser: &'a str,
}

struct SavedSession {
    session: Session,
    user_id: i64,
    credentials: String,
}

/// Who is signed in. Only hashes of the tokens are saved, so a copy of the
/// database does not let anyone in.
pub struct Sessions<'a> {
    connection: &'a Connection,
}

impl<'a> Sessions<'a> {
    pub(crate) fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }

    pub fn start(&self, session: &NewSession, now: Timestamp) -> Result<SessionId, StoreError> {
        self.delete_ended(now)?;
        let user = session.user;
        let columns = Columns::new()
            .set("token_hash", fingerprint(session.token.expose()))
            .set("user_id", user.id.0)
            .set("credentials", credentials(user))
            .set("created_at", now.as_second())
            .set("last_used_at", now.as_second())
            .set("expires_at", session.expires_at.map(Timestamp::as_second))
            .set("confirmed_at", now.as_second())
            .set("address", session.address)
            .set("browser", session.browser);
        let id = columns.insert_into("panel_sessions", self.connection)?;
        self.connection.execute(
            "DELETE FROM panel_sessions WHERE user_id = ?1 AND id NOT IN (
                 SELECT id FROM panel_sessions WHERE user_id = ?1 ORDER BY id DESC LIMIT ?2
             )",
            (user.id.0, MOST_PER_USER),
        )?;
        Ok(SessionId(id))
    }

    /// Nothing if the session ended, or if the password or second factor has
    /// changed since. That holds even when another program changed them.
    pub fn find(
        &self,
        token: &Secret,
        now: Timestamp,
    ) -> Result<Option<(Session, User)>, StoreError> {
        let Some(saved) = self.saved(token)? else {
            return Ok(None);
        };
        let query = "SELECT * FROM users_table WHERE id = ?";
        let user = self.connection.query_row(query, [saved.user_id], user_from);
        let is_valid =
            |user: &User| !has_ended(&saved.session, now) && credentials(user) == saved.credentials;
        let user = user.optional()?.filter(is_valid);
        Ok(user.map(|user| (saved.session, user)))
    }

    fn saved(&self, token: &Secret) -> Result<Option<SavedSession>, StoreError> {
        let query = "SELECT * FROM panel_sessions WHERE token_hash = ?";
        let hash = fingerprint(token.expose());
        let saved = self.connection.query_row(query, [hash], |row| {
            Ok(SavedSession {
                session: session_from(row)?,
                user_id: row.get("user_id")?,
                credentials: row.get("credentials")?,
            })
        });
        Ok(saved.optional()?)
    }

    pub fn needs_touch(session: &Session, now: Timestamp) -> bool {
        now.duration_since(session.last_used_at) >= USE_PRECISION
    }

    pub fn touch(&self, id: SessionId, now: Timestamp) -> Result<(), StoreError> {
        let query = "UPDATE panel_sessions SET last_used_at = ? WHERE id = ?";
        self.connection.execute(query, (now.as_second(), id.0))?;
        Ok(())
    }

    pub fn confirm(&self, id: SessionId, now: Timestamp) -> Result<(), StoreError> {
        let query = "UPDATE panel_sessions SET confirmed_at = ? WHERE id = ?";
        self.connection.execute(query, (now.as_second(), id.0))?;
        Ok(())
    }

    pub fn of_user(&self, user: &User, now: Timestamp) -> Result<Vec<Session>, StoreError> {
        let query = "SELECT * FROM panel_sessions
             WHERE user_id = ? AND credentials = ? ORDER BY last_used_at DESC, id DESC";
        let mut query = self.connection.prepare(query)?;
        let sessions = query.query_map((user.id.0, credentials(user)), session_from)?;
        let mut sessions: Vec<_> = sessions.collect::<Result<_, _>>()?;
        sessions.retain(|session| !has_ended(session, now));
        Ok(sessions)
    }

    pub fn end(&self, token: &Secret) -> Result<(), StoreError> {
        let query = "DELETE FROM panel_sessions WHERE token_hash = ?";
        self.connection
            .execute(query, [fingerprint(token.expose())])?;
        Ok(())
    }

    /// Returns whether the user had such a session.
    pub fn end_one(&self, user: UserId, id: SessionId) -> Result<bool, StoreError> {
        let query = "DELETE FROM panel_sessions WHERE user_id = ? AND id = ?";
        Ok(self.connection.execute(query, (user.0, id.0))? > 0)
    }

    pub fn end_all(&self, user: UserId, except: Option<SessionId>) -> Result<(), StoreError> {
        let query = "DELETE FROM panel_sessions WHERE user_id = ? AND id IS NOT ?";
        let except = except.map(|session| session.0);
        self.connection.execute(query, (user.0, except))?;
        Ok(())
    }

    pub fn delete_ended(&self, now: Timestamp) -> Result<(), StoreError> {
        self.connection.execute(
            "DELETE FROM panel_sessions
             WHERE expires_at <= ?1 OR (expires_at IS NULL AND last_used_at <= ?1 - ?2)",
            (now.as_second(), LONGEST_PAUSE.as_secs()),
        )?;
        Ok(())
    }
}

fn has_ended(session: &Session, now: Timestamp) -> bool {
    match session.expires_at {
        Some(moment) => now >= moment,
        None => now.duration_since(session.last_used_at) >= LONGEST_PAUSE,
    }
}

/// Changes whenever a login with the old credentials should stop working.
fn credentials(user: &User) -> String {
    let password = user.password_hash.as_ref().map_or("", Secret::expose);
    let second_factor = user
        .two_factor_key
        .as_ref()
        .filter(|_| user.two_factor_enabled);
    let second_factor = second_factor.map_or("", Secret::expose);
    fingerprint(&format!("{password}\n{second_factor}"))
}

fn session_from(row: &Row) -> rusqlite::Result<Session> {
    Ok(Session {
        id: SessionId(row.get("id")?),
        created_at: moment(row, "created_at")?,
        last_used_at: moment(row, "last_used_at")?,
        expires_at: match row.get::<_, Option<i64>>("expires_at")? {
            Some(_) => Some(moment(row, "expires_at")?),
            None => None,
        },
        confirmed_at: moment(row, "confirmed_at")?,
        address: row.get("address")?,
        browser: row.get("browser")?,
    })
}

pub(crate) fn moment(row: &Row, column: &str) -> rusqlite::Result<Timestamp> {
    Timestamp::from_second(row.get(column)?).map_err(|error| unreadable(row, column, error))
}
