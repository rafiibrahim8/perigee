use perigee_core::{
    model::{OAuthAccount, OAuthProvider, User},
    permission::{Role, UserId},
    secret::Secret,
};
use rusqlite::{Connection, OptionalExtension, Row, ToSql, params_from_iter};
use thiserror::Error;

use crate::{
    StoreError,
    columns::Columns,
    row::{secret, unreadable},
};

#[derive(Debug, Error)]
#[error("unknown {0}")]
struct Unknown(&'static str);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewUser {
    pub username: String,
    pub password_hash: Option<Secret>,
    pub email: Option<String>,
    pub name: String,
    pub role: Role,
    pub oauth: Option<OAuthAccount>,
}

pub struct Users<'a> {
    connection: &'a Connection,
}

impl<'a> Users<'a> {
    pub(crate) fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }

    pub fn get(&self, id: UserId) -> Result<Option<User>, StoreError> {
        self.find_where("id = ?", [id.0])
    }

    pub fn by_username(&self, username: &str) -> Result<Option<User>, StoreError> {
        self.find_where("username = ?", [username])
    }

    pub fn by_email(&self, email: &str) -> Result<Option<User>, StoreError> {
        self.find_where("email = ?", [email])
    }

    pub fn by_oauth(&self, account: &OAuthAccount) -> Result<Option<User>, StoreError> {
        let wanted = [provider_name(account.provider), &account.subject];
        self.find_where("oauth_provider = ? AND oauth_id = ?", wanted)
    }

    pub fn all(&self) -> Result<Vec<User>, StoreError> {
        let mut query = self
            .connection
            .prepare("SELECT * FROM users_table ORDER BY id")?;
        let users = query.query_map([], user_from)?;
        Ok(users.collect::<Result<_, _>>()?)
    }

    pub fn count(&self) -> Result<u32, StoreError> {
        let query = "SELECT count(*) FROM users_table";
        Ok(self.connection.query_row(query, [], |row| row.get(0))?)
    }

    pub fn insert(&self, user: &NewUser) -> Result<UserId, StoreError> {
        let columns = Columns::new()
            .set("username", &user.username)
            .set("password", user.password_hash.as_ref().map(Secret::expose))
            .set("email", &user.email)
            .set("name", &user.name)
            .set("role", role_number(user.role))
            .set("totp_verified", false)
            .set("enabled", true)
            .and(oauth_columns(user.oauth.as_ref()));
        Ok(UserId(columns.insert_into("users_table", self.connection)?))
    }

    pub fn update_profile(
        &self,
        id: UserId,
        name: &str,
        email: Option<&str>,
    ) -> Result<(), StoreError> {
        self.save(id, Columns::new().set("name", name).set("email", email))
    }

    pub fn update_password(&self, id: UserId, hash: &Secret) -> Result<(), StoreError> {
        self.save(id, Columns::new().set("password", hash.expose()))
    }

    /// A new key stays unused until its owner proves that their app knows it.
    pub fn prepare_two_factor(&self, id: UserId, key: &Secret) -> Result<(), StoreError> {
        let columns = Columns::new()
            .set("totp_key", key.expose())
            .set("totp_verified", false);
        self.save(id, columns)
    }

    pub fn enable_two_factor(&self, id: UserId) -> Result<(), StoreError> {
        let columns = Columns::new().set("totp_verified", true);
        let condition = "id = ? AND totp_key IS NOT NULL";
        columns.update_one("users_table", condition, id.0, self.connection, "such user")
    }

    pub fn remove_two_factor(&self, id: UserId) -> Result<(), StoreError> {
        let columns = Columns::new()
            .set("totp_key", None::<&str>)
            .set("totp_verified", false);
        self.save(id, columns)
    }

    pub fn update_oauth(
        &self,
        id: UserId,
        account: Option<&OAuthAccount>,
    ) -> Result<(), StoreError> {
        self.save(id, oauth_columns(account))
    }

    fn save(&self, id: UserId, columns: Columns) -> Result<(), StoreError> {
        columns.update_one("users_table", "id = ?", id.0, self.connection, "such user")
    }

    fn find_where<const N: usize>(
        &self,
        condition: &'static str,
        wanted: [impl ToSql; N],
    ) -> Result<Option<User>, StoreError> {
        let query = format!("SELECT * FROM users_table WHERE {condition}");
        let values = params_from_iter(wanted);
        let found = self.connection.query_row(&query, values, user_from);
        Ok(found.optional()?)
    }
}

pub(crate) fn user_from(row: &Row) -> rusqlite::Result<User> {
    Ok(User {
        id: UserId(row.get("id")?),
        username: row.get("username")?,
        password_hash: secret(row, "password")?,
        email: row.get("email")?,
        name: row.get("name")?,
        role: role_from(row)?,
        two_factor_key: secret(row, "totp_key")?,
        two_factor_enabled: row.get("totp_verified")?,
        enabled: row.get("enabled")?,
        oauth: oauth_from(row)?,
    })
}

fn role_number(role: Role) -> i64 {
    match role {
        Role::Admin => 1,
        Role::Client => 2,
    }
}

fn role_from(row: &Row) -> rusqlite::Result<Role> {
    match row.get("role")? {
        1 => Ok(Role::Admin),
        2 => Ok(Role::Client),
        _ => Err(unreadable(row, "role", Unknown("role"))),
    }
}

fn provider_name(provider: OAuthProvider) -> &'static str {
    match provider {
        OAuthProvider::Google => "google",
        OAuthProvider::GitHub => "github",
        OAuthProvider::Oidc => "oidc",
    }
}

fn oauth_from(row: &Row) -> rusqlite::Result<Option<OAuthAccount>> {
    let provider: Option<String> = row.get("oauth_provider")?;
    let subject: Option<String> = row.get("oauth_id")?;
    let (Some(provider), Some(subject)) = (provider, subject) else {
        return Ok(None);
    };
    let provider = match provider.as_str() {
        "google" => OAuthProvider::Google,
        "github" => OAuthProvider::GitHub,
        "oidc" => OAuthProvider::Oidc,
        _ => return Err(unreadable(row, "oauth_provider", Unknown("OAuth provider"))),
    };
    Ok(Some(OAuthAccount { provider, subject }))
}

fn oauth_columns(account: Option<&OAuthAccount>) -> Columns<'_> {
    Columns::new()
        .set(
            "oauth_provider",
            account.map(|account| provider_name(account.provider)),
        )
        .set("oauth_id", account.map(|account| &account.subject))
}
