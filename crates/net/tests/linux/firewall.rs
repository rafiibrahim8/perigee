use std::fs;

use perigee_net::{Scope, Tunnel};

use crate::world::{World, run, without};

const BOTH: [&str; 2] = ["iptables", "ip6tables"];

fn filtered() -> World {
    let mut world = World::new();
    world.saved.interface.firewall_enabled = true;
    world
}

/// How many rules permit something, for each address family.
fn permitted(world: &World) -> [usize; 2] {
    BOTH.map(|program| {
        let rules = world.rules(program).into_iter();
        rules.filter(|rule| rule.ends_with("-j ACCEPT")).count()
    })
}

#[test]
#[ignore = "changes interfaces"]
fn the_rules_follow_what_is_saved() {
    let mut world = World::started();
    assert!(world.tunnel.can_filter_clients());
    assert_eq!(BOTH.map(|program| world.rules(program).len()), [0, 0]);

    world.saved.interface.firewall_enabled = true;
    world.apply(Scope::Changes).unwrap();
    assert_eq!(permitted(&world), [3, 3]);
    let refuse_others = format!("-A WG_CLIENTS_{} -j DROP", world.name);
    for program in BOTH {
        assert_eq!(world.rules(program).last(), Some(&refuse_others));
    }

    world.saved.clients[0].enabled = false;
    world.saved.clients[1].firewall_ips = Some(vec!["10.1.2.3:53".to_owned()]);
    world.apply(Scope::Changes).unwrap();
    assert_eq!(permitted(&world), [3, 1]);

    world.saved.interface.firewall_enabled = false;
    world.apply(Scope::Changes).unwrap();
    assert_eq!(BOTH.map(|program| world.rules(program).len()), [0, 0]);
}

#[test]
#[ignore = "changes interfaces"]
fn who_lost_access_during_a_change_gets_no_rules() {
    let world = filtered();
    world.tunnel.allow_only(without(&[1]));
    world.apply(Scope::Restart).unwrap();
    assert_eq!(permitted(&world), [2, 2]);
}

#[test]
#[ignore = "changes interfaces"]
fn stopping_removes_only_our_rules() {
    let world = filtered();
    world.apply(Scope::Restart).unwrap();
    let foreign = [
        "FORWARD",
        "-i",
        &world.name,
        "-m",
        "comment",
        "--comment",
        "foreign",
        "-j",
        "DROP",
    ];
    run("iptables", &[&["-w", "5", "-A"], &foreign[..]].concat());
    world.tunnel.stop().unwrap();
    // `rules` also finds the foreign one, because it names the interface.
    assert_eq!(world.rules("iptables").len(), 1);
    assert_eq!(world.rules("ip6tables").len(), 0);
    run("iptables", &[&["-w", "5", "-D"], &foreign[..]].concat());
}

#[test]
#[ignore = "changes interfaces"]
fn damage_is_found_and_repaired() {
    let world = filtered();
    world.apply(Scope::Restart).unwrap();
    let chain = format!("WG_CLIENTS_{}", world.name);
    let whole = BOTH.map(|program| world.rules(program));
    let jump = ["-i", &world.name, "-j", &chain];
    for damage in [
        vec!["-D", "FORWARD", jump[0], jump[1], jump[2], jump[3]],
        vec!["-D", "INPUT", jump[0], jump[1], jump[2], jump[3]],
        vec!["-F", &chain],
        vec!["-I", &chain, "-j", "ACCEPT"],
    ] {
        for program in BOTH {
            world.tunnel.inspect();
            assert_eq!(world.tunnel.unfinished(), None);
            run(program, &[&["-w", "5"], &damage[..]].concat());
            world.tunnel.inspect();
            assert_eq!(
                world.tunnel.unfinished(),
                Some(Scope::Changes),
                "{damage:?}"
            );
            world.apply(Scope::Changes).unwrap();
            assert_eq!(BOTH.map(|program| world.rules(program)), whole);
        }
    }
}

#[test]
#[ignore = "changes interfaces"]
fn a_hook_cannot_leave_the_tunnel_open() {
    let mut world = filtered();
    let flush = "iptables -w 5 -F WG_CLIENTS_%i";
    world.saved.hooks.pre_up = flush.to_owned();
    world.saved.hooks.post_up = flush.to_owned();
    world.apply(Scope::Restart).unwrap();
    assert_eq!(permitted(&world), [3, 3]);
}

#[test]
#[ignore = "changes interfaces"]
fn post_up_runs_behind_the_rules_even_if_pre_up_removed_them() {
    let mut world = filtered();
    world.saved.hooks.pre_up = "iptables -w 5 -F WG_CLIENTS_%i".to_owned();
    world.saved.hooks.post_up = format!(
        "iptables -w 5 -S WG_CLIENTS_%i | grep -c -- '-j ACCEPT$' > {} || true",
        world.path("permitted").display()
    );
    world.apply(Scope::Restart).unwrap();
    let permitted = fs::read_to_string(world.path("permitted")).unwrap();
    assert_eq!(permitted, "3\n");
}

#[test]
#[ignore = "changes interfaces"]
fn our_rules_come_before_those_of_others() {
    let world = filtered();
    let name = &world.name;
    let change_foreign_rule = |change: &str| {
        for program in BOTH {
            let rule = ["-w", "5", change, "FORWARD", "-i", name, "-j", "ACCEPT"];
            run(program, &rule);
        }
    };
    change_foreign_rule("-A");
    world.apply(Scope::Restart).unwrap();
    let jump = format!("-A FORWARD -i {name} -j WG_CLIENTS_{name}");
    for program in BOTH {
        let rules = world.rules(program);
        let first = rules.iter().find(|rule| rule.starts_with("-A FORWARD "));
        assert_eq!(first, Some(&jump), "{program}");
    }
    change_foreign_rule("-D");
}

#[test]
#[ignore = "changes interfaces"]
fn the_rules_are_there_before_the_first_hook_and_until_the_last() {
    let mut world = filtered();
    let count = |file: &str| {
        let path = world.path(file);
        format!(
            "iptables -w 5 -S | grep -c -- '-j WG_CLIENTS_%i$' > {} || true",
            path.display()
        )
    };
    let (pre_up, pre_down) = (count("up"), count("down"));
    world.saved.hooks.pre_up = pre_up;
    world.saved.hooks.pre_down = pre_down;
    world.apply(Scope::Restart).unwrap();
    world.tunnel.stop().unwrap();
    for file in ["up", "down"] {
        assert_eq!(
            fs::read_to_string(world.path(file)).unwrap(),
            "2\n",
            "{file}"
        );
    }
}

#[test]
#[ignore = "changes interfaces"]
fn without_rules_there_is_no_tunnel() {
    let mut world = filtered();
    world.record_hooks();
    world.refuse("ip6tables-restore -w 5 --noflush *filter\n:WG_CLIENTS_%i ");
    world.fails(Scope::Restart);
    assert!(!world.exists());
    assert_eq!(world.hooks_that_ran(), "");
    assert_eq!(world.rules("iptables").len(), 0);
    assert_eq!(world.tunnel.unfinished(), Some(Scope::Restart));
    world.refuse_nothing();
    world.apply(Scope::Restart).unwrap();
    assert_eq!(permitted(&world), [3, 3]);
}

#[test]
#[ignore = "changes interfaces"]
fn a_tunnel_that_cannot_be_filtered_any_more_goes_down() {
    let world = filtered();
    world.apply(Scope::Restart).unwrap();
    run(
        "iptables",
        &["-w", "5", "-F", &format!("WG_CLIENTS_{}", world.name)],
    );
    world.refuse("iptables-restore -w 5 --noflush *filter\n:WG_CLIENTS_%i ");
    world.fails(Scope::Changes);
    assert!(!world.exists());
    world.refuse_nothing();
    world.apply(Scope::Restart).unwrap();
    assert_eq!(permitted(&world), [3, 3]);
}

#[test]
#[ignore = "changes interfaces"]
fn a_failed_change_keeps_the_old_rules_and_the_tunnel() {
    let mut world = filtered();
    world.apply(Scope::Restart).unwrap();
    let whole = world.rules("iptables");
    world.saved.clients[0].firewall_ips = Some(vec!["10.1.2.3".to_owned()]);
    world.refuse("iptables-restore -w 5 --noflush *filter\n:WG_CLIENTS_%i ");
    world.fails(Scope::Changes);
    assert!(world.exists());
    assert_eq!(world.rules("iptables"), whole);
    assert_eq!(world.tunnel.unfinished(), Some(Scope::Changes));
}

#[test]
#[ignore = "changes interfaces"]
fn a_swapped_address_does_not_bring_permissions_along() {
    let mut world = filtered();
    world.saved.clients[0].firewall_ips = Some(vec!["10.1.2.3".to_owned()]);
    world.apply(Scope::Restart).unwrap();
    let first = world.saved.clients[0].ipv4_address.clone();
    world.saved.clients[0].ipv4_address = world.saved.clients[1].ipv4_address.clone();
    world.saved.clients[1].ipv4_address = first;
    // The tunnel stays with the old owners.
    world.refuse("wg syncconf %i");
    world.fails(Scope::Changes);
    assert_eq!(permitted(&world), [1, 2]);
    world.refuse_nothing();
    world.apply(Scope::Changes).unwrap();
    assert_eq!(permitted(&world), [3, 2]);
}

#[test]
#[ignore = "changes interfaces"]
fn rules_that_could_not_be_removed_are_removed_later() {
    let mut world = filtered();
    world.record_hooks();
    world.apply(Scope::Restart).unwrap();
    world.hooks_that_ran();
    world.refuse("-X WG_CLIENTS_%i");
    assert!(world.tunnel.stop().is_err());
    assert!(!world.exists());
    assert_eq!(world.hooks_that_ran(), "PreDown");
    world.refuse_nothing();
    world.tunnel.stop().unwrap();
    assert_eq!(BOTH.map(|program| world.rules(program).len()), [0, 0]);
    assert_eq!(world.hooks_that_ran(), "PostDown");
}

#[test]
#[ignore = "changes interfaces"]
fn a_firewall_that_cannot_be_turned_on_takes_the_tunnel_down() {
    for refusing in ["iptables-restore", "ip6tables-restore"] {
        let mut world = World::started();
        let beginning = "-w 5 --noflush *filter\n:WG_CLIENTS_%i";
        world.refuse(&format!("{refusing} {beginning}"));
        world.saved.interface.firewall_enabled = true;
        world.fails(Scope::Changes);
        assert!(!world.exists(), "{refusing}");
        world.refuse_nothing();
        assert_eq!(world.tunnel.unfinished(), Some(Scope::Restart));
        world.apply(Scope::Restart).unwrap();
        assert_eq!(world.peers().len(), 3);
        assert!(!world.rules("ip6tables").is_empty());
    }
}

#[test]
#[ignore = "changes interfaces"]
fn rules_that_something_got_past_are_still_removed() {
    let world = filtered();
    world.apply(Scope::Restart).unwrap();
    let bypass = ["-I", "FORWARD", "-i", &world.name, "-j", "ACCEPT"];
    run("iptables", &[&["-w", "5"], &bypass[..]].concat());
    world.replace_interface();
    world.tunnel.stop().unwrap();
    let left = format!("-A FORWARD -i {} -j ACCEPT", world.name);
    assert_eq!(world.rules("iptables"), [left]);
    run("ip", &["link", "delete", "dev", &world.name]);
}

#[test]
#[ignore = "changes interfaces"]
fn a_firewall_that_fails_after_post_up_does_not_repeat_the_hooks() {
    let mut world = filtered();
    world.record_hooks();
    // Only the rules after PostUp need to be written again.
    world.saved.hooks.post_up += "; iptables -w 5 -F WG_CLIENTS_%i; touch /tmp/refuse/%i.armed";
    world.refuse("restore -w 5 --noflush *filter\n:WG_CLIENTS_%i");
    world.only_when_armed();
    let advice = world.needs_attention(Scope::Restart);
    assert!(advice.contains("after PostUp"), "{advice}");
    assert!(!world.exists());
    assert_eq!(world.hooks_that_ran(), "PreUp PostUp PreDown PostDown");
    assert_eq!(world.tunnel.unfinished(), None);
}

#[test]
#[ignore = "changes interfaces"]
fn a_failed_hook_is_not_repeated_while_its_rules_cannot_be_removed() {
    let mut world = filtered();
    world.record_hooks();
    world.saved.hooks.post_up += "; false";
    world.refuse("-X WG_CLIENTS_%i");
    let advice = world.needs_attention(Scope::Restart);
    world.hooks_that_ran();
    assert!(!world.exists());
    assert_eq!(world.tunnel.unfinished(), Some(Scope::Changes));
    world.fails(Scope::Changes);
    world.refuse_nothing();
    let next = world.tunnel.unfinished().unwrap();
    assert_eq!(world.needs_attention(next), advice);
    assert_eq!(world.hooks_that_ran(), "");
    assert!(world.rules("iptables").is_empty());
}

#[test]
#[ignore = "changes interfaces"]
fn the_jumps_of_an_older_wg_easy_stay_if_it_replaced_the_tunnel() {
    let world = filtered();
    world.apply(Scope::Restart).unwrap();
    world.replace_interface();
    let chain = format!("WG_CLIENTS_{}", world.name);
    run("iptables", &["-w", "5", "-N", "WG_CLIENTS"]);
    let jump = ["-I", "INPUT", "-i", &world.name, "-j", "WG_CLIENTS"];
    run("iptables", &[&["-w", "5"], &jump[..]].concat());
    world.tunnel.stop().unwrap();
    let left = world.rules("iptables");
    assert_eq!(left, [format!("-A INPUT -i {} -j WG_CLIENTS", world.name)]);
    assert!(!run("iptables", &["-S"]).contains(&chain));
    run("ip", &["link", "delete", "dev", &world.name]);
}
