use crate::{
    address::{Address, Subnet},
    interface_name::InterfaceName,
    key::ZERO_KEY,
    number::Number,
    permission::{Role, UserId},
    secret::Secret,
};

/// Values that each side of a tunnel chooses for itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PeerObfuscation {
    pub junk_count: Option<Number>,
    pub junk_min_size: Option<Number>,
    pub junk_max_size: Option<Number>,
    pub signature_packets: [Option<String>; 5],
    pub content_padding_addition: Option<String>,
    pub rekey_after_time: Option<String>,
    pub rekey_timeout: Option<String>,
    pub reject_after_time: Option<String>,
    pub keepalive_timeout: Option<String>,
    pub max_handshake_attempts: Option<String>,
    pub disable_cookies: Option<bool>,
}

/// Values that must be the same on both sides, so the server decides them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SharedObfuscation {
    pub padding_sizes: [Option<Number>; 4],
    pub magic_headers: [Option<String>; 4],
    pub header_protection_key: Option<Secret>,
    pub random_trailers: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Interface {
    pub name: InterfaceName,
    pub device: String,
    pub port: u16,
    pub private_key: Secret,
    pub public_key: String,
    pub ipv4_subnet: Subnet,
    pub ipv6_subnet: Subnet,
    pub mtu: Option<Number>,
    pub routing_table: String,
    pub shared_obfuscation: SharedObfuscation,
    pub obfuscation: PeerObfuscation,
    pub enabled: bool,
    pub firewall_enabled: bool,
}

/// Shell commands that run around a tunnel starting and stopping.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hooks {
    pub pre_up: String,
    pub post_up: String,
    pub pre_down: String,
    pub post_down: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClientId(pub i64);

#[derive(Debug, Clone, PartialEq)]
pub struct Client {
    pub id: ClientId,
    pub owner: UserId,
    pub name: String,
    pub enabled: bool,
    pub ipv4_address: String,
    pub ipv6_address: String,
    /// Absent when only the device knows its private key.
    pub private_key: Option<Secret>,
    pub public_key: String,
    pub pre_shared_key: Option<Secret>,
    pub expires_at: Option<String>,
    /// Absent settings fall back to [`ClientDefaults`].
    pub allowed_ips: Option<Vec<String>>,
    pub dns: Option<Vec<String>>,
    pub server_allowed_ips: Vec<String>,
    pub firewall_ips: Option<Vec<String>>,
    pub server_endpoint: Option<String>,
    pub persistent_keepalive: Number,
    pub mtu: Option<Number>,
    pub obfuscation: PeerObfuscation,
    pub hooks: Hooks,
}

/// What only an administrator decides about a client.
#[derive(Debug, PartialEq, Eq)]
pub struct ClientLimits<'a> {
    pub enabled: bool,
    pub expires_at: Option<&'a str>,
    /// An empty list means the same as none.
    pub firewall_ips: &'a [String],
    /// The firewall enforces these as soon as a client has no rules of its own.
    pub allowed_ips: Option<&'a [String]>,
    /// Firewall rules made outside the panel depend on these. Nothing if a
    /// saved address cannot be read.
    pub addresses: [Option<Address>; 2],
}

impl Client {
    pub fn limits(&self) -> ClientLimits<'_> {
        ClientLimits {
            enabled: self.enabled,
            expires_at: self.expires_at.as_deref(),
            firewall_ips: self.firewall_ips.as_deref().unwrap_or_default(),
            allowed_ips: self.allowed_ips.as_deref(),
            addresses: [&self.ipv4_address, &self.ipv6_address].map(|text| text.parse().ok()),
        }
    }

    /// A running peer keeps its old preshared key unless told to clear it.
    pub(crate) fn pre_shared_key_or_cleared(&self) -> &str {
        self.pre_shared_key
            .as_ref()
            .map_or(ZERO_KEY, Secret::expose)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClientDefaults {
    pub host: String,
    pub port: u16,
    pub allowed_ips: Vec<String>,
    pub dns: Vec<String>,
    pub mtu: Option<Number>,
    pub persistent_keepalive: Number,
    pub generate_pre_shared_key: bool,
    pub obfuscation: PeerObfuscation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OAuthProvider {
    Google,
    GitHub,
    Oidc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OAuthAccount {
    pub provider: OAuthProvider,
    pub subject: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub id: UserId,
    pub username: String,
    /// Absent for accounts that only sign in through OAuth.
    pub password_hash: Option<Secret>,
    pub email: Option<String>,
    pub name: String,
    pub role: Role,
    pub two_factor_key: Option<Secret>,
    pub two_factor_enabled: bool,
    pub enabled: bool,
    pub oauth: Option<OAuthAccount>,
}
