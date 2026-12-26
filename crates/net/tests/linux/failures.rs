use std::{
    fs,
    thread::{scope, sleep},
    time::{Duration, Instant},
};

use perigee_core::{number::Number, secret::Secret};
use perigee_net::{Scope, Tunnel, TunnelError};

use crate::world::{World, key, run, without};

#[test]
#[ignore = "changes interfaces"]
fn a_failing_start_hook_keeps_the_tunnel_down_until_someone_restarts_it() {
    for (failing, ran) in [("PreUp", "PreUp"), ("PostUp", "PreUp PostUp")] {
        let mut world = World::new();
        world.record_hooks();
        let working = world.saved.hooks.clone();
        match failing {
            "PreUp" => world.saved.hooks.pre_up += "; false",
            _ => world.saved.hooks.post_up += "; false",
        }
        let advice = world.needs_attention(Scope::Restart);
        assert!(advice.starts_with(failing), "{advice}");
        assert_eq!(world.hooks_that_ran(), ran);
        assert!(!world.exists());
        assert_eq!(world.tunnel.unfinished(), None);
        assert_eq!(world.tunnel.running_settings(), None);

        world.saved.hooks = working;
        assert_eq!(world.needs_attention(Scope::Changes), advice);
        assert_eq!(world.hooks_that_ran(), "");
        world.apply(Scope::Restart).unwrap();
        assert_eq!(world.hooks_that_ran(), "PreUp PostUp");
        assert_eq!(world.peers().len(), 3);
        world.apply(Scope::Changes).unwrap();
        assert!(world.exists());
    }
}

#[test]
#[ignore = "changes interfaces"]
fn a_hook_ends_at_its_first_error() {
    let mut world = World::new();
    world.record_hooks();
    world.saved.hooks.pre_up = format!("false; {}", world.saved.hooks.pre_up);
    world.needs_attention(Scope::Restart);
    assert_eq!(world.hooks_that_ran(), "");
    world.saved.hooks.pre_up = "false | true".to_owned();
    world.needs_attention(Scope::Restart);
}

#[test]
#[ignore = "changes interfaces"]
fn a_malformed_key_is_not_repeated_in_the_error() {
    for malformed in ["a secret", "secret#more", "secret\t", "x = secret"] {
        let mut world = World::new();
        world.saved.interface.private_key = Secret::new(malformed);
        let reason = world.fails(Scope::Restart);
        assert!(reason.contains("(hidden)"), "{reason}");
        assert!(!reason.contains("secret"), "{reason}");
    }
}

#[test]
#[ignore = "changes interfaces"]
fn access_ends_before_the_hooks_of_a_restart() {
    let mut world = World::new();
    let seen = world.path("seen");
    world.saved.hooks.pre_down = format!("wg show %i peers > {}", seen.display());
    world.apply(Scope::Restart).unwrap();
    world.saved.clients[0].enabled = false;
    world.apply(Scope::Restart).unwrap();
    let seen = fs::read_to_string(seen).unwrap();
    assert!(!seen.contains(&key(1)) && seen.contains(&key(2)), "{seen}");
}

#[test]
#[ignore = "changes interfaces"]
fn a_failing_stop_hook_does_not_keep_the_tunnel_up() {
    for failing in ["PreDown", "PostDown"] {
        let mut world = World::new();
        world.record_hooks();
        let working = world.saved.hooks.clone();
        match failing {
            "PreDown" => world.saved.hooks.pre_down += "; false",
            _ => world.saved.hooks.post_down += "; false",
        }
        world.apply(Scope::Restart).unwrap();
        world.hooks_that_ran();
        world.saved.hooks = working;
        let advice = world.needs_attention(Scope::Restart);
        assert!(advice.starts_with(failing), "{advice}");
        assert!(!world.exists());
        assert_eq!(world.hooks_that_ran(), "PreDown PostDown");
        world.apply(Scope::Restart).unwrap();
        assert_eq!(world.hooks_that_ran(), "PreUp PostUp");
    }
}

#[test]
#[ignore = "changes interfaces"]
fn the_interface_of_someone_else_is_left_alone() {
    let world = World::new();
    run(
        "ip",
        &["link", "add", "dev", &world.name, "type", "wireguard"],
    );
    let index = world.index();
    let taken = world.apply(Scope::Restart);
    assert!(matches!(taken, Err(TunnelError::NameTaken(_))), "{taken:?}");
    assert_eq!(world.tunnel.unfinished(), Some(Scope::Restart));
    world.tunnel.stop().unwrap();
    assert_eq!(world.index(), index);
    assert!(!world.path(&format!("{}.conf", world.name)).exists());
    run("ip", &["link", "delete", "dev", &world.name]);
    world.apply(Scope::Restart).unwrap();
}

#[test]
#[ignore = "changes interfaces"]
fn a_replaced_interface_is_not_mistaken_for_ours() {
    let mut world = World::new();
    world.record_hooks();
    world.apply(Scope::Restart).unwrap();
    world.hooks_that_ran();
    run("ip", &["link", "delete", "dev", &world.name]);
    run(
        "ip",
        &["link", "add", "dev", &world.name, "type", "wireguard"],
    );
    let index = world.index();
    world.fails(Scope::Changes);
    assert_eq!(world.tunnel.unfinished(), Some(Scope::Restart));
    world.apply(Scope::Restart).unwrap_err();
    world.tunnel.stop().unwrap();
    assert_eq!(world.index(), index);
    assert_eq!(world.hooks_that_ran(), "");
    run("ip", &["link", "delete", "dev", &world.name]);
}

#[test]
#[ignore = "changes interfaces"]
fn a_removed_interface_comes_back() {
    let mut world = World::new();
    world.record_hooks();
    world.apply(Scope::Restart).unwrap();
    world.hooks_that_ran();
    assert_eq!(world.tunnel.unfinished(), None);
    run("ip", &["link", "delete", "dev", &world.name]);
    assert_eq!(world.tunnel.unfinished(), Some(Scope::Restart));
    assert!(world.peers().is_empty());
    world.apply(Scope::Restart).unwrap();
    assert_eq!(world.hooks_that_ran(), "PostDown PreUp PostUp");
    assert_eq!(world.peers().len(), 3);
}

#[test]
#[ignore = "changes interfaces"]
fn a_renamed_interface_does_not_escape() {
    let world = World::started();
    let renamed = format!("{}x", world.name);
    let index = world.index();
    run("ip", &["link", "set", "dev", &world.name, "name", &renamed]);
    assert_eq!(world.tunnel.unfinished(), Some(Scope::Restart));
    world.apply(Scope::Restart).unwrap();
    assert!(!run("ip", &["-brief", "link"]).contains(&renamed));
    assert_ne!(world.index(), index);
}

#[test]
#[ignore = "changes interfaces"]
fn a_hook_cannot_swap_the_interface() {
    let swap = "ip link set dev %i name %ix; ip link add dev %i type wireguard";
    for hook in ["PreUp", "PostUp"] {
        let mut world = World::new();
        match hook {
            "PreUp" => world.saved.hooks.pre_up = swap.to_owned(),
            _ => world.saved.hooks.post_up = swap.to_owned(),
        }
        let advice = world.needs_attention(Scope::Restart);
        assert!(advice.starts_with(hook), "{advice}");
        let interfaces = run("ip", &["-brief", "link"]);
        assert!(!interfaces.contains(&format!("{}x", world.name)));
        run("ip", &["link", "delete", "dev", &world.name]);
    }
}

#[test]
#[ignore = "changes interfaces"]
fn devices_are_found_by_their_host_names() {
    let mut world = World::new();
    world.saved.clients[1].server_endpoint = Some("unknown.invalid:51820".to_owned());
    world.saved.clients[2].server_endpoint = Some("localhost:9".to_owned());
    world.apply(Scope::Restart).unwrap();
    assert_eq!(world.tunnel.unfinished(), None);
    let endpoints = || world.show("endpoints");
    assert!(!endpoints().contains(":9"));
    world.tunnel.look_up_endpoints().unwrap();
    assert!(endpoints().contains(":9"));

    // The device moves on, and its old address must not come back.
    run(
        "wg",
        &[
            "set",
            &world.name,
            "peer",
            &key(3),
            "endpoint",
            "127.0.0.1:77",
        ],
    );
    world.tunnel.look_up_endpoints().unwrap();
    assert!(endpoints().contains(":77"));
    world.saved.clients[2].server_endpoint = Some("localhost:8".to_owned());
    world.apply(Scope::Changes).unwrap();
    world.tunnel.look_up_endpoints().unwrap();
    assert!(world.show("endpoints").contains(":8"));
}

#[test]
#[ignore = "changes interfaces"]
fn a_slow_lookup_holds_up_nobody() {
    let mut world = World::new();
    world.saved.clients[1].server_endpoint = Some("slow.example.test:51820".to_owned());
    world.slow_down("endpoint slow.example.test");
    world.apply(Scope::Restart).unwrap();
    let started = Instant::now();
    scope(|scope| {
        let lookup = scope.spawn(|| world.tunnel.look_up_endpoints());
        sleep(Duration::from_millis(300));
        let mut saved = world.saved.clone();
        saved.clients[0].enabled = false;
        world.tunnel.apply(&saved, Scope::Changes).unwrap();
        assert_eq!(world.peers(), [key(2), key(3)]);
        assert!(!lookup.is_finished());
        world.tunnel.hurry();
        lookup.join().unwrap().unwrap();
    });
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
#[ignore = "changes interfaces"]
fn a_lookup_does_not_bring_back_who_lost_access() {
    let mut world = World::new();
    world.saved.clients[0].server_endpoint = Some("localhost:9".to_owned());
    world.apply(Scope::Restart).unwrap();
    world.tunnel.allow_only(without(&[1]));
    world.tunnel.disconnect_others().unwrap();
    world.tunnel.look_up_endpoints().unwrap();
    assert_eq!(world.peers(), [key(2), key(3)]);
}

#[test]
#[ignore = "changes interfaces"]
fn a_malformed_endpoint_only_concerns_its_device() {
    for malformed in ["device.example.test", "192.0.2.1", "[zz]:1", "a b:1", ":"] {
        let mut world = World::new();
        world.saved.clients[0].server_endpoint = Some(malformed.to_owned());
        world.apply(Scope::Restart).unwrap();
        world.tunnel.look_up_endpoints().unwrap();
        assert_eq!(world.peers().len(), 3, "{malformed}");
        assert_eq!(world.tunnel.unknown_hosts(), [key(1)].into());
        world.saved.clients[0].server_endpoint = None;
        world.apply(Scope::Changes).unwrap();
        assert_eq!(world.tunnel.unknown_hosts(), [].into());
    }
}

#[test]
#[ignore = "changes interfaces"]
fn a_failure_after_a_start_hook_does_not_repeat_the_hook() {
    let mut world = World::new();
    world.record_hooks();
    world.refuse("ip link set dev %i up");
    let advice = world.needs_attention(Scope::Restart);
    assert!(advice.contains("refused by a test"), "{advice}");
    assert_eq!(world.hooks_that_ran(), "PreUp");
    assert_eq!(world.tunnel.unfinished(), None);

    world.saved.hooks.pre_up.clear();
    world.fails(Scope::Restart);
    assert_eq!(world.tunnel.unfinished(), Some(Scope::Restart));
    world.refuse_nothing();
    world.apply(Scope::Restart).unwrap();
}

#[test]
#[ignore = "changes interfaces"]
fn a_restart_works_even_if_the_old_tunnel_does_not_answer() {
    let mut world = World::started();
    world.saved.clients[0].enabled = false;
    let index = world.index();
    world.refuse("wg show %i dump");
    world.fails(Scope::Restart);
    assert!(!world.exists());
    world.refuse_nothing();
    world.apply(Scope::Restart).unwrap();
    assert_ne!(world.index(), index);
    assert_eq!(world.peers(), [key(2), key(3)]);
}

#[test]
#[ignore = "changes interfaces"]
fn a_tunnel_that_cannot_be_removed_still_loses_devices() {
    let mut world = World::new();
    world.saved.hooks.post_up = "false".to_owned();
    world.refuse("ip link delete dev %i");
    let advice = world.needs_attention(Scope::Restart);
    assert!(world.exists());
    assert_eq!(world.tunnel.unfinished(), Some(Scope::Changes));
    world.saved.clients[0].enabled = false;
    world.fails(Scope::Changes);
    assert_eq!(world.peers(), [key(2), key(3)]);
    world.refuse_nothing();
    assert_eq!(world.needs_attention(Scope::Changes), advice);
    assert!(!world.exists());
    assert_eq!(world.tunnel.unfinished(), None);
}

#[test]
#[ignore = "changes interfaces"]
fn a_tunnel_that_is_half_down_is_not_used_again() {
    let mut world = World::new();
    world.record_hooks();
    world.apply(Scope::Restart).unwrap();
    world.hooks_that_ran();
    world.refuse("ip link delete dev %i");
    world.fails(Scope::Restart);
    assert_eq!(world.hooks_that_ran(), "PreDown");
    assert_eq!(world.tunnel.unfinished(), Some(Scope::Restart));
    world.refuse_nothing();
    world.apply(Scope::Restart).unwrap();
    assert_eq!(world.hooks_that_ran(), "PostDown PreUp PostUp");

    world.refuse("ip link delete dev %i");
    world.saved.interface.mtu = Some(Number::from(1.5));
    world.fails(Scope::Changes);
    assert_eq!(world.tunnel.unfinished(), Some(Scope::Restart));
}

#[test]
#[ignore = "changes interfaces"]
fn impossible_or_unsafe_settings_take_the_tunnel_down() {
    let mut worlds = [(); 3].map(|()| World::started());
    worlds[0].saved.interface.mtu = Some(Number::from(1300.5));
    worlds[1].saved.interface.routing_table = "main".to_owned();
    worlds[2].saved.interface.device = "eth0; id".to_owned();
    for world in &mut worlds {
        world.needs_attention(Scope::Changes);
        assert!(!world.exists());
        assert_eq!(world.tunnel.unfinished(), Some(Scope::Restart));
        world.saved.interface.mtu = None;
        world.saved.interface.routing_table = "auto".to_owned();
        world.saved.interface.device = "eth0".to_owned();
        world.apply(Scope::Restart).unwrap();
        assert!(world.exists());
    }
}

#[test]
#[ignore = "changes interfaces"]
fn a_lookup_does_not_replace_a_newer_endpoint_for_long() {
    let mut world = World::new();
    world.saved.clients[1].server_endpoint = Some("localhost:9".to_owned());
    world.apply(Scope::Restart).unwrap();
    world.delay(&format!("set %i peer {} endpoint localhost:9", key(2)));
    scope(|scope| {
        let lookup = scope.spawn(|| world.tunnel.look_up_endpoints());
        sleep(Duration::from_millis(300));
        let mut newer = world.saved.clone();
        newer.clients[1].server_endpoint = Some("127.0.0.1:5".to_owned());
        world.tunnel.apply(&newer, Scope::Changes).unwrap();
        lookup.join().unwrap().unwrap();
        assert_eq!(world.tunnel.unfinished(), Some(Scope::Changes));
        world.tunnel.apply(&newer, Scope::Changes).unwrap();
    });
    assert!(world.show("endpoints").contains(":5"));
    assert_eq!(world.tunnel.unfinished(), None);
}

#[test]
#[ignore = "changes interfaces"]
fn whoever_loses_access_during_a_change_is_not_connected_again() {
    let world = World::started();
    world.delay("syncconf %i ");
    scope(|scope| {
        let change = scope.spawn(|| world.apply(Scope::Changes));
        sleep(Duration::from_millis(300));
        world.tunnel.allow_only(without(&[1]));
        world.tunnel.disconnect_others().unwrap();
        change.join().unwrap().unwrap();
    });
    assert_eq!(world.peers(), [key(2), key(3)]);
}

#[test]
#[ignore = "changes interfaces"]
fn access_ends_even_if_the_rest_of_a_change_fails() {
    let mut world = World::started();
    world.saved.clients[0].enabled = false;
    world.refuse("syncconf %i ");
    world.fails(Scope::Changes);
    assert_eq!(world.peers(), [key(2), key(3)]);
}

#[test]
#[ignore = "changes interfaces"]
fn whoever_gets_access_back_is_not_forgotten() {
    let world = World::started();
    world.tunnel.allow_only(without(&[1]));
    world.delay(&format!("set %i peer {} remove", key(1)));
    scope(|scope| {
        let ending = scope.spawn(|| world.tunnel.disconnect_others());
        sleep(Duration::from_millis(300));
        world.tunnel.allow_only(without(&[]));
        world.apply(Scope::Changes).unwrap();
        ending.join().unwrap().unwrap();
    });
    assert_eq!(world.tunnel.unfinished(), Some(Scope::Changes));
    world.apply(Scope::Changes).unwrap();
    assert_eq!(world.peers().len(), 3);
    assert_eq!(world.tunnel.unfinished(), None);
}
