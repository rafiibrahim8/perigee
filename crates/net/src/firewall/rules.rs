//! What each device may reach, in the language of `iptables`.

use perigee_core::{
    address::{Family, Subnet},
    firewall_target::{FirewallTarget, Transport},
    model::{Client, Interface},
};

use crate::peer_addresses::{own_address, sites};

const LONGEST_COMMENT: usize = 200;
/// Only answers, never something that a network behind a device begins.
const ANSWERS: &str = "-m conntrack --ctstate ESTABLISHED --ctdir REPLY";

/// Everything that is not permitted here is refused.
#[derive(Debug, Clone, Copy)]
pub struct Permissions<'a> {
    pub interface: &'a Interface,
    pub clients: &'a [Client],
    /// For clients without a choice of their own.
    pub default_allowed_ips: &'a [String],
}

impl Permissions<'_> {
    /// Leaves out what a device sends from addresses that are not `settled`.
    pub fn rules(self, family: Family, settled: &dyn Fn(&Client, Subnet) -> bool) -> Vec<String> {
        let rules = self.clients.iter().flat_map(|client| {
            let own = own_address(client, family).filter(|own| settled(client, *own));
            let own = own.into_iter().flat_map(|own| self.own_rules(client, own));
            let sites = sites(client, family).filter(|site| settled(client, *site));
            let sites = sites.map(|site| self.site_rule(client, site));
            own.chain(sites).collect::<Vec<_>>()
        });
        rules.collect()
    }

    fn own_rules(self, client: &Client, own: Subnet) -> Vec<String> {
        let comment = comment(client);
        let targets = self.targets(client).into_iter();
        let targets = targets.filter(|target| target.destination.family() == own.family());
        targets
            .flat_map(|target| {
                let way = format!("-s {own} -d {}", target.destination.network());
                let services = services(target).into_iter();
                services.map(move |service| format!("{way}{service}"))
            })
            .map(|rule| format!("{rule} {comment} -j ACCEPT"))
            .collect()
    }

    /// Rules of its own come before the addresses that a client may use, and
    /// those before the defaults.
    fn targets(self, client: &Client) -> Vec<FirewallTarget> {
        let own = client.firewall_ips.as_deref();
        let targets = own
            .filter(|targets| !targets.is_empty())
            .or(client.allowed_ips.as_deref())
            .unwrap_or(self.default_allowed_ips);
        let readable = targets.iter().filter_map(|target| {
            let number = client.id.0;
            let explain = |_| eprintln!("Client {number} has an unreadable firewall rule.");
            target.parse().map_err(explain).ok()
        });
        readable.collect()
    }

    fn site_rule(self, client: &Client, site: Subnet) -> String {
        let Interface {
            name,
            ipv4_subnet,
            ipv6_subnet,
            ..
        } = self.interface;
        let devices = match site.family() {
            Family::V4 => ipv4_subnet,
            Family::V6 => ipv6_subnet,
        };
        let devices = devices.network();
        let comment = comment(client);
        format!("-s {site} -d {devices} -o {name} {ANSWERS} {comment} -j ACCEPT")
    }
}

fn services(target: FirewallTarget) -> Vec<String> {
    let Some(port) = target.port else {
        return vec![String::new()];
    };
    let transports = match target.transport {
        None => vec!["tcp", "udp"],
        Some(Transport::Tcp) => vec!["tcp"],
        Some(Transport::Udp) => vec!["udp"],
    };
    let transports = transports.into_iter();
    transports
        .map(|transport| format!(" -p {transport} -m {transport} --dport {port}"))
        .collect()
}

/// Helps people to read the rules. Names are free text, so only harmless
/// characters remain.
fn comment(client: &Client) -> String {
    let is_harmless = |letter: &char| letter.is_ascii_alphanumeric() || " _.-".contains(*letter);
    let name: String = client.name.chars().filter(is_harmless).collect();
    let mut text = format!("client {}: {name}", client.id.0);
    text.truncate(LONGEST_COMMENT);
    format!("-m comment --comment \"{text}\"")
}
