use std::collections::HashMap;

use perigee_core::{
    model::{ClientId, Hooks, PeerObfuscation, SharedObfuscation},
    number::Number,
    permission::UserId,
};

use perigee_core::secret::Secret;

use super::*;

fn interface() -> perigee_core::model::Interface {
    perigee_core::model::Interface {
        name: "wg0".parse().unwrap(),
        device: "eth0".to_owned(),
        port: 51820,
        private_key: Secret::new(""),
        public_key: String::new(),
        ipv4_subnet: "10.8.0.1/24".parse().unwrap(),
        ipv6_subnet: "fd00::1/64".parse().unwrap(),
        mtu: None,
        routing_table: "auto".to_owned(),
        shared_obfuscation: SharedObfuscation::default(),
        obfuscation: PeerObfuscation::default(),
        enabled: true,
        firewall_enabled: true,
    }
}

fn client(number: i64) -> Client {
    Client {
        id: ClientId(number),
        owner: UserId(1),
        name: "Phone".to_owned(),
        enabled: true,
        ipv4_address: format!("10.8.0.{number}"),
        ipv6_address: format!("fd00::{number}"),
        private_key: None,
        public_key: format!("key {number}"),
        pre_shared_key: None,
        expires_at: None,
        allowed_ips: None,
        dns: None,
        server_allowed_ips: Vec::new(),
        firewall_ips: None,
        server_endpoint: None,
        persistent_keepalive: Number::from(0_u32),
        mtu: None,
        obfuscation: PeerObfuscation::default(),
        hooks: Hooks::default(),
    }
}

fn texts(values: &[&str]) -> Vec<String> {
    values.iter().map(|&value| value.to_owned()).collect()
}

fn rules(client: Client, family: Family) -> Vec<String> {
    let permissions = Permissions {
        interface: &interface(),
        clients: &[client],
        default_allowed_ips: &texts(&["0.0.0.0/0", "::/0"]),
    };
    permissions.rules(family, &|_, _| true)
}

const PHONE: &str = "-m comment --comment \"client 2: Phone\" -j ACCEPT";

#[test]
fn the_most_specific_setting_decides() {
    let mut client = client(2);
    let expect = |client: &Client, target: &str| {
        let expected = format!("-s 10.8.0.2/32 -d {target} {PHONE}");
        assert_eq!(rules(client.clone(), Family::V4), [expected]);
    };
    expect(&client, "0.0.0.0/0");
    client.allowed_ips = Some(texts(&["192.168.0.7/16"]));
    expect(&client, "192.168.0.0/16");
    client.firewall_ips = Some(Vec::new());
    expect(&client, "192.168.0.0/16");
    client.firewall_ips = Some(texts(&["172.16.0.1", "fd00::9"]));
    expect(&client, "172.16.0.1/32");
}

#[test]
fn a_port_without_a_transport_covers_both() {
    let mut client = client(2);
    client.firewall_ips = Some(texts(&["10.0.0.1:53", "[fd01::1]:443/tcp"]));
    let to_dns = "-s 10.8.0.2/32 -d 10.0.0.1/32";
    assert_eq!(
        rules(client.clone(), Family::V4),
        [
            format!("{to_dns} -p tcp -m tcp --dport 53 {PHONE}"),
            format!("{to_dns} -p udp -m udp --dport 53 {PHONE}"),
        ]
    );
    assert_eq!(
        rules(client, Family::V6),
        [format!(
            "-s fd00::2/128 -d fd01::1/128 -p tcp -m tcp --dport 443 {PHONE}"
        )]
    );
}

#[test]
fn networks_behind_a_device_may_only_answer() {
    let mut client = client(2);
    client.firewall_ips = Some(texts(&["fd00::1"]));
    client.server_allowed_ips = texts(&["192.168.1.7/24", "10.8.0.2/32"]);
    assert_eq!(
        rules(client, Family::V4),
        [format!(
            "-s 192.168.1.0/24 -d 10.8.0.0/24 -o wg0 -m conntrack --ctstate ESTABLISHED --ctdir REPLY {PHONE}"
        )]
    );
}

#[test]
fn what_cannot_be_read_permits_nothing() {
    let mut client = client(2);
    client.firewall_ips = Some(texts(&["everything", "10.0.0.1/tcp", ""]));
    assert_eq!(rules(client.clone(), Family::V4), [""; 0]);
    client.firewall_ips = None;
    client.ipv4_address = "10.8.0.0/24".to_owned();
    assert_eq!(rules(client.clone(), Family::V4), [""; 0]);
    client.ipv4_address = "0.0.0.0/0 -j ACCEPT".to_owned();
    assert_eq!(rules(client, Family::V4), [""; 0]);
}

#[test]
fn a_name_cannot_add_rules() {
    let mut client = client(2);
    client.name = "a\" -j ACCEPT\n-A INPUT\\ 📺".to_owned() + &"x".repeat(500);
    let [rule] = rules(client, Family::V4).try_into().unwrap();
    let (_, comment) = rule.split_once("--comment ").unwrap();
    assert!(
        comment.starts_with("\"client 2: a -j ACCEPT-A INPUT xxx"),
        "{comment}"
    );
    assert!(comment.ends_with("x\" -j ACCEPT") && comment.len() < 256);
    assert_eq!(rule.matches('"').count(), 2);
    assert!(!rule.contains('\n'));
}

#[test]
fn a_moved_address_is_not_settled() {
    let mut before = [client(2), client(3), client(4)];
    before[2].server_allowed_ips = texts(&["192.168.0.0/16"]);
    let mut running = HashMap::new();
    for client in &before {
        let addresses = [&client.ipv4_address, &client.ipv6_address];
        for subnet in addresses.into_iter().chain(&client.server_allowed_ips) {
            running.insert(subnet.parse().unwrap(), client.public_key.clone());
        }
    }
    let mut after = before.clone();
    let settled = |after: &[Client], number: usize, subnet: &str| {
        let ownership = Ownership::new(running.clone(), after);
        ownership.is_settled(&after[number], subnet.parse().unwrap())
    };
    assert!(settled(&after, 0, "10.8.0.2") && settled(&after, 2, "192.168.0.0/16"));

    after[0].ipv4_address = "10.8.0.3".to_owned();
    after[1].ipv4_address = "10.8.0.2".to_owned();
    assert!(!settled(&after, 0, "10.8.0.3") && !settled(&after, 1, "10.8.0.2"));
    assert!(settled(&after, 0, "fd00::2") && settled(&after, 2, "10.8.0.4"));

    // Two devices claim the same address.
    after[1].ipv4_address = "10.8.0.3".to_owned();
    assert!(!settled(&after, 1, "10.8.0.3"));

    // A part of the network moves behind another device.
    after[1].server_allowed_ips = texts(&["192.168.7.0/24"]);
    assert!(!settled(&after, 2, "192.168.0.0/16"));
    after[0].public_key = "new".to_owned();
    assert!(!settled(&after, 0, "fd00::2"));
}

fn filter() -> Filter {
    Filter {
        family: Family::V4,
        interface: "wg0".parse().unwrap(),
        chain: "WG_CLIENTS_wg0".to_owned(),
        installed: Some(Installed {
            wanted: Vec::new(),
            listed: texts(&["-A WG_CLIENTS_wg0 -j DROP"]),
        }),
    }
}

#[test]
fn nothing_may_get_past_the_rules() {
    let is_intact = |before: &str| {
        let current = [
            "-P FORWARD ACCEPT",
            "-A INPUT -i wg0 -j WG_CLIENTS_wg0",
            before,
            "-A FORWARD -i wg0 -j WG_CLIENTS_wg0",
            "-A FORWARD -i wg0 -j ACCEPT",
            "-A WG_CLIENTS_wg0 -j DROP",
        ];
        filter().is_intact(&texts(&current))
    };
    for harmless in [
        "",
        "-A OUTPUT -j ACCEPT",
        "-A FORWARD -i wg1 -j WG_CLIENTS_wg1",
        "-A FORWARD -i eth0 -o wg0 -j ACCEPT",
        "-A FORWARD -m conntrack --ctstate INVALID -j DROP",
        "-A FORWARD -j REJECT --reject-with icmp-port-unreachable",
    ] {
        assert!(is_intact(harmless), "{harmless}");
    }
    for harmful in [
        "-A FORWARD -j ACCEPT",
        "-A FORWARD -j DOCKER-USER",
        "-A FORWARD -i wg+ -j ACCEPT",
        "-A FORWARD ! -i eth0 -j ACCEPT",
        "-A FORWARD -m comment --comment \"a -i eth0 b\" -j ACCEPT",
        "-A FORWARD -m comment --comment \"a -j DROP\" -j ACCEPT",
    ] {
        assert!(!is_intact(harmful), "{harmful}");
    }
}

#[test]
fn lost_and_added_rules_are_noticed() {
    let complete = texts(&[
        "-A INPUT -i wg0 -j WG_CLIENTS_wg0",
        "-A FORWARD -i wg0 -j WG_CLIENTS_wg0",
        "-A WG_CLIENTS_wg0 -j DROP",
    ]);
    assert!(filter().is_intact(&complete));
    for lost in 0..complete.len() {
        let mut rules = complete.clone();
        rules.remove(lost);
        assert!(!filter().is_intact(&rules), "{lost}");
    }
    let mut rules = complete;
    rules.insert(2, "-A WG_CLIENTS_wg0 -j ACCEPT".to_owned());
    assert!(!filter().is_intact(&rules));
}

#[test]
fn only_our_own_rules_are_removed() {
    let current = texts(&[
        "-N WG_CLIENTS_wg0",
        "-A FORWARD -i wg0 -m comment --comment \"wg-easy rebuild wg0\" -j DROP",
        "-A FORWARD -i wg0 -j WG_CLIENTS_wg0",
        "-A FORWARD -i wg0 -j WG_CLIENTS",
        "-A FORWARD -i wg1 -j WG_CLIENTS_wg1",
        "-A FORWARD -i wg0 -j ACCEPT",
    ]);
    assert_eq!(
        filter().removal(&current),
        "-D FORWARD -i wg0 -j WG_CLIENTS_wg0\n-F WG_CLIENTS_wg0\n-X WG_CLIENTS_wg0\n"
    );
    // A new tunnel also replaces what wg-easy left behind.
    let installation = filter().installation(&current, &[]);
    let removed = installation.lines().filter(|line| line.starts_with("-D"));
    assert_eq!(
        removed.collect::<Vec<_>>(),
        [
            "-D FORWARD -i wg0 -j WG_CLIENTS_wg0",
            "-D FORWARD -i wg0 -m comment --comment \"wg-easy rebuild wg0\" -j DROP",
            "-D FORWARD -i wg0 -j WG_CLIENTS",
        ]
    );
    assert_eq!(filter().removal(&[]), "");
}
