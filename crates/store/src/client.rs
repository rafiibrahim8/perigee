use std::collections::HashSet;

use jiff::Timestamp;
use perigee_core::{
    address::Address,
    form::{ClientQuery, ClientUpdate, ExpiryFilter, SortDirection, SortField, StatusFilter},
    interface_name::InterfaceName,
    model::{Client, ClientDefaults, ClientId},
    number::Number,
    permission::UserId,
    secret::Secret,
};
use rusqlite::{Connection, OptionalExtension, Row, ToSql, params_from_iter};
use thiserror::Error;

use crate::{
    StoreError,
    columns::Columns,
    row::{
        as_json, hook_columns, hooks, list, number, obfuscation, obfuscation_columns, secret,
        unreadable,
    },
};

#[derive(Debug, Clone, PartialEq)]
pub struct SavedClient {
    pub client: Client,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClientPage {
    pub clients: Vec<SavedClient>,
    pub total: u32,
    pub page: u32,
    pub page_size: u32,
}

pub struct NewClient<'a> {
    pub owner: UserId,
    pub name: &'a str,
    pub ipv4_address: Address,
    pub ipv6_address: Address,
    /// Absent when only the device knows its private key.
    pub private_key: Option<&'a Secret>,
    pub public_key: &'a str,
    pub pre_shared_key: Option<&'a Secret>,
    pub expires_at: Option<&'a str>,
    pub enabled: bool,
}

pub struct Clients<'a> {
    connection: &'a Connection,
    interface: &'a InterfaceName,
}

impl<'a> Clients<'a> {
    pub(crate) fn new(connection: &'a Connection, interface: &'a InterfaceName) -> Self {
        Self {
            connection,
            interface,
        }
    }

    pub fn get(&self, id: ClientId) -> Result<Option<SavedClient>, StoreError> {
        let query = "SELECT * FROM clients_table WHERE id = ?";
        Ok(self
            .connection
            .query_row(query, [id.0], client_from)
            .optional()?)
    }

    pub fn all(&self) -> Result<Vec<SavedClient>, StoreError> {
        self.select("SELECT * FROM clients_table ORDER BY id", [])
    }

    pub fn all_by_name(&self) -> Result<Vec<SavedClient>, StoreError> {
        self.select("SELECT * FROM clients_table ORDER BY name", [])
    }

    pub fn with_ids(&self, ids: &HashSet<ClientId>) -> Result<Vec<SavedClient>, StoreError> {
        let query = "SELECT * FROM clients_table
             WHERE id IN (SELECT value FROM json_each(?)) ORDER BY id";
        self.select(query, [ids_as_json(ids)])
    }

    /// One page of the clients that match, or the last page if there are fewer.
    /// With an owner, nobody else's clients are counted or returned.
    pub fn page(
        &self,
        query: &ClientQuery,
        owner: Option<UserId>,
        online_public_keys: &[String],
        now: Timestamp,
    ) -> Result<ClientPage, StoreError> {
        let filter = Filter::new(query, owner, online_public_keys, now);
        let matching = filter.conditions();
        let total = self.connection.query_row(
            &format!("SELECT count(*) FROM clients_table WHERE {matching}"),
            params_from_iter(&filter.values),
            |row| row.get(0),
        )?;
        let page = query.page.min(u32::div_ceil(total, query.page_size).max(1));
        let clients = self.select(
            &format!(
                "SELECT * FROM clients_table WHERE {matching} ORDER BY {} LIMIT {} OFFSET {}",
                order(query),
                query.page_size,
                u64::from(page - 1) * u64::from(query.page_size),
            ),
            params_from_iter(&filter.values),
        )?;
        Ok(ClientPage {
            clients,
            total,
            page,
            page_size: query.page_size,
        })
    }

    pub fn is_public_key_taken(
        &self,
        public_key: &str,
        except: Option<ClientId>,
    ) -> Result<bool, StoreError> {
        let query = "SELECT EXISTS (SELECT 1 FROM clients_table
             WHERE interface_id = ? AND public_key = ? AND id IS NOT ?)";
        let except = except.map(|client| client.0);
        let values = (self.interface.as_str(), public_key, except);
        Ok(self.connection.query_row(query, values, |row| row.get(0))?)
    }

    pub fn insert(
        &self,
        client: &NewClient,
        defaults: &ClientDefaults,
    ) -> Result<ClientId, StoreError> {
        let columns = Columns::new()
            .set("user_id", client.owner.0)
            .set("interface_id", self.interface.as_str())
            .set("name", client.name)
            .set("ipv4_address", client.ipv4_address.to_string())
            .set("ipv6_address", client.ipv6_address.to_string())
            .set("private_key", client.private_key.map(Secret::expose))
            .set("public_key", client.public_key)
            .set("pre_shared_key", client.pre_shared_key.map(Secret::expose))
            .set("expires_at", client.expires_at)
            .set("enabled", client.enabled)
            .set("server_allowed_ips", as_json(&[]))
            .set("persistent_keepalive", defaults.persistent_keepalive.get())
            .set("mtu", defaults.mtu.map(Number::get))
            .and(obfuscation_columns(&defaults.obfuscation));
        let id = columns.insert_into("clients_table", self.connection)?;
        Ok(ClientId(id))
    }

    pub fn update(&self, id: ClientId, update: &ClientUpdate) -> Result<(), StoreError> {
        let columns = Columns::new()
            .set("name", &update.name)
            .set("enabled", update.enabled)
            .set("expires_at", &update.expires_at)
            .set("ipv4_address", update.ipv4_address.to_string())
            .set("ipv6_address", update.ipv6_address.to_string())
            .set("allowed_ips", update.allowed_ips.as_deref().map(as_json))
            .set("server_allowed_ips", as_json(&update.server_allowed_ips))
            .set("firewall_ips", update.firewall_ips.as_deref().map(as_json))
            .set("mtu", update.mtu)
            .set("persistent_keepalive", update.persistent_keepalive)
            .set("server_endpoint", &update.server_endpoint)
            .set("dns", update.dns.as_deref().map(as_json))
            .and(hook_columns(&update.hooks))
            .and(obfuscation_columns(&update.obfuscation));
        self.save(id, columns)
    }

    /// Only for a change of subnet. Other settings keep even those values that
    /// today's form would refuse.
    pub fn update_addresses(
        &self,
        id: ClientId,
        ipv4: Address,
        ipv6: Address,
    ) -> Result<(), StoreError> {
        let columns = Columns::new()
            .set("ipv4_address", ipv4.to_string())
            .set("ipv6_address", ipv6.to_string());
        self.save(id, columns)
    }

    pub fn update_keys(
        &self,
        id: ClientId,
        private_key: Option<&Secret>,
        public_key: &str,
    ) -> Result<(), StoreError> {
        let columns = Columns::new()
            .set("private_key", private_key.map(Secret::expose))
            .set("public_key", public_key);
        self.save(id, columns)
    }

    pub fn update_pre_shared_key(
        &self,
        id: ClientId,
        key: Option<&Secret>,
    ) -> Result<(), StoreError> {
        self.save(
            id,
            Columns::new().set("pre_shared_key", key.map(Secret::expose)),
        )
    }

    pub fn update_enabled(
        &self,
        ids: &HashSet<ClientId>,
        is_enabled: bool,
    ) -> Result<usize, StoreError> {
        let columns = Columns::new().set("enabled", is_enabled);
        let condition = "id IN (SELECT value FROM json_each(?))";
        let ids = ids_as_json(ids);
        Ok(columns.update("clients_table", condition, ids, self.connection)?)
    }

    pub fn delete(&self, ids: &HashSet<ClientId>) -> Result<usize, StoreError> {
        let query = "DELETE FROM clients_table WHERE id IN (SELECT value FROM json_each(?))";
        Ok(self.connection.execute(query, [ids_as_json(ids)])?)
    }

    fn select(
        &self,
        query: &str,
        values: impl rusqlite::Params,
    ) -> Result<Vec<SavedClient>, StoreError> {
        let mut query = self.connection.prepare(query)?;
        let clients = query.query_map(values, client_from)?;
        Ok(clients.collect::<Result<_, _>>()?)
    }

    fn save(&self, id: ClientId, columns: Columns) -> Result<(), StoreError> {
        columns.update_one(
            "clients_table",
            "id = ?",
            id.0,
            self.connection,
            "such client",
        )
    }
}

/// Conditions are fixed texts. Everything from a request is passed separately
/// as a value.
#[derive(Default)]
struct Filter {
    conditions: Vec<&'static str>,
    values: Vec<Box<dyn ToSql>>,
}

impl Filter {
    fn new(
        query: &ClientQuery,
        owner: Option<UserId>,
        online_public_keys: &[String],
        now: Timestamp,
    ) -> Self {
        let mut filter = Self::default();
        if let Some(owner) = owner {
            filter.require("user_id = ?", [owner.0]);
        }
        let text = query.filter.as_deref().map(str::trim).unwrap_or_default();
        if !text.is_empty() {
            let pattern = format!("%{}%", text.to_lowercase());
            filter.require(
                "(name LIKE ? OR ipv4_address LIKE ? OR ipv6_address LIKE ?)",
                [pattern.clone(), pattern.clone(), pattern],
            );
        }
        filter.require_status(query.status.unwrap_or_default(), online_public_keys);
        filter.require_expiry(query.expiry.unwrap_or_default(), now);
        filter
    }

    fn require_status(&mut self, status: StatusFilter, online_public_keys: &[String]) {
        match status {
            StatusFilter::All => {}
            StatusFilter::Enabled => self.require("enabled", [""; 0]),
            StatusFilter::Disabled => self.require("NOT enabled", [""; 0]),
            StatusFilter::Online => self.require(
                "enabled AND public_key IN (SELECT value FROM json_each(?))",
                [as_json(online_public_keys)],
            ),
            StatusFilter::Offline => self.require(
                "enabled AND public_key NOT IN (SELECT value FROM json_each(?))",
                [as_json(online_public_keys)],
            ),
        }
    }

    fn require_expiry(&mut self, expiry: ExpiryFilter, now: Timestamp) {
        let now = now.to_string();
        match expiry {
            ExpiryFilter::All => {}
            ExpiryFilter::Permanent => self.require("expires_at IS NULL", [""; 0]),
            ExpiryFilter::Expired => {
                self.require("julianday(expires_at) <= julianday(?)", [now]);
            }
            ExpiryFilter::Expiring => self.require(
                "julianday(expires_at) > julianday(?)
                 AND julianday(expires_at) <= julianday(?, '+7 days')",
                [now.clone(), now],
            ),
        }
    }

    fn require<const N: usize>(
        &mut self,
        condition: &'static str,
        values: [impl ToSql + 'static; N],
    ) {
        self.conditions.push(condition);
        for value in values {
            self.values.push(Box::new(value));
        }
    }

    fn conditions(&self) -> String {
        if self.conditions.is_empty() {
            "TRUE".to_owned()
        } else {
            self.conditions.join(" AND ")
        }
    }
}

fn order(query: &ClientQuery) -> String {
    let direction = match query.direction.unwrap_or_default() {
        SortDirection::Ascending => "ASC",
        SortDirection::Descending => "DESC",
    };
    let keys: &[&str] = match query.sort_by.unwrap_or_default() {
        SortField::Name => &["name", "id"],
        SortField::CreatedAt => &["julianday(created_at)", "id"],
        SortField::ExpiresAt => &["julianday(expires_at)", "id"],
        // As text, 10.8.0.10 would come before 10.8.0.2.
        SortField::Ipv4Address => &[
            "json_extract('[' || replace(ipv4_address, '.', ',') || ']', '$[0]')",
            "json_extract('[' || replace(ipv4_address, '.', ',') || ']', '$[1]')",
            "json_extract('[' || replace(ipv4_address, '.', ',') || ']', '$[2]')",
            "json_extract('[' || replace(ipv4_address, '.', ',') || ']', '$[3]')",
            "id",
        ],
    };
    let keys: Vec<_> = keys
        .iter()
        .map(|key| format!("{key} {direction}"))
        .collect();
    let keys = keys.join(", ");
    if query.sort_by == Some(SortField::ExpiresAt) {
        format!("expires_at IS NULL, {keys}")
    } else {
        keys
    }
}

fn ids_as_json(ids: &HashSet<ClientId>) -> String {
    let ids: Vec<_> = ids.iter().map(|id| id.0).collect();
    serde_json::Value::from(ids).to_string()
}

#[derive(Debug, Error)]
#[error("client {id} cannot be read: {source}")]
struct UnreadableClient {
    id: i64,
    source: rusqlite::Error,
}

fn client_from(row: &Row) -> rusqlite::Result<SavedClient> {
    let id = row.get("id")?;
    read_client(row, ClientId(id))
        .map_err(|source| unreadable(row, "id", UnreadableClient { id, source }))
}

fn read_client(row: &Row, id: ClientId) -> rusqlite::Result<SavedClient> {
    let client = Client {
        id,
        owner: UserId(row.get("user_id")?),
        name: row.get("name")?,
        enabled: row.get("enabled")?,
        ipv4_address: row.get("ipv4_address")?,
        ipv6_address: row.get("ipv6_address")?,
        private_key: secret(row, "private_key")?,
        public_key: row.get("public_key")?,
        pre_shared_key: secret(row, "pre_shared_key")?,
        expires_at: row.get("expires_at")?,
        allowed_ips: list(row, "allowed_ips")?,
        dns: list(row, "dns")?,
        server_allowed_ips: list(row, "server_allowed_ips")?.unwrap_or_default(),
        firewall_ips: list(row, "firewall_ips")?,
        server_endpoint: row.get("server_endpoint")?,
        persistent_keepalive: Number::from(row.get::<_, f64>("persistent_keepalive")?),
        mtu: number(row, "mtu")?,
        obfuscation: obfuscation(row)?,
        hooks: hooks(row)?,
    };
    Ok(SavedClient {
        client,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}
