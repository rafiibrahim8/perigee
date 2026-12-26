use std::{
    fs,
    os::unix::fs::PermissionsExt,
    thread::{scope, sleep},
    time::{Duration, Instant},
};

use perigee_core::{model::Hooks, number::Number};
use perigee_net::{Scope, Tunnel};

use crate::world::{World, key, run, without};

#[test]
#[ignore = "changes interfaces"]
fn the_tunnel_starts_as_saved() {
    let world = World::started();
    let interface = &world.saved.interface;
    assert_eq!(world.show("listen-port"), interface.port.to_string());
    assert_eq!(world.peers(), [key(1), key(2), key(3)]);
    let addresses = run("ip", &["-brief", "address", "show", "dev", &world.name]);
    for subnet in [interface.ipv4_subnet, interface.ipv6_subnet] {
        let address = format!("{}/{}", subnet.gateway(), subnet.prefix());
        assert!(addresses.contains(&address), "{addresses}");
    }
    let shared = world.show("preshared-keys");
    assert!(shared.contains(&key(11)), "{shared}");
    let config = world.path(&format!("{}.conf", world.name));
    let mode = fs::metadata(&config).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert!(fs::read_to_string(config).unwrap().contains(&key(1)));
}

#[test]
#[ignore = "changes interfaces"]
fn a_disabled_client_leaves_and_the_others_stay() {
    let mut world = World::started();
    // A new tunnel would forget where the others are.
    run(
        "wg",
        &[
            "set",
            &world.name,
            "peer",
            &key(3),
            "endpoint",
            "127.0.0.1:9",
        ],
    );
    let index = world.index();
    world.saved.clients[1].enabled = false;
    world.apply(Scope::Changes).unwrap();
    assert_eq!(world.peers(), [key(1), key(3)]);
    assert!(world.show("endpoints").contains("127.0.0.1:9"));
    assert_eq!(world.index(), index);
    world.saved.clients[1].enabled = true;
    world.saved.clients.remove(0);
    world.apply(Scope::Changes).unwrap();
    assert_eq!(world.peers(), [key(2), key(3)]);
}

#[test]
#[ignore = "changes interfaces"]
fn a_removed_preshared_key_is_really_gone() {
    let mut world = World::started();
    world.saved.clients[0].pre_shared_key = None;
    world.apply(Scope::Changes).unwrap();
    assert!(!world.show("preshared-keys").contains(&key(11)));
}

#[test]
#[ignore = "changes interfaces"]
fn some_settings_wait_for_a_restart() {
    let mut world = World::started();
    let old = world.tunnel.running_settings();
    let port = world.show("listen-port");
    world.saved.interface.port += 1000;
    world.saved.interface.ipv4_subnet = "10.200.0.0/24".parse().unwrap();
    world.saved.clients.pop();
    world.apply(Scope::Changes).unwrap();
    assert_eq!(world.peers().len(), 2);
    assert_eq!(world.show("listen-port"), port);
    assert_eq!(world.tunnel.running_settings(), old);
    world.apply(Scope::Restart).unwrap();
    assert_eq!(
        world.show("listen-port"),
        world.saved.interface.port.to_string()
    );
    assert_ne!(world.tunnel.running_settings(), old);
    let addresses = run("ip", &["address", "show", "dev", &world.name]);
    assert!(addresses.contains("10.200.0.1/24"), "{addresses}");
}

#[test]
#[ignore = "changes interfaces"]
fn the_packet_size_follows_its_setting_at_once() {
    let mut world = World::started();
    assert_eq!(world.mtu(), "1420");
    world.saved.interface.mtu = Some(Number::from(1300_u32));
    world.apply(Scope::Changes).unwrap();
    assert_eq!(world.mtu(), "1300");
    world.saved.interface.mtu = Some(Number::from(1100_u32));
    world.apply(Scope::Changes).unwrap();
    assert_eq!(world.mtu(), "1280", "IPv6 needs this");
    world.saved.interface.mtu = None;
    world.apply(Scope::Changes).unwrap();
    assert_eq!(world.mtu(), "1420");
}

#[test]
#[ignore = "changes interfaces"]
fn hooks_run_in_order_and_as_they_were_at_the_start() {
    let mut world = World::new();
    world.record_hooks();
    world.apply(Scope::Restart).unwrap();
    assert_eq!(world.hooks_that_ran(), "PreUp PostUp");
    let old = world.saved.hooks.clone();
    world.saved.hooks = Hooks {
        pre_down: old.post_up.replace("PostUp", "new"),
        ..Hooks::default()
    };
    world.apply(Scope::Changes).unwrap();
    assert_eq!(world.hooks_that_ran(), "");
    world.apply(Scope::Restart).unwrap();
    assert_eq!(world.hooks_that_ran(), "PreDown PostDown");
    world.tunnel.stop().unwrap();
    assert_eq!(world.hooks_that_ran(), "new");
    assert!(!world.exists());
    world.tunnel.stop().unwrap();
    assert_eq!(world.hooks_that_ran(), "");
}

#[test]
#[ignore = "changes interfaces"]
fn hooks_know_their_tunnel() {
    let mut world = World::new();
    let file = world.path("known");
    let file = file.display();
    world.saved.hooks.pre_up = format!(
        "[[ x == @(x|y) ]]; cmd echo %i $INTERFACE $TABLE {{{{port}}}} > {file}\r\ncat $CONFIG_FILE >> {file}"
    );
    world.saved.hooks.post_down = format!("echo $DISABLE_IPV6 >> {file}");
    world.apply(Scope::Restart).unwrap();
    let known = fs::read_to_string(world.path("known")).unwrap();
    let port = world.saved.interface.port;
    let expected = format!("{0} {0} auto {port}\n", world.name);
    assert!(known.starts_with(&expected), "{known}");
    assert!(known.contains("[Interface]"));
    world.tunnel.stop().unwrap();
    let known = fs::read_to_string(world.path("known")).unwrap();
    assert!(known.ends_with("\nfalse\n"), "{known}");
}

#[test]
#[ignore = "changes interfaces"]
fn nobody_who_looks_waits_for_a_hook() {
    let mut world = World::new();
    world.saved.hooks.post_up = "sleep 2".to_owned();
    scope(|scope| {
        let start = scope.spawn(|| world.apply(Scope::Restart));
        sleep(Duration::from_millis(500));
        let asked = Instant::now();
        assert!(world.exists());
        assert_eq!(world.peers().len(), 3);
        assert_eq!(world.tunnel.unfinished(), Some(Scope::Restart));
        assert_eq!(world.tunnel.running_settings(), None);
        assert!(asked.elapsed() < Duration::from_millis(500));
        start.join().unwrap().unwrap();
    });
    assert_eq!(world.tunnel.unfinished(), None);
}

#[test]
#[ignore = "changes interfaces"]
fn access_ends_without_waiting_for_a_hook() {
    for slow in ["PreUp", "PostUp"] {
        let mut world = World::new();
        match slow {
            "PreUp" => world.saved.hooks.pre_up = "sleep 1".to_owned(),
            _ => world.saved.hooks.post_up = "sleep 1".to_owned(),
        }
        scope(|scope| {
            let start = scope.spawn(|| world.apply(Scope::Restart));
            sleep(Duration::from_millis(500));
            world.tunnel.allow_only(without(&[1]));
            world.tunnel.disconnect_others().unwrap();
            assert!(!world.peers().contains(&key(1)), "{slow}");
            start.join().unwrap().unwrap();
        });
        assert_eq!(world.peers(), [key(2), key(3)], "{slow}");
    }
}

#[test]
#[ignore = "changes interfaces"]
fn stopping_does_not_wait_for_a_start_hook() {
    let mut world = World::new();
    world.saved.hooks.post_up = "sleep 60".to_owned();
    let started = Instant::now();
    scope(|scope| {
        let start = scope.spawn(|| world.apply(Scope::Restart));
        sleep(Duration::from_millis(300));
        world.tunnel.hurry();
        start.join().unwrap().unwrap_err();
    });
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(!world.exists());
}

#[test]
#[ignore = "changes interfaces"]
fn no_start_hook_begins_while_the_panel_stops() {
    let mut world = World::new();
    world.record_hooks();
    world.saved.hooks.post_down += "; sleep 1";
    world.apply(Scope::Restart).unwrap();
    world.hooks_that_ran();
    scope(|scope| {
        let restart = scope.spawn(|| world.apply(Scope::Restart));
        sleep(Duration::from_millis(500));
        world.tunnel.hurry();
        restart.join().unwrap().unwrap_err();
    });
    world.tunnel.stop().unwrap();
    assert_eq!(world.hooks_that_ran(), "PreDown PostDown");
    // So nobody has to look at anything before the next start.
    world.forget();
    world.apply(Scope::Restart).unwrap();
    assert_eq!(world.hooks_that_ran(), "PreUp PostUp");
}
