use super::{ConfigOptions, Protocol, obfuscation::obfuscation_lines, setting};
use crate::{
    endpoint::format_endpoint,
    model::{Client, ClientDefaults, Hooks, Interface},
    secret::Secret,
};

const PRIVATE_KEY_PLACEHOLDER: &str = "\
# Configuration template: on the device, uncomment the next line and enter its private key.
# PrivateKey = <device private key>";

/// The file for the client's own device. Without a private key it is a
/// template that the device completes.
pub fn client_config(
    interface: &Interface,
    defaults: &ClientDefaults,
    client: &Client,
    options: ConfigOptions,
) -> Secret {
    let interface_section = interface_section(interface, defaults, client, options);
    let peer_section = peer_section(interface, defaults, client);
    Secret::new(format!("{interface_section}\n\n{peer_section}"))
}

fn interface_section(
    interface: &Interface,
    defaults: &ClientDefaults,
    client: &Client,
    options: ConfigOptions,
) -> String {
    let private_key = client.private_key.as_ref();
    let private_key_line = private_key.map_or_else(
        || PRIVATE_KEY_PLACEHOLDER.to_owned(),
        |key| setting("PrivateKey", key.expose()),
    );
    let mut lines = vec![
        "[Interface]".to_owned(),
        private_key_line,
        setting("Address", addresses(client, options.ipv6)),
    ];
    lines.extend(client.mtu.map(|mtu| setting("MTU", mtu)));
    lines.extend(dns_line(client.dns.as_ref().unwrap_or(&defaults.dns)));
    lines.extend(hook_lines(&client.hooks));
    if options.protocol == Protocol::AmneziaWg {
        lines.extend(obfuscation_lines(
            &interface.shared_obfuscation,
            &client.obfuscation,
        ));
    }
    lines.join("\n")
}

fn peer_section(interface: &Interface, defaults: &ClientDefaults, client: &Client) -> String {
    let allowed_ips = client.allowed_ips.as_ref().unwrap_or(&defaults.allowed_ips);
    let mut lines = vec![
        "[Peer]".to_owned(),
        setting("PublicKey", &interface.public_key),
    ];
    let pre_shared_key = client.pre_shared_key.as_ref();
    lines.extend(pre_shared_key.map(|key| setting("PresharedKey", key.expose())));
    lines.extend([
        setting("AllowedIPs", allowed_ips.join(", ")),
        setting("PersistentKeepalive", client.persistent_keepalive),
        setting("Endpoint", format_endpoint(&defaults.host, defaults.port)),
    ]);
    lines.join("\n")
}

fn addresses(client: &Client, ipv6: bool) -> String {
    let ipv4 = format!("{}/32", client.ipv4_address);
    if ipv6 {
        format!("{ipv4}, {}/128", client.ipv6_address)
    } else {
        ipv4
    }
}

fn dns_line(servers: &[String]) -> Option<String> {
    (!servers.is_empty()).then(|| setting("DNS", servers.join(", ")))
}

fn hook_lines(hooks: &Hooks) -> impl Iterator<Item = String> {
    [
        ("PreUp", &hooks.pre_up),
        ("PostUp", &hooks.post_up),
        ("PreDown", &hooks.pre_down),
        ("PostDown", &hooks.post_down),
    ]
    .into_iter()
    .filter(|(_, command)| !command.is_empty())
    .map(|(name, command)| setting(name, command))
}
