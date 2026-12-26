//! Reads `wg0.json`, the file in which wg-easy 14 kept everything.

use serde_json::{Map, Value};
use thiserror::Error;

use crate::{
    address::{Address, Family},
    expiry::is_expiry,
    key::{ZERO_KEY, is_canonical_key},
    secret::Secret,
};

#[derive(Debug, PartialEq, Eq, Error)]
pub enum InvalidBackup {
    #[error("The backup must be a JSON document.")]
    NotJson,
    #[error("Invalid backup field: {0}")]
    Field(String),
}

#[derive(Debug, PartialEq, Eq)]
pub struct LegacyBackup {
    pub private_key: Secret,
    pub public_key: String,
    /// The server's own address. Its clients share the first three numbers.
    pub address: Address,
    pub clients: Vec<LegacyClient>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct LegacyClient {
    pub name: String,
    pub address: Address,
    pub private_key: Option<Secret>,
    pub public_key: String,
    pub pre_shared_key: Option<Secret>,
    pub expires_at: Option<String>,
    pub enabled: bool,
}

/// Errors name a client by its position, never by its content.
pub fn parse(file: &str) -> Result<LegacyBackup, InvalidBackup> {
    let file: Value = serde_json::from_str(file).map_err(|_| InvalidBackup::NotJson)?;
    let server = Section::new(&file, "server", "server".to_owned())?;
    let clients = file.get("clients").and_then(Value::as_object);
    let clients = clients.ok_or_else(|| InvalidBackup::Field("clients".to_owned()))?;
    Ok(LegacyBackup {
        private_key: server.read("privateKey", key).map(Secret::new)?,
        public_key: server.read("publicKey", key)?,
        address: server.read("address", ipv4_address)?,
        clients: clients
            .values()
            .enumerate()
            .map(|(index, client)| legacy_client(client, format!("clients.{index}")))
            .collect::<Result<_, _>>()?,
    })
}

fn legacy_client(client: &Value, path: String) -> Result<LegacyClient, InvalidBackup> {
    let fields = client.as_object();
    let client = Section {
        fields: fields.ok_or_else(|| InvalidBackup::Field(path.clone()))?,
        path,
    };
    Ok(LegacyClient {
        name: client.read("name", name)?,
        address: client.read("address", ipv4_address)?,
        private_key: client.read_optional("privateKey", key)?.map(Secret::new),
        public_key: client.read("publicKey", key)?,
        pre_shared_key: client
            .read_optional("preSharedKey", any_key)?
            .filter(|key| key != ZERO_KEY)
            .map(Secret::new),
        expires_at: client.read_optional("expiredAt", moment)?,
        enabled: client.read("enabled", Value::as_bool)?,
    })
}

struct Section<'a> {
    fields: &'a Map<String, Value>,
    path: String,
}

impl<'a> Section<'a> {
    fn new(parent: &'a Value, name: &str, path: String) -> Result<Self, InvalidBackup> {
        let fields = parent.get(name).and_then(Value::as_object);
        let fields = fields.ok_or_else(|| InvalidBackup::Field(path.clone()))?;
        Ok(Self { fields, path })
    }

    fn read<T>(
        &self,
        name: &str,
        rule: impl Fn(&'a Value) -> Option<T>,
    ) -> Result<T, InvalidBackup> {
        let value = self.fields.get(name).and_then(rule);
        value.ok_or_else(|| InvalidBackup::Field(format!("{}.{name}", self.path)))
    }

    /// wg-easy 14 left out what it did not have, or saved something empty.
    fn read_optional<T>(
        &self,
        name: &str,
        rule: impl Fn(&'a Value) -> Option<T>,
    ) -> Result<Option<T>, InvalidBackup> {
        match self.fields.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(text)) if text.is_empty() => Ok(None),
            Some(_) => self.read(name, rule).map(Some),
        }
    }
}

fn any_key(value: &Value) -> Option<String> {
    let key = value.as_str().filter(|text| is_canonical_key(text));
    key.map(str::to_owned)
}

fn key(value: &Value) -> Option<String> {
    any_key(value).filter(|key| key != ZERO_KEY)
}

fn name(value: &Value) -> Option<String> {
    let name = value.as_str()?;
    let is_line = !name.is_empty() && !name.chars().any(char::is_control);
    is_line.then(|| name.to_owned())
}

/// Unlike a missing date, an unreadable one must not mean unlimited access.
fn moment(value: &Value) -> Option<String> {
    let text = value.as_str().filter(|text| is_expiry(text))?;
    Some(text.to_owned())
}

fn ipv4_address(value: &Value) -> Option<Address> {
    let address: Address = value.as_str()?.parse().ok()?;
    (address.family() == Family::V4).then_some(address)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const KEY: &str = "JPJ2DWzJbwrRkY6cPbZaJasL6bHQOM6J2Ollx4D/OHU=";

    fn backup(client: &Value) -> String {
        json!({
            "server": { "privateKey": KEY, "publicKey": KEY, "address": "10.8.0.1" },
            "clients": { "some-id": client },
        })
        .to_string()
    }

    fn client() -> Value {
        json!({
            "id": "some-id", "name": "Laptop", "address": "10.8.0.2", "privateKey": KEY,
            "publicKey": KEY, "preSharedKey": KEY, "createdAt": "x", "enabled": true,
        })
    }

    fn client_with(field: &str, value: Value) -> Value {
        let mut client = client();
        client[field] = value;
        client
    }

    #[test]
    fn a_complete_backup_is_read() {
        let backup = parse(&backup(&client())).unwrap();
        let client = &backup.clients[0];
        assert_eq!(client.name, "Laptop");
        assert_eq!(client.address.to_string(), "10.8.0.2");
        assert_eq!(client.pre_shared_key, Some(Secret::new(KEY)));
    }

    #[test]
    fn missing_keys_may_be_empty() {
        for empty in ["privateKey", "preSharedKey"] {
            for nothing in [json!(""), json!(null)] {
                let backup = parse(&backup(&client_with(empty, nothing))).unwrap();
                let client = &backup.clients[0];
                assert!(client.private_key.is_none() || client.pre_shared_key.is_none());
            }
        }
    }

    #[test]
    fn temporary_access_stays_temporary() {
        let end = "2026-12-25T00:00:00.000Z";
        let expiry = |value| {
            let backup = parse(&backup(&client_with("expiredAt", value)));
            backup.unwrap().clients[0].expires_at.clone()
        };
        assert_eq!(expiry(json!(end)).as_deref(), Some(end));
        assert_eq!(expiry(json!(null)), None);
    }

    #[test]
    fn harmful_values_are_refused_without_repeating_them() {
        for (field, value) in [
            ("name", json!("a\nPostUp = reboot")),
            ("name", json!("")),
            ("address", json!("10.8.0.2; reboot")),
            ("address", json!("fd00::2")),
            ("privateKey", json!("short")),
            ("publicKey", json!(ZERO_KEY)),
            ("publicKey", json!("")),
            ("preSharedKey", json!(7)),
            ("enabled", json!("yes")),
            ("expiredAt", json!("tomorrow")),
        ] {
            let error = parse(&backup(&client_with(field, value))).unwrap_err();
            assert_eq!(error, InvalidBackup::Field(format!("clients.0.{field}")));
        }
    }

    #[test]
    fn other_documents_are_refused() {
        assert_eq!(parse("{"), Err(InvalidBackup::NotJson));
        for (file, field) in [("[]", "server"), ("{\"server\":{}}", "clients")] {
            assert_eq!(parse(file), Err(InvalidBackup::Field(field.to_owned())));
        }
    }
}
