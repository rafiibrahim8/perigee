use perigee_net::{Scope, Tunnel, TunnelError};

use crate::world::{World, run};

fn ways_to(destination: &str, table: &str) -> String {
    run(
        "ip",
        &["route", "show", "table", table, "exact", destination],
    )
}

fn conflict(result: Result<(), TunnelError>) -> String {
    match result {
        Err(TunnelError::RouteTaken(reason)) => reason,
        other => panic!("expected a conflict: {other:?}"),
    }
}

#[test]
#[ignore = "changes interfaces"]
fn routes_come_and_go_with_their_client() {
    let mut world = World::started();
    let network = world.site("0/24");
    world.saved.clients[0].server_allowed_ips = vec![world.site("7/24"), "fd55::1/64".to_owned()];
    world.saved.clients[1].server_allowed_ips = vec![network.clone()];
    world.apply(Scope::Changes).unwrap();
    assert!(ways_to(&network, "main").contains(&world.name));
    let ipv6 = || run("ip", &["-6", "route", "show", "exact", "fd55::/64"]);
    assert!(ipv6().contains(&world.name));
    // The addresses of devices are already covered by the subnet.
    let own = world.saved.clients[0].ipv4_address.clone();
    assert_eq!(ways_to(&own, "main"), "");

    world.saved.clients[0].enabled = false;
    world.apply(Scope::Changes).unwrap();
    assert!(ways_to(&network, "main").contains(&world.name));
    assert_eq!(ipv6(), "");
    world.saved.clients.remove(1);
    world.apply(Scope::Changes).unwrap();
    assert_eq!(ways_to(&network, "main"), "");
}

#[test]
#[ignore = "changes interfaces"]
fn the_routing_table_can_be_chosen_or_turned_off() {
    let mut world = World::new();
    let table = (1000 + world.number).to_string();
    let network = world.site("0/24");
    world.saved.interface.routing_table = table.clone();
    let inside = world.site("0/26");
    world.saved.clients[0].server_allowed_ips = vec![network.clone(), inside.clone()];
    world.apply(Scope::Restart).unwrap();
    // Others may use this table in ways that nobody here knows.
    assert!(ways_to(&inside, &table).contains(&world.name));
    // Nothing else covers the devices in this table.
    let own = world.saved.clients[0].ipv4_address.clone();
    assert!(ways_to(&own, &table).contains(&world.name));
    assert!(ways_to(&network, &table).contains(&world.name));
    assert_eq!(ways_to(&network, "main"), "");
    world.saved.interface.routing_table = "auto".to_owned();
    world.apply(Scope::Changes).unwrap();
    assert_eq!(run("ip", &["route", "show", "table", &table]), "");
    assert!(ways_to(&network, "main").contains(&world.name));
    world.saved.interface.routing_table = "off".to_owned();
    world.apply(Scope::Changes).unwrap();
    assert_eq!(ways_to(&network, "main"), "");
}

#[test]
#[ignore = "changes interfaces"]
fn a_conflict_stays_and_does_not_affect_others() {
    let mut world = World::new();
    let other = format!("{}o", world.name);
    run("ip", &["link", "add", "dev", &other, "type", "dummy"]);
    run("ip", &["link", "set", "dev", &other, "up"]);
    let (taken, free) = (world.site("0/25"), world.site("128/25"));
    run("ip", &["route", "add", &taken, "dev", &other]);
    world.saved.clients[0].server_allowed_ips = vec![taken.clone(), free.clone()];
    let reason = conflict(world.apply(Scope::Restart));
    assert!(reason.contains(&taken), "{reason}");
    assert!(world.exists());
    assert_eq!(world.peers().len(), 3);
    assert_eq!(world.tunnel.unfinished(), Some(Scope::Changes));
    assert!(ways_to(&taken, "main").contains(&other));
    assert!(ways_to(&free, "main").contains(&world.name));

    let index = world.index();
    run("ip", &["link", "delete", "dev", &other]);
    world.apply(Scope::Changes).unwrap();
    assert_eq!(world.index(), index);
    assert_eq!(world.tunnel.unfinished(), None);
    assert!(ways_to(&taken, "main").contains(&world.name));
}

#[test]
#[ignore = "changes interfaces"]
fn routes_of_others_are_not_removed() {
    let mut world = World::started();
    let (before, replaced) = (world.site("0/25"), world.site("128/25"));
    run(
        "ip",
        &[
            "route",
            "add",
            &before,
            "dev",
            &world.name,
            "protocol",
            "242",
        ],
    );
    world.saved.clients[0].server_allowed_ips = vec![before.clone(), replaced.clone()];
    world.apply(Scope::Changes).unwrap();
    let gateway = world.saved.interface.ipv4_subnet.gateway().to_string();
    let replacement = ["dev", &world.name, "protocol", "242", "src", &gateway];
    run(
        "ip",
        &[&["route", "replace", &replaced], &replacement[..]].concat(),
    );
    world.saved.clients[0].server_allowed_ips.clear();
    world.apply(Scope::Changes).unwrap();
    assert!(ways_to(&before, "main").contains(&world.name));
    assert!(ways_to(&replaced, "main").contains(&gateway));
}

#[test]
#[ignore = "changes interfaces"]
fn a_route_that_was_once_replaced_is_not_ours_any_more() {
    let mut world = World::started();
    let network = world.site("0/24");
    world.saved.clients[0].server_allowed_ips = vec![network.clone()];
    world.apply(Scope::Changes).unwrap();
    let gateway = world.saved.interface.ipv4_subnet.gateway().to_string();
    let same = [
        "route",
        "replace",
        &network,
        "dev",
        &world.name,
        "protocol",
        "242",
    ];
    run("ip", &[&same[..], &["src", &gateway]].concat());
    world.apply(Scope::Changes).unwrap();
    run("ip", &same);
    world.saved.clients[0].server_allowed_ips.clear();
    world.apply(Scope::Changes).unwrap();
    assert!(ways_to(&network, "main").contains(&world.name));
}

#[test]
#[ignore = "changes interfaces"]
fn a_small_network_gets_its_own_route_when_the_large_one_goes() {
    let mut world = World::started();
    let (large, small) = (world.site("0/24"), world.site("0/26"));
    world.saved.clients[0].server_allowed_ips = vec![small.clone(), large.clone()];
    world.apply(Scope::Changes).unwrap();
    assert!(ways_to(&large, "main").contains(&world.name));
    assert_eq!(ways_to(&small, "main"), "");
    world.saved.clients[0].server_allowed_ips = vec![small.clone()];
    world.apply(Scope::Changes).unwrap();
    assert_eq!(ways_to(&large, "main"), "");
    assert!(ways_to(&small, "main").contains(&world.name));
}

#[test]
#[ignore = "changes interfaces"]
fn routes_exist_before_post_up_and_come_back_after_it() {
    let mut world = World::new();
    let network = world.site("0/24");
    world.saved.clients[0].server_allowed_ips = vec![network.clone()];
    // Fails if there is no route yet.
    world.saved.hooks.post_up = format!("ip route delete {network} dev %i");
    world.apply(Scope::Restart).unwrap();
    assert!(ways_to(&network, "main").contains(&world.name));
}
