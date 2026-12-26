use perigee_core::{model::ClientId, secret::Secret};
use rusqlite::{Connection, OptionalExtension, Row};

use crate::{StoreError, columns::Columns};

/// Whoever has the token may download the client's configuration once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OneTimeLink {
    pub client: ClientId,
    pub token: Secret,
    pub expires_at: String,
    pub created_at: String,
    pub updated_at: String,
}

pub struct OneTimeLinks<'a> {
    connection: &'a Connection,
}

impl<'a> OneTimeLinks<'a> {
    pub(crate) fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }

    pub fn find(&self, token: &str) -> Result<Option<OneTimeLink>, StoreError> {
        self.find_where("one_time_link = ?", token)
    }

    pub fn of_client(&self, client: ClientId) -> Result<Option<OneTimeLink>, StoreError> {
        self.find_where("id = ?", client.0)
    }

    pub fn all(&self) -> Result<Vec<OneTimeLink>, StoreError> {
        let query = "SELECT * FROM one_time_links_table ORDER BY id";
        let mut query = self.connection.prepare(query)?;
        let links = query.query_map([], link_from)?;
        Ok(links.collect::<Result<_, _>>()?)
    }

    /// A new link replaces the one before, which someone may have sent to the
    /// wrong person.
    pub fn save(
        &self,
        client: ClientId,
        token: &Secret,
        expires_at: &str,
    ) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO one_time_links_table (id, one_time_link, expires_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (id) DO UPDATE SET
                 one_time_link = ?2, expires_at = ?3, updated_at = CURRENT_TIMESTAMP",
            (client.0, token.expose(), expires_at),
        )?;
        Ok(())
    }

    pub fn update_expiry(&self, client: ClientId, expires_at: &str) -> Result<(), StoreError> {
        let columns = Columns::new().set("expires_at", expires_at);
        columns.update("one_time_links_table", "id = ?", client.0, self.connection)?;
        Ok(())
    }

    pub fn delete(&self, client: ClientId) -> Result<(), StoreError> {
        let query = "DELETE FROM one_time_links_table WHERE id = ?";
        self.connection.execute(query, [client.0])?;
        Ok(())
    }

    fn find_where(
        &self,
        condition: &'static str,
        wanted: impl rusqlite::ToSql,
    ) -> Result<Option<OneTimeLink>, StoreError> {
        let query = format!("SELECT * FROM one_time_links_table WHERE {condition}");
        let found = self.connection.query_row(&query, [wanted], link_from);
        Ok(found.optional()?)
    }
}

fn link_from(row: &Row) -> rusqlite::Result<OneTimeLink> {
    Ok(OneTimeLink {
        client: ClientId(row.get("id")?),
        token: Secret::new(row.get::<_, String>("one_time_link")?),
        expires_at: row.get("expires_at")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}
