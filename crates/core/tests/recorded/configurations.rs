use perigee_core::{
    config::{ConfigOptions, Protocol, client_config, server_config, tunnel_config},
    model::{Client, ClientDefaults, Hooks, Interface},
};
use serde::Deserialize;

use crate::{
    original::{OriginalClient, OriginalDefaults, OriginalHooks, OriginalInterface},
    recording,
};

const FIREWALL_MARK: &str = "0xca6c";

#[derive(Deserialize)]
struct ConfigurationCase {
    input: Input,
    server: String,
    tunnel: String,
    clients: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Input {
    interface: OriginalInterface,
    hooks: OriginalHooks,
    defaults: OriginalDefaults,
    clients: Vec<OriginalClient>,
    amnezia: bool,
    ipv6: bool,
    ui_port: u16,
}

#[test]
fn configuration_files_match_byte_for_byte() {
    for (index, case) in recording::<Vec<ConfigurationCase>>("configurations")
        .into_iter()
        .enumerate()
    {
        let options = ConfigOptions {
            protocol: if case.input.amnezia {
                Protocol::AmneziaWg
            } else {
                Protocol::WireGuard
            },
            ipv6: case.input.ipv6,
            ui_port: case.input.ui_port,
        };
        let interface = Interface::from(case.input.interface);
        let hooks = Hooks::from(case.input.hooks);
        let defaults = ClientDefaults::from(case.input.defaults);
        let clients: Vec<_> = case.input.clients.into_iter().map(Client::from).collect();

        let server = server_config(&interface, &hooks, &clients, options);
        assert_eq!(server.expose(), case.server, "server file {index}");

        let tunnel = tunnel_config(&interface, &clients, FIREWALL_MARK, options);
        assert_eq!(tunnel.expose(), case.tunnel, "tunnel settings {index}");

        for (client, expected) in clients.iter().zip(case.clients) {
            let file = client_config(&interface, &defaults, client, options);
            assert_eq!(file.expose(), expected, "client file {index}");
        }
    }
}
