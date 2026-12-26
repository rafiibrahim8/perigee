//! A device that connects. It needs a network of its own, which only
//! `tests/network/machine` can give it.

use std::{fs, process::Command, thread::sleep, time::Duration};

use perigee_core::{
    config::client_config,
    model::{ClientDefaults, PeerObfuscation},
    number::Number,
    secret::Secret,
};
use perigee_net::{Scope, Tunnel};

use crate::world::{World, kind, options, run};

const DEVICE: &str = "device";
const SERVER_ADDRESS: &str = "192.0.2.1";
/// Settings of `wg-quick`, which `wg` does not know.
const NOT_FOR_WG: [&str; 4] = ["Address", "DNS", "MTU", "Table"];

fn new_keys() -> (Secret, String) {
    let private = run("wg", &["genkey"]);
    let public = run("bash", &["-c", &format!("wg pubkey <<<'{private}'")]);
    (Secret::new(private), public)
}

/// Runs a program on the device.
fn on_device(command: &[&str]) -> String {
    run("ip", &[&["netns", "exec", DEVICE], command].concat())
}

fn connect_device() {
    run("ip", &["netns", "add", DEVICE]);
    let cable = "link add dev cable type veth peer name eth0 netns device";
    run("ip", &cable.split(' ').collect::<Vec<_>>());
    run(
        "ip",
        &[
            "address",
            "add",
            &format!("{SERVER_ADDRESS}/24"),
            "dev",
            "cable",
        ],
    );
    run("ip", &["link", "set", "dev", "cable", "up"]);
    on_device(&["ip", "address", "add", "192.0.2.2/24", "dev", "eth0"]);
    on_device(&["ip", "link", "set", "dev", "eth0", "up"]);
}

/// Also returns the address that the device tries to reach.
fn world_with_device() -> (World, String) {
    let mut world = World::new();
    let gateway = world.saved.interface.ipv4_subnet.gateway().to_string();
    let (server_private, server_public) = new_keys();
    let (device_private, device_public) = new_keys();
    world.saved.interface.private_key = server_private;
    world.saved.interface.public_key = server_public;
    let device = world.saved.clients.first_mut().unwrap();
    device.private_key = Some(device_private);
    device.public_key = device_public;
    connect_device();
    world.apply(Scope::Restart).unwrap();
    (world, gateway)
}

fn configure_device(world: &World) {
    let defaults = ClientDefaults {
        dns: Vec::new(),
        allowed_ips: vec!["0.0.0.0/0".to_owned()],
        host: SERVER_ADDRESS.to_owned(),
        port: world.saved.interface.port,
        mtu: None,
        persistent_keepalive: Number::from(0_u32),
        generate_pre_shared_key: false,
        obfuscation: PeerObfuscation::default(),
    };
    let client = world.saved.clients.first().unwrap();
    let config = client_config(&world.saved.interface, &defaults, client, options());
    let is_known = |line: &&str| !NOT_FOR_WG.iter().any(|name| line.starts_with(name));
    let lines: Vec<_> = config.expose().lines().filter(is_known).collect();
    let file = world.path("device.conf");
    fs::write(&file, lines.join("\n") + "\n").unwrap();
    let _ = Command::new("ip")
        .args(["-n", DEVICE, "link", "delete", "dev", "vpn"])
        .output();
    on_device(&["ip", "link", "add", "dev", "vpn", "type", kind()]);
    on_device(&["wg", "setconf", "vpn", file.to_str().unwrap()]);
    let address = format!("{}/32", client.ipv4_address);
    on_device(&["ip", "address", "add", &address, "dev", "vpn"]);
    on_device(&["ip", "link", "set", "dev", "vpn", "up"]);
    let subnet = world.saved.interface.ipv4_subnet.network();
    on_device(&["ip", "route", "add", &subnet.to_string(), "dev", "vpn"]);
}

fn reaches(address: &str) -> bool {
    let ping = [
        "netns", "exec", DEVICE, "ping", "-c", "1", "-W", "1", address,
    ];
    let answer = Command::new("ip").args(ping).output().unwrap();
    answer.status.success()
}

/// `WireGuard` needs up to 15 seconds to notice that it has to connect again.
fn will_reach(address: &str) -> bool {
    (0..30).any(|_| {
        sleep(Duration::from_millis(200));
        reaches(address)
    })
}

#[test]
#[ignore = "changes interfaces"]
fn a_device_gets_exactly_what_it_may_have() {
    let (mut world, gateway) = world_with_device();
    configure_device(&world);
    assert!(will_reach(&gateway));

    world.saved.interface.firewall_enabled = true;
    let restrict = |world: &mut World, rules: &[&str]| {
        let device = world.saved.clients.first_mut().unwrap();
        device.firewall_ips = Some(rules.iter().map(|&rule| rule.to_owned()).collect());
        world.apply(Scope::Changes).unwrap();
    };
    restrict(&mut world, &["198.51.100.1"]);
    assert!(!reaches(&gateway));
    restrict(&mut world, &[&gateway]);
    assert!(will_reach(&gateway));

    world.saved.clients.first_mut().unwrap().enabled = false;
    world.apply(Scope::Changes).unwrap();
    assert!(!reaches(&gateway));
    world.saved.clients.first_mut().unwrap().enabled = true;
    world.apply(Scope::Changes).unwrap();
    assert!(will_reach(&gateway));
    world.tunnel.stop().unwrap();
}

/// Otherwise the other test would also pass without any obfuscation.
#[test]
#[ignore = "changes interfaces"]
fn both_sides_need_the_same_obfuscation() {
    if kind() != "amneziawg" {
        return;
    }
    let (mut world, gateway) = world_with_device();
    let right = world.saved.interface.shared_obfuscation.clone();
    let [first, ..] = &mut world.saved.interface.shared_obfuscation.magic_headers;
    *first = Some("987654321".to_owned());
    configure_device(&world);
    assert!((0..5).all(|_| !reaches(&gateway)));
    world.saved.interface.shared_obfuscation = right;
    configure_device(&world);
    assert!(will_reach(&gateway));
    let settings = run("wg", &["showconf", &world.name]);
    assert!(
        settings.contains("S1 = 122") && settings.contains("H1 = "),
        "{settings}"
    );
}
