//! Each of these tests runs in a network of its own, because it moves all
//! traffic there.

use perigee_net::{Scope, Tunnel, TunnelError};

use crate::{
    recovery::{WITH_DEFAULT_ROUTE, survive_every_step},
    world::{World, run},
};

const FAMILIES: [&str; 2] = ["-4", "-6"];
const PARTS: usize = 6;

/// A computer with a way to the internet, apart from the tunnel.
fn with_internet() -> World {
    run("ip", &["link", "add", "dev", "outside", "type", "dummy"]);
    run("ip", &["link", "set", "dev", "outside", "up"]);
    for family in FAMILIES {
        run(
            "ip",
            &[
                family, "route", "add", "default", "dev", "outside", "metric", "2000",
            ],
        );
    }
    World::new()
}

fn wish_for(world: &mut World, networks: &[&str]) {
    let networks = networks.iter().map(|network| (*network).to_owned());
    let client = world.saved.clients.get_mut(1).unwrap();
    client.server_allowed_ips = networks.collect();
}

fn way_to(address: &str, more: &[&str]) -> String {
    let route = run("ip", &[&["route", "get", address], more].concat());
    let mut words = route.split(' ').skip_while(|word| *word != "dev");
    words.nth(1).unwrap().to_owned()
}

fn rules(family: &str) -> String {
    run("ip", &[family, "rule", "show"])
}

/// What all traffic depends on, apart from the tunnel.
fn policy() -> Vec<String> {
    let firewall = ["iptables", "ip6tables"].map(|program| {
        let read = |table| run(program, &["-t", table, "-S"]);
        ["mangle", "raw"].map(read)
    });
    let rules = FAMILIES.map(rules);
    firewall.concat().into_iter().chain(rules).collect()
}

fn conflict(result: Result<(), TunnelError>) -> String {
    match result {
        Err(TunnelError::DefaultRouteTaken(reason)) => reason,
        other => panic!("expected a conflict: {other:?}"),
    }
}

#[test]
#[ignore = "changes interfaces"]
fn all_traffic_uses_the_tunnel_except_its_own() {
    let mut world = with_internet();
    world.record_hooks();
    world.apply(Scope::Restart).unwrap();
    let (index, before) = (world.index(), policy());
    assert_eq!(world.show("fwmark"), "off");

    wish_for(&mut world, &["0.0.0.0/0", "::/0"]);
    world.apply(Scope::Changes).unwrap();
    assert_ne!(world.index(), index);
    assert_eq!(
        world.hooks_that_ran(),
        "PreUp PostUp PreDown PostDown PreUp PostUp"
    );
    let mark = world.show("fwmark");
    for address in ["203.0.113.1", "2001:db8::1"] {
        assert_eq!(way_to(address, &[]), world.name);
        assert_eq!(way_to(address, &["mark", &mark]), "outside");
    }
    let firewall = run("iptables", &["-t", "raw", "-S"]);
    let gateway = world.saved.interface.ipv4_subnet.gateway().to_string();
    assert!(
        firewall.contains(&format!("-d {gateway}/32 ! -i {}", world.name)),
        "{firewall}"
    );

    let marks = run("iptables", &["-t", "mangle", "-S"]);
    let listener = format!("--dport {} -m addrtype", world.saved.interface.port);
    for part in [
        &listener,
        "--restore-mark",
        "--save-mark",
        &format!("--set-xmark {mark}/"),
    ] {
        assert!(marks.contains(part), "{part}: {marks}");
    }

    // Another network behind the device does not disconnect anyone.
    let index = world.index();
    wish_for(&mut world, &["0.0.0.0/0", "::/0", "192.0.2.0/24"]);
    world.apply(Scope::Changes).unwrap();
    assert_eq!(world.index(), index);

    wish_for(&mut world, &["0.0.0.0/0"]);
    world.apply(Scope::Changes).unwrap();
    assert_eq!(way_to("2001:db8::1", &[]), "outside");
    assert_eq!(way_to("203.0.113.1", &[]), world.name);

    world.saved.clients[1].enabled = false;
    world.apply(Scope::Changes).unwrap();
    assert_eq!(way_to("203.0.113.1", &[]), "outside");
    assert_eq!(policy(), before);
    assert_eq!(world.show("fwmark"), "off");
}

#[test]
#[ignore = "changes interfaces"]
fn stopping_gives_all_traffic_back() {
    let mut world = with_internet();
    let before = policy();
    wish_for(&mut world, &["0.0.0.0/0", "::/0"]);
    world.apply(Scope::Restart).unwrap();
    assert_ne!(policy(), before);
    world.tunnel.stop().unwrap();
    assert_eq!(policy(), before);
}

#[test]
#[ignore = "changes interfaces"]
fn a_chosen_table_only_gets_the_route() {
    let mut world = with_internet();
    let before = policy();
    wish_for(&mut world, &["0.0.0.0/0", "::/0"]);
    world.saved.interface.routing_table = "100".to_owned();
    // Only for some senders, so it is not in the way.
    let limited = "-6 route add default from 2001:db8:1::/64 dev outside metric 100 table 100";
    run("ip", &limited.split(' ').collect::<Vec<_>>());
    world.apply(Scope::Restart).unwrap();
    for family in FAMILIES {
        let routes = run("ip", &[family, "route", "show", "table", "100", "default"]);
        assert!(routes.contains(&world.name), "{routes}");
    }
    assert_eq!(policy(), before);
    assert_eq!(way_to("203.0.113.1", &[]), "outside");

    world.saved.interface.routing_table = "off".to_owned();
    world.apply(Scope::Changes).unwrap();
    assert_eq!(run("ip", &["route", "show", "table", "100"]), "");
    assert!(world.show("allowed-ips").contains("0.0.0.0/0"));
}

#[test]
#[ignore = "changes interfaces"]
fn a_taken_place_leaves_the_running_tunnel_alone() {
    let mut world = with_internet();
    wish_for(&mut world, &["0.0.0.0/0"]);
    world.apply(Scope::Restart).unwrap();
    let theirs = ["to", "2001:db8::17", "table", "600"];
    let rule = |action, priority| {
        run(
            "ip",
            &[&["-6", "rule", action, "priority", priority], &theirs[..]].concat(),
        )
    };
    rule("add", "32765");
    let (index, before) = (world.index(), policy());

    wish_for(&mut world, &["0.0.0.0/0", "::/0"]);
    world.saved.clients[0].enabled = false;
    let reason = conflict(world.apply(Scope::Changes));
    assert!(reason.contains("routing rule priorities"), "{reason}");
    assert_eq!((world.index(), policy()), (index, before));
    assert_eq!(world.peers().len(), 2);
    assert_eq!(world.tunnel.unfinished(), Some(Scope::Changes));

    rule("add", "32763");
    rule("delete", "32765");
    world.apply(Scope::Changes).unwrap();
    assert_eq!(way_to("2001:db8::18", &[]), world.name);
    assert_eq!(world.tunnel.unfinished(), None);
}

#[test]
#[ignore = "changes interfaces"]
fn a_default_route_of_someone_else_stays() {
    let mut world = World::started();
    run("ip", &["link", "add", "dev", "outside", "type", "dummy"]);
    run("ip", &["link", "set", "dev", "outside", "up"]);
    run("ip", &["route", "add", "default", "dev", "outside"]);
    let index = world.index();
    world.saved.interface.routing_table = "254".to_owned();
    wish_for(&mut world, &["0.0.0.0/0"]);
    let reason = conflict(world.apply(Scope::Changes));
    assert!(reason.contains("existing route conflicts"), "{reason}");
    assert_eq!(world.index(), index);

    // An explicit restart does as it is told.
    conflict(world.apply(Scope::Restart));
    assert!(!world.exists());
    assert_eq!(world.tunnel.unfinished(), Some(Scope::Restart));
    assert_eq!(way_to("203.0.113.1", &[]), "outside");
    run("ip", &["route", "delete", "default", "dev", "outside"]);
    world.apply(Scope::Restart).unwrap();
    assert_eq!(way_to("203.0.113.1", &[]), world.name);
}

#[test]
#[ignore = "changes interfaces"]
fn a_conflict_after_a_hook_does_not_repeat_the_hook() {
    let mut world = with_internet();
    world.saved.hooks.pre_up = "ip -4 rule add priority 32765 to 192.0.2.1 table 600".to_owned();
    wish_for(&mut world, &["0.0.0.0/0"]);
    let advice = world.needs_attention(Scope::Restart);
    assert!(advice.contains("after PreUp"), "{advice}");
    assert!(!world.exists());
    assert_eq!(world.tunnel.unfinished(), None);
}

#[test]
#[ignore = "changes interfaces"]
fn tables_and_marks_of_others_are_not_used() {
    let mut world = with_internet();
    run(
        "ip",
        &[
            "route",
            "add",
            "192.0.2.1",
            "dev",
            "outside",
            "table",
            "51820",
        ],
    );
    let theirs = ["to", "192.0.2.1", "table", "51821"];
    run(
        "ip",
        &[&["rule", "add", "priority", "700"], &theirs[..]].concat(),
    );
    run(
        "ip",
        &[
            "rule",
            "add",
            "priority",
            "80",
            "fwmark",
            "0x6e/0xff",
            "table",
            "600",
        ],
    );
    wish_for(&mut world, &["0.0.0.0/0"]);
    world.apply(Scope::Restart).unwrap();
    let mark = world.show("fwmark");
    let mark = u32::from_str_radix(mark.trim_start_matches("0x"), 16).unwrap();
    assert_ne!(mark & 0xff, 0x6e);
    assert!(run("ip", &["route", "show", "table", "51822"]).contains(&world.name));
    assert_eq!(way_to("203.0.113.1", &[]), world.name);
}

#[test]
#[ignore = "changes interfaces"]
fn a_mark_from_a_hook_is_kept_and_a_changed_rule_stays() {
    let mut world = with_internet();
    world.saved.hooks.pre_up = "wg set %i fwmark 600".to_owned();
    // Someone else reacts to the same mark, perhaps on purpose.
    run(
        "ip",
        &[
            "rule", "add", "priority", "80", "fwmark", "600", "table", "601",
        ],
    );
    wish_for(&mut world, &["0.0.0.0/0"]);
    world.apply(Scope::Restart).unwrap();
    assert_eq!(world.show("fwmark"), "0x258");
    let redirect = "32765:\tnot from all fwmark 0x258 lookup 600";
    assert!(rules("-4").contains(redirect), "{}", rules("-4"));
    let ours = [
        "fwmark", "600", "table", "600", "priority", "32765", "protocol", "242",
    ];
    run(
        "ip",
        &[&["-4", "rule", "delete", "not"], &ours[..]].concat(),
    );
    run("ip", &[&["-4", "rule", "add"], &ours[..]].concat());
    world.saved.interface.routing_table = "off".to_owned();
    world.apply(Scope::Changes).unwrap();
    let left = rules("-4");
    assert!(left.contains("32765:\tfrom all fwmark 0x258"), "{left}");
    assert!(!left.contains("32764:"), "{left}");
}

#[test]
#[ignore = "changes interfaces"]
fn a_failure_half_way_leaves_nothing() {
    let mut world = with_internet();
    let before = policy();
    wish_for(&mut world, &["0.0.0.0/0", "::/0"]);
    for step in [
        "ip -6 rule add priority 32765",
        "ip6tables-restore -w 5 --noflush *raw",
    ] {
        world.refuse(step);
        world.fails(Scope::Restart);
        assert!(!world.exists(), "{step}");
        assert_eq!(policy(), before, "{step}");
        world.refuse_nothing();
    }
    world.apply(Scope::Restart).unwrap();
}

#[test]
#[ignore = "changes interfaces"]
fn devices_leave_even_if_the_cleanup_fails() {
    let mut world = with_internet();
    let before = policy();
    wish_for(&mut world, &["0.0.0.0/0"]);
    world.record_hooks();
    world.apply(Scope::Restart).unwrap();
    world.hooks_that_ran();
    world.refuse("-D PREROUTING");
    world.tunnel.stop().unwrap_err();
    assert!(!world.exists());
    assert_eq!(world.hooks_that_ran(), "PreDown");
    // The next start finishes it.
    world.refuse_nothing();
    world.forget();
    world.tunnel.stop().unwrap();
    assert_eq!(policy(), before);
    assert_eq!(world.hooks_that_ran(), "PostDown");
}

#[test]
#[ignore = "changes interfaces"]
fn devices_leave_even_if_nobody_can_read_the_firewall() {
    let mut world = with_internet();
    world.saved.interface.firewall_enabled = true;
    wish_for(&mut world, &["0.0.0.0/0"]);
    world.apply(Scope::Restart).unwrap();
    let before = world.index();
    world.refuse("iptables -w 5 -t");
    world.tunnel.inspect();
    assert_eq!(world.tunnel.unfinished(), Some(Scope::Changes));
    world.fails(Scope::Changes);
    assert!(before.is_some() && !world.exists());
    world.refuse_nothing();
    world.apply(Scope::Restart).unwrap();
    assert_eq!(world.peers().len(), 3);
}

#[test]
#[ignore = "changes interfaces"]
fn without_ipv6_nothing_depends_on_it() {
    let mut world = with_internet();
    world.forget_ipv6();
    world.refuse("ip6tables");
    world.saved.interface.firewall_enabled = true;
    wish_for(&mut world, &["0.0.0.0/0", "::/0"]);
    assert!(world.tunnel.can_filter_clients());
    let before = rules("-6");
    world.apply(Scope::Restart).unwrap();
    assert!(rules("-4").contains("fwmark"));
    assert_eq!(rules("-6"), before);
    assert!(!world.show("allowed-ips").contains(':'), "IPv6 addresses");
    let own = run("ip", &["-6", "address", "show", "dev", &world.name]);
    assert!(!own.contains("fd00"), "{own}");
    world.saved.clients[0].enabled = false;
    world.apply(Scope::Changes).unwrap();
    assert_eq!(world.peers().len(), 2);
    world.forget_ipv6();
    world.tunnel.stop().unwrap();
    assert!(!world.exists());
}

#[test]
#[ignore = "changes interfaces"]
fn every_step_can_be_the_last_1() {
    survive_with_default_route(0);
}

#[test]
#[ignore = "changes interfaces"]
fn every_step_can_be_the_last_2() {
    survive_with_default_route(1);
}

#[test]
#[ignore = "changes interfaces"]
fn every_step_can_be_the_last_3() {
    survive_with_default_route(2);
}

#[test]
#[ignore = "changes interfaces"]
fn every_step_can_be_the_last_4() {
    survive_with_default_route(3);
}

#[test]
#[ignore = "changes interfaces"]
fn every_step_can_be_the_last_5() {
    survive_with_default_route(4);
}

#[test]
#[ignore = "changes interfaces"]
fn every_step_can_be_the_last_6() {
    survive_with_default_route(5);
}

fn survive_with_default_route(part: usize) {
    let before = policy();
    survive_every_step(WITH_DEFAULT_ROUTE, part, PARTS, &|moment| {
        assert_eq!(policy(), before, "{moment}");
    });
}
