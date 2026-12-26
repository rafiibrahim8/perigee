//! The original's data shapes, translated to ours.

use perigee_core::{
    model::{
        Client, ClientDefaults, ClientId, Hooks, Interface, PeerObfuscation, SharedObfuscation,
    },
    number::Number,
    permission::UserId,
    secret::Secret,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginalPeerObfuscation {
    j_c: Option<Number>,
    j_min: Option<Number>,
    j_max: Option<Number>,
    i1: Option<String>,
    i2: Option<String>,
    i3: Option<String>,
    i4: Option<String>,
    i5: Option<String>,
    content_padding_addition: Option<String>,
    rekey_after_time: Option<String>,
    rekey_timeout: Option<String>,
    reject_after_time: Option<String>,
    keepalive_timeout: Option<String>,
    max_handshake_attempts: Option<String>,
    disable_cookies: Option<bool>,
}

impl From<OriginalPeerObfuscation> for PeerObfuscation {
    fn from(original: OriginalPeerObfuscation) -> Self {
        Self {
            junk_count: original.j_c,
            junk_min_size: original.j_min,
            junk_max_size: original.j_max,
            signature_packets: [
                original.i1,
                original.i2,
                original.i3,
                original.i4,
                original.i5,
            ],
            content_padding_addition: original.content_padding_addition,
            rekey_after_time: original.rekey_after_time,
            rekey_timeout: original.rekey_timeout,
            reject_after_time: original.reject_after_time,
            keepalive_timeout: original.keepalive_timeout,
            max_handshake_attempts: original.max_handshake_attempts,
            disable_cookies: original.disable_cookies,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginalHooks {
    pre_up: String,
    post_up: String,
    pre_down: String,
    post_down: String,
}

impl From<OriginalHooks> for Hooks {
    fn from(original: OriginalHooks) -> Self {
        Self {
            pre_up: original.pre_up,
            post_up: original.post_up,
            pre_down: original.pre_down,
            post_down: original.post_down,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginalInterface {
    name: String,
    device: String,
    port: u16,
    private_key: String,
    public_key: String,
    ipv4_cidr: String,
    ipv6_cidr: String,
    mtu: Option<Number>,
    routing_table: String,
    s1: Option<Number>,
    s2: Option<Number>,
    s3: Option<Number>,
    s4: Option<Number>,
    h1: Option<String>,
    h2: Option<String>,
    h3: Option<String>,
    h4: Option<String>,
    header_protection_key: Option<String>,
    random_trailers: Option<bool>,
    enabled: bool,
    firewall_enabled: bool,
    #[serde(flatten)]
    obfuscation: OriginalPeerObfuscation,
}

impl From<OriginalInterface> for Interface {
    fn from(original: OriginalInterface) -> Self {
        Self {
            name: original.name.parse().unwrap(),
            device: original.device,
            port: original.port,
            private_key: Secret::new(original.private_key),
            public_key: original.public_key,
            ipv4_subnet: original.ipv4_cidr.parse().unwrap(),
            ipv6_subnet: original.ipv6_cidr.parse().unwrap(),
            mtu: original.mtu,
            routing_table: original.routing_table,
            shared_obfuscation: SharedObfuscation {
                padding_sizes: [original.s1, original.s2, original.s3, original.s4],
                magic_headers: [original.h1, original.h2, original.h3, original.h4],
                header_protection_key: original.header_protection_key.map(Secret::new),
                random_trailers: original.random_trailers,
            },
            obfuscation: original.obfuscation.into(),
            enabled: original.enabled,
            firewall_enabled: original.firewall_enabled,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginalClient {
    id: i64,
    user_id: i64,
    name: String,
    enabled: bool,
    ipv4_address: String,
    ipv6_address: String,
    private_key: Option<String>,
    public_key: String,
    pre_shared_key: Option<String>,
    expires_at: Option<String>,
    allowed_ips: Option<Vec<String>>,
    dns: Option<Vec<String>>,
    server_allowed_ips: Vec<String>,
    firewall_ips: Option<Vec<String>>,
    server_endpoint: Option<String>,
    persistent_keepalive: Number,
    mtu: Option<Number>,
    #[serde(flatten)]
    obfuscation: OriginalPeerObfuscation,
    #[serde(flatten)]
    hooks: OriginalHooks,
}

impl From<OriginalClient> for Client {
    fn from(original: OriginalClient) -> Self {
        Self {
            id: ClientId(original.id),
            owner: UserId(original.user_id),
            name: original.name,
            enabled: original.enabled,
            ipv4_address: original.ipv4_address,
            ipv6_address: original.ipv6_address,
            private_key: original.private_key.map(Secret::new),
            public_key: original.public_key,
            pre_shared_key: original.pre_shared_key.map(Secret::new),
            expires_at: original.expires_at,
            allowed_ips: original.allowed_ips,
            dns: original.dns,
            server_allowed_ips: original.server_allowed_ips,
            firewall_ips: original.firewall_ips,
            server_endpoint: original.server_endpoint,
            persistent_keepalive: original.persistent_keepalive,
            mtu: original.mtu,
            obfuscation: original.obfuscation.into(),
            hooks: original.hooks.into(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginalDefaults {
    host: String,
    port: u16,
    default_allowed_ips: Vec<String>,
    default_dns: Vec<String>,
}

impl From<OriginalDefaults> for ClientDefaults {
    fn from(original: OriginalDefaults) -> Self {
        Self {
            host: original.host,
            port: original.port,
            allowed_ips: original.default_allowed_ips,
            dns: original.default_dns,
            mtu: None,
            persistent_keepalive: Number::from(0_u32),
            generate_pre_shared_key: true,
            obfuscation: PeerObfuscation::default(),
        }
    }
}
