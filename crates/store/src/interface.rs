use perigee_core::{
    address::{AddressError, Family, Subnet},
    form::{DefaultsUpdate, InterfaceUpdate, SubnetUpdate},
    interface_name::InterfaceName,
    model::{ClientDefaults, Hooks, Interface, PeerObfuscation, SharedObfuscation},
    number::Number,
    secret::Secret,
};
use rusqlite::{Connection, OptionalExtension, Row};

use crate::{
    StoreError,
    columns::Columns,
    row::{
        as_json, hook_columns, hooks, list, number, obfuscation, obfuscation_columns, parsed,
        secret, unreadable,
    },
};

/// The end of the hooks that wg-easy installs by default.
const IPV6_POST_UP: &str = " ip6tables -t nat -A POSTROUTING -s {{ipv6Cidr}} -o {{device}} -j MASQUERADE; ip6tables -A INPUT -p udp -m udp --dport {{port}} -j ACCEPT; ip6tables -A FORWARD -i {{interface}} -j ACCEPT; ip6tables -A FORWARD -o {{interface}} -j ACCEPT;";
const IPV6_POST_DOWN: &str = " ip6tables -t nat -D POSTROUTING -s {{ipv6Cidr}} -o {{device}} -j MASQUERADE; ip6tables -D INPUT -p udp -m udp --dport {{port}} -j ACCEPT; ip6tables -D FORWARD -i {{interface}} -j ACCEPT; ip6tables -D FORWARD -o {{interface}} -j ACCEPT;";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsGroup {
    Interface,
    Hooks,
    Defaults,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Times {
    pub created_at: String,
    pub updated_at: String,
}

/// The server's side of the tunnel, and what new clients inherit from it.
pub struct Interfaces<'a> {
    connection: &'a Connection,
    name: &'a str,
}

impl<'a> Interfaces<'a> {
    pub(crate) fn new(connection: &'a Connection, name: &'a InterfaceName) -> Self {
        Self {
            connection,
            name: name.as_str(),
        }
    }

    pub fn get(&self) -> Result<Interface, StoreError> {
        let query = "SELECT * FROM interfaces_table WHERE name = ?";
        self.find(query, "interface", interface_from)
    }

    pub fn hooks(&self) -> Result<Hooks, StoreError> {
        self.find("SELECT * FROM hooks_table WHERE id = ?", "hooks", hooks)
    }

    pub fn defaults(&self) -> Result<ClientDefaults, StoreError> {
        let query = "SELECT * FROM user_configs_table WHERE id = ?";
        self.find(query, "client defaults", defaults_from)
    }

    pub fn times(&self, group: SettingsGroup) -> Result<Times, StoreError> {
        let query = match group {
            SettingsGroup::Interface => "SELECT * FROM interfaces_table WHERE name = ?",
            SettingsGroup::Hooks => "SELECT * FROM hooks_table WHERE id = ?",
            SettingsGroup::Defaults => "SELECT * FROM user_configs_table WHERE id = ?",
        };
        self.find(query, "settings", |row| {
            Ok(Times {
                created_at: row.get("created_at")?,
                updated_at: row.get("updated_at")?,
            })
        })
    }

    pub fn update(&self, update: &InterfaceUpdate) -> Result<(), StoreError> {
        let columns = Columns::new()
            .set("device", &update.device)
            .set("port", update.port)
            .set("mtu", update.mtu)
            .set("routing_table", &update.routing_table)
            .set("enabled", update.enabled)
            .set("firewall_enabled", update.firewall_enabled)
            .and(shared_obfuscation_columns(&update.shared_obfuscation))
            .and(obfuscation_columns(&update.obfuscation));
        self.save(columns)
    }

    pub fn update_subnets(&self, subnets: &SubnetUpdate) -> Result<(), StoreError> {
        let columns = Columns::new()
            .set("ipv4_cidr", subnets.ipv4.to_string())
            .set("ipv6_cidr", subnets.ipv6.to_string());
        self.save(columns)
    }

    pub fn update_keys(&self, private_key: &Secret, public_key: &str) -> Result<(), StoreError> {
        let columns = Columns::new()
            .set("private_key", private_key.expose())
            .set("public_key", public_key);
        self.save(columns)
    }

    pub fn update_magic_headers(&self, headers: &[String; 4]) -> Result<(), StoreError> {
        let [h1, h2, h3, h4] = headers;
        let columns = Columns::new()
            .set("h1", h1)
            .set("h2", h2)
            .set("h3", h3)
            .set("h4", h4);
        self.save(columns)
    }

    pub fn update_port(&self, port: u16) -> Result<(), StoreError> {
        self.save(Columns::new().set("port", port))
    }

    pub fn update_hooks(&self, hooks: &Hooks) -> Result<(), StoreError> {
        let columns = hook_columns(hooks);
        columns.update_one("hooks_table", "id = ?", self.name, self.connection, "hooks")
    }

    pub fn update_defaults(&self, update: &DefaultsUpdate) -> Result<(), StoreError> {
        let shape = &update.obfuscation;
        let [i1, i2, i3, i4, i5] = &shape.signature_packets;
        let columns = Columns::new()
            .set("host", &update.host)
            .set("port", update.port)
            .set("default_mtu", update.mtu)
            .set("default_persistent_keepalive", update.persistent_keepalive)
            .set(
                "default_generate_pre_shared_key",
                update.generate_pre_shared_key,
            )
            .set("default_dns", as_json(&update.dns))
            .set("default_allowed_ips", as_json(&update.allowed_ips))
            .set("default_j_c", shape.junk_count.map(Number::get))
            .set("default_j_min", shape.junk_min_size.map(Number::get))
            .set("default_j_max", shape.junk_max_size.map(Number::get))
            .set("default_i1", i1)
            .set("default_i2", i2)
            .set("default_i3", i3)
            .set("default_i4", i4)
            .set("default_i5", i5);
        self.save_defaults(columns)
    }

    pub fn update_endpoint(&self, host: &str, port: u16) -> Result<(), StoreError> {
        self.save_defaults(Columns::new().set("host", host).set("port", port))
    }

    pub fn update_default_dns(&self, dns: &[String]) -> Result<(), StoreError> {
        self.save_defaults(Columns::new().set("default_dns", as_json(dns)))
    }

    pub fn update_default_allowed_ips(&self, allowed_ips: &[String]) -> Result<(), StoreError> {
        self.save_defaults(Columns::new().set("default_allowed_ips", as_json(allowed_ips)))
    }

    /// Renames the saved interface to the configured name. Its hooks, defaults
    /// and clients follow, because they refer to it by name.
    pub(crate) fn adopt_configured_name(&self) -> Result<(), StoreError> {
        let query = "SELECT name FROM interfaces_table LIMIT 1";
        let saved: Option<String> = self
            .connection
            .query_row(query, [], |row| row.get(0))
            .optional()?;
        let saved = saved.ok_or(StoreError::Missing("interface"))?;
        if saved != self.name {
            let rename = Columns::new().set("name", self.name);
            rename.update("interfaces_table", "name = ?", saved, self.connection)?;
        }
        Ok(())
    }

    pub(crate) fn remove_default_ipv6_hooks(&self) -> Result<(), StoreError> {
        let saved = self.hooks()?;
        let without_ipv6 = Hooks {
            post_up: saved.post_up.replacen(IPV6_POST_UP, "", 1),
            post_down: saved.post_down.replacen(IPV6_POST_DOWN, "", 1),
            ..saved.clone()
        };
        if without_ipv6 == saved {
            return Ok(());
        }
        self.update_hooks(&without_ipv6)
    }

    fn find<T>(
        &self,
        query: &str,
        what: &'static str,
        read: fn(&Row) -> rusqlite::Result<T>,
    ) -> Result<T, StoreError> {
        let found = self.connection.query_row(query, [self.name], read);
        found.optional()?.ok_or(StoreError::Missing(what))
    }

    fn save(&self, columns: Columns) -> Result<(), StoreError> {
        let table = "interfaces_table";
        columns.update_one(table, "name = ?", self.name, self.connection, "interface")
    }

    fn save_defaults(&self, columns: Columns) -> Result<(), StoreError> {
        let table = "user_configs_table";
        columns.update_one(
            table,
            "id = ?",
            self.name,
            self.connection,
            "client defaults",
        )
    }
}

fn interface_from(row: &Row) -> rusqlite::Result<Interface> {
    Ok(Interface {
        name: parsed(row, "name")?,
        device: row.get("device")?,
        port: row.get("port")?,
        private_key: Secret::new(row.get::<_, String>("private_key")?),
        public_key: row.get("public_key")?,
        ipv4_subnet: subnet(row, "ipv4_cidr", Family::V4)?,
        ipv6_subnet: subnet(row, "ipv6_cidr", Family::V6)?,
        mtu: number(row, "mtu")?,
        routing_table: row.get("routing_table")?,
        shared_obfuscation: shared_obfuscation(row)?,
        obfuscation: obfuscation(row)?,
        enabled: row.get("enabled")?,
        firewall_enabled: row.get("firewall_enabled")?,
    })
}

fn subnet(row: &Row, column: &str, family: Family) -> rusqlite::Result<Subnet> {
    let subnet: Subnet = parsed(row, column)?;
    if subnet.family() == family {
        Ok(subnet)
    } else {
        Err(unreadable(row, column, AddressError::InvalidSubnet))
    }
}

fn shared_obfuscation(row: &Row) -> rusqlite::Result<SharedObfuscation> {
    Ok(SharedObfuscation {
        padding_sizes: [
            number(row, "s1")?,
            number(row, "s2")?,
            number(row, "s3")?,
            number(row, "s4")?,
        ],
        magic_headers: [
            row.get("h1")?,
            row.get("h2")?,
            row.get("h3")?,
            row.get("h4")?,
        ],
        header_protection_key: secret(row, "header_protection_key")?,
        random_trailers: row.get("random_trailers")?,
    })
}

fn shared_obfuscation_columns(values: &SharedObfuscation) -> Columns<'_> {
    let [s1, s2, s3, s4] = values.padding_sizes.map(|size| size.map(Number::get));
    let [h1, h2, h3, h4] = &values.magic_headers;
    let header_protection_key = values.header_protection_key.as_ref();
    Columns::new()
        .set("s1", s1)
        .set("s2", s2)
        .set("s3", s3)
        .set("s4", s4)
        .set("h1", h1)
        .set("h2", h2)
        .set("h3", h3)
        .set("h4", h4)
        .set(
            "header_protection_key",
            header_protection_key.map(Secret::expose),
        )
        .set("random_trailers", values.random_trailers)
}

fn defaults_from(row: &Row) -> rusqlite::Result<ClientDefaults> {
    Ok(ClientDefaults {
        host: row.get("host")?,
        port: row.get("port")?,
        allowed_ips: list(row, "default_allowed_ips")?.unwrap_or_default(),
        dns: list(row, "default_dns")?.unwrap_or_default(),
        mtu: number(row, "default_mtu")?,
        persistent_keepalive: Number::from(row.get::<_, f64>("default_persistent_keepalive")?),
        generate_pre_shared_key: row.get("default_generate_pre_shared_key")?,
        obfuscation: PeerObfuscation {
            junk_count: number(row, "default_j_c")?,
            junk_min_size: number(row, "default_j_min")?,
            junk_max_size: number(row, "default_j_max")?,
            signature_packets: [
                row.get("default_i1")?,
                row.get("default_i2")?,
                row.get("default_i3")?,
                row.get("default_i4")?,
                row.get("default_i5")?,
            ],
            ..PeerObfuscation::default()
        },
    })
}
