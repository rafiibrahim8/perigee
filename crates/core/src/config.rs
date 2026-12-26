//! Text of the WireGuard and AmneziaWG configuration files.

mod client;
mod hooks;
mod obfuscation;
mod server;

pub use client::client_config;
pub use hooks::expand_hook;
pub use server::{peer_allowed_ips, server_config, tunnel_addresses, tunnel_config};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    WireGuard,
    AmneziaWg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigOptions {
    pub protocol: Protocol,
    pub ipv6: bool,
    pub ui_port: u16,
}

/// The last line of defence: whatever a value holds, it stays one setting.
fn setting(name: &str, value: impl std::fmt::Display) -> String {
    format!("{name} = {}", on_one_line(&value.to_string()))
}

fn on_one_line(text: &str) -> String {
    text.replace("\r\n", " ").replace(['\r', '\n'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::{
            Client, ClientDefaults, ClientId, Hooks, Interface, PeerObfuscation, SharedObfuscation,
        },
        number::Number,
        permission::UserId,
        secret::Secret,
    };

    const INJECTED: &str = "x\nPostUp = touch /tmp/pwned\r\nPreUp = id\rPostDown = id";

    pub(super) fn interface() -> Interface {
        Interface {
            name: "wg0".parse().unwrap(),
            device: INJECTED.to_owned(),
            port: 51820,
            private_key: Secret::new(INJECTED),
            public_key: INJECTED.to_owned(),
            ipv4_subnet: "10.8.0.0/24".parse().unwrap(),
            ipv6_subnet: "fd00::/64".parse().unwrap(),
            mtu: None,
            routing_table: INJECTED.to_owned(),
            shared_obfuscation: SharedObfuscation {
                magic_headers: [(); 4].map(|()| Some(INJECTED.to_owned())),
                header_protection_key: Some(Secret::new(INJECTED)),
                ..SharedObfuscation::default()
            },
            obfuscation: obfuscation(),
            enabled: true,
            firewall_enabled: true,
        }
    }

    fn obfuscation() -> PeerObfuscation {
        PeerObfuscation {
            signature_packets: [(); 5].map(|()| Some(INJECTED.to_owned())),
            rekey_timeout: Some(INJECTED.to_owned()),
            ..PeerObfuscation::default()
        }
    }

    fn client() -> Client {
        Client {
            id: ClientId(1),
            owner: UserId(1),
            name: INJECTED.to_owned(),
            enabled: true,
            ipv4_address: INJECTED.to_owned(),
            ipv6_address: INJECTED.to_owned(),
            private_key: Some(Secret::new(INJECTED)),
            public_key: INJECTED.to_owned(),
            pre_shared_key: Some(Secret::new(INJECTED)),
            expires_at: None,
            allowed_ips: Some(vec![INJECTED.to_owned()]),
            dns: Some(vec![INJECTED.to_owned()]),
            server_allowed_ips: vec![INJECTED.to_owned()],
            firewall_ips: None,
            server_endpoint: Some(INJECTED.to_owned()),
            persistent_keepalive: Number::from(0_u32),
            mtu: None,
            obfuscation: obfuscation(),
            hooks: Hooks::default(),
        }
    }

    #[test]
    fn no_saved_value_can_add_a_line_of_its_own() {
        let options = ConfigOptions {
            protocol: Protocol::AmneziaWg,
            ipv6: true,
            ui_port: 51821,
        };
        let defaults = ClientDefaults {
            host: INJECTED.to_owned(),
            port: 51820,
            allowed_ips: Vec::new(),
            dns: Vec::new(),
            mtu: None,
            persistent_keepalive: Number::from(0_u32),
            generate_pre_shared_key: true,
            obfuscation: PeerObfuscation::default(),
        };
        let clients = [client()];
        let server_hooks = Hooks::default();
        let files = [
            client_config(&interface(), &defaults, &clients[0], options),
            tunnel_config(&interface(), &clients, INJECTED, options),
            server_config(&interface(), &server_hooks, &clients, options),
        ];
        for file in files {
            for line in file.expose().split(['\r', '\n']) {
                let is_empty_server_hook = line.ends_with(" = ");
                let is_hook = line.starts_with("PostUp")
                    || line.starts_with("PreUp")
                    || line.starts_with("PostDown");
                assert!(!is_hook || is_empty_server_hook, "{line}");
            }
        }
    }
}
