use axum::http::header;
use jiff::SignedDuration;
use perigee_net::{Scope, Tunnel, TunnelError};
use serde_json::{Value, json};

use super::world::{ADMIN, Browser, OWNER, World};

fn general(password: &Value) -> Value {
    json!({
        "sessionTimeout": 3600,
        "metricsPrometheus": true,
        "metricsJson": true,
        "metricsPassword": password,
    })
}

fn bearer(browser: &mut Browser, token: &str) {
    let value = format!("Bearer {token}").parse().unwrap();
    browser.headers.insert(header::AUTHORIZATION, value);
}

#[test]
fn metrics_have_their_own_password() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let mut monitor = world.browser();
    monitor
        .get("/metrics/json")
        .assert_refused(400, "Metrics not enabled");
    let save = |admin: &mut Browser, password| {
        admin
            .post("/api/admin/general", &general(&password))
            .assert_success();
    };
    save(&mut admin, json!("a metrics password"));
    monitor
        .get("/metrics/json")
        .assert_refused(401, "Unauthorized");
    bearer(&mut monitor, "a wrong password");
    monitor
        .get("/metrics/json")
        .assert_refused(401, "Incorrect token");
    bearer(&mut monitor, "a metrics password");
    assert_eq!(
        monitor.get("/metrics/json").json()["wireguard_configured_peers"],
        2
    );
    let page = monitor.get("/metrics/prometheus").text();
    assert!(page.contains("wireguard_enabled_peers{interface=\"wg0\"} 2\n"));
    assert!(!page.contains("private key"));

    // The settings page shows the hash and sends it back unchanged.
    let hash = admin.get("/api/admin/general").json()["metricsPassword"].clone();
    assert!(hash.as_str().unwrap().starts_with("$argon2id$"));
    save(&mut admin, hash.clone());
    assert_eq!(
        admin.get("/api/admin/general").json()["metricsPassword"],
        hash
    );
    monitor.get("/metrics/json").assert_success();

    for _ in 0..5 {
        bearer(&mut monitor, "a wrong password");
        monitor.get("/metrics/json");
    }
    assert_eq!(monitor.get("/metrics/json").status, 429);
}

fn hooks(post_up: &str) -> Value {
    json!({ "preUp": "", "postUp": post_up, "preDown": "", "postDown": "" })
}

#[test]
fn hooks_can_be_locked() {
    let world = World::with(&[("LOCK_HOOKS", "true")]);
    let mut admin = world.signed_in(ADMIN);
    let before = admin.get("/api/admin/hooks").json();
    assert_eq!(before["locked"], true);
    let reply = admin.post("/api/admin/hooks", &hooks("touch /tmp/owned"));
    let reason = "Hooks are locked by the environment variable LOCK_HOOKS";
    reply.assert_refused(403, reason);
    admin.post("/api/admin/hooks", &before).assert_success();
    assert_eq!(admin.get("/api/admin/hooks").json(), before);

    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    admin
        .post("/api/admin/hooks", &hooks("echo up"))
        .assert_success();
    let (saved, _) = world.tunnel.applied().pop().unwrap();
    assert_eq!(saved.hooks.post_up, "echo up");
}

#[test]
fn a_full_network_says_what_makes_room() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let networks = |ipv4: &str| json!({ "ipv4Cidr": ipv4, "ipv6Cidr": "fd99::/64" });
    let change = "/api/admin/interface/cidr";
    let restart = "/api/admin/interface/restart";
    let new = json!({ "name": "New", "expiresAt": null });
    // With room for five devices.
    admin
        .post(change, &networks("10.99.0.0/29"))
        .assert_success();
    admin.post(restart, &json!({})).assert_success();
    for _ in 0..3 {
        admin.post("/api/client", &new).assert_success();
    }
    let refusal = |admin: &mut Browser| {
        let reply = admin.post("/api/client", &new);
        assert_eq!(reply.status, 422);
        reply.json()["message"].as_str().unwrap().to_owned()
    };
    assert!(refusal(&mut admin).ends_with("Choose a larger IPv4 subnet."));
    admin
        .post(change, &networks("10.99.0.0/24"))
        .assert_success();
    assert!(refusal(&mut admin).contains("Restart the VPN"));
    admin.post(restart, &json!({})).assert_success();
    admin.post("/api/client", &new).assert_success();
}

#[test]
fn subnets_change_at_the_next_restart() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let subnets = json!({ "ipv4Cidr": "10.99.0.0/24", "ipv6Cidr": "fd99::/64" });
    admin
        .post("/api/admin/interface/cidr", &subnets)
        .assert_success();
    let interface = admin.get("/api/admin/interface").json();
    assert_eq!(interface["restartRequired"], true);
    let client = admin.get("/api/client/1").json();
    assert_eq!(
        client["ipv4Address"], "10.8.0.2",
        "still connected as before"
    );
    let new = json!({ "name": "Meanwhile", "expiresAt": null });
    admin.post("/api/client", &new).assert_success();
    assert_eq!(admin.get("/api/client/3").json()["ipv4Address"], "10.8.0.4");

    admin
        .post("/api/admin/interface/restart", &json!({}))
        .assert_success();
    let interface = admin.get("/api/admin/interface").json();
    assert_eq!(interface["restartRequired"], false);
    assert_eq!(
        admin.get("/api/client/1").json()["ipv4Address"],
        "10.99.0.2"
    );
    let (saved, scope) = world.tunnel.applied().pop().unwrap();
    assert_eq!(scope, Scope::Restart);
    assert_eq!(saved.clients.len(), 3);

    let tiny = json!({ "ipv4Cidr": "10.99.0.0/30", "ipv6Cidr": "fd99::/64" });
    let reply = admin.post("/api/admin/interface/cidr", &tiny);
    assert_eq!(reply.status, 422);
}

#[test]
fn the_firewall_needs_its_programs() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let mut interface = admin.get("/api/admin/interface").json();
    interface["firewallEnabled"] = json!(true);
    world.tunnel.without_filtering();
    let reply = admin.post("/api/admin/interface", &interface);
    let (status, message) = reply.refusal();
    assert_eq!(status, 400);
    assert!(message.starts_with("Per-Client Firewall requires iptables and ip6tables"));
    assert_eq!(
        admin.get("/api/information").json()["firewallEnabled"],
        false
    );
}

#[test]
fn the_first_start_creates_secrets_once() {
    let world = World::new();
    let interface = || {
        world
            .panel
            .read(|tables| tables.interfaces().get())
            .unwrap()
    };
    let first = interface();
    let headers = &first.shared_obfuscation.magic_headers;
    let numbers = headers
        .iter()
        .flatten()
        .map(|header| header.parse::<u32>().unwrap());
    let mut numbers: Vec<_> = numbers.collect();
    numbers.sort_unstable();
    numbers.dedup();
    assert_eq!(numbers.len(), 4);
    assert!(numbers[0] > 4);
    assert_eq!(first.public_key.len(), 44);
    world.panel.commit_and_restart(|_| Ok(())).unwrap();
    assert_eq!(interface(), first);
}

#[test]
fn new_versions_are_found_without_making_anyone_wait() {
    let world = World::new();
    let information = || world.browser().get("/api/information").json();
    let publish = |version: &str| {
        let releases = "https://api.github.com/repos/rafiibrahim8/perigee/releases/latest";
        let release = json!({ "tag_name": version, "body": "Better waves\n\nDetails" });
        world.internet.publish(releases, release);
    };
    publish("v99.0.0");
    assert_eq!(information()["updateAvailable"], false, "not known yet");
    assert!(world.internet.questions().is_empty(), "not while they wait");
    world.panel.look_for_release();
    let found = information();
    assert_eq!(found["updateAvailable"], true);
    let release = json!({ "version": "v99.0.0", "changelog": "Better waves" });
    assert_eq!(found["latestRelease"], release);

    publish("v99.1.0");
    world.wait(SignedDuration::from_mins(59));
    world.panel.look_for_release();
    assert_eq!(world.internet.questions().len(), 1, "at most once an hour");
    world.wait(SignedDuration::from_hours(200));
    let old = information();
    assert_eq!(old["latestRelease"]["version"], "v99.0.0", "still true");
    world.panel.look_for_release();
    assert_eq!(information()["latestRelease"]["version"], "v99.1.0");
}

#[test]
fn a_restart_that_failed_is_repeated_as_a_restart() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let subnets = json!({ "ipv4Cidr": "10.99.0.0/24", "ipv6Cidr": "fd99::/64" });
    admin
        .post("/api/admin/interface/cidr", &subnets)
        .assert_success();
    world
        .tunnel
        .fail_with(Some(TunnelError::Failed("busy".to_owned())));
    let reply = admin.post("/api/admin/interface/restart", &json!({}));
    assert_eq!(reply.status, 500);
    let mut client = admin.get("/api/client/1").json();
    client["name"] = json!("Renamed");
    let reply = admin.post("/api/client/1", &client);
    assert_eq!(reply.status, 500, "saved, but the tunnel still fails");

    world.tunnel.fail_with(None);
    world.panel.maintain().unwrap();
    let (saved, scope) = world.tunnel.applied().pop().unwrap();
    assert_eq!(scope, Scope::Restart);
    assert_eq!(saved.clients[0].name, "Renamed");
    assert_eq!(saved.clients[0].ipv4_address, "10.99.0.2");
    let running = world.tunnel.running_settings().unwrap();
    assert_eq!(running.ipv4_subnet.to_string(), "10.99.0.0/24");
}

#[test]
fn a_stopped_tunnel_stays_stopped() {
    let world = World::new();
    world.edit_database("UPDATE clients_table SET expires_at = '2026-01-01' WHERE id = 1");
    let mut admin = world.signed_in(ADMIN);
    world.panel.stop().unwrap();
    assert!(world.panel.maintain().is_err());
    let reply = admin.post("/api/client/2/disable", &json!({}));
    reply.assert_refused(503, "The panel is shutting down");
    assert!(world.tunnel.running_settings().is_none());
}

#[test]
fn a_taken_route_is_explained() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let reason = "An existing route conflicts";
    for taken in [TunnelError::RouteTaken, TunnelError::DefaultRouteTaken] {
        world.tunnel.fail_with(Some(taken(reason.to_owned())));
        let reply = admin.post("/api/admin/interface/restart", &json!({}));
        reply.assert_refused(409, reason);
    }
}

#[test]
fn a_taken_interface_name_is_explained() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let taken = TunnelError::NameTaken("Interface wg0 already exists".to_owned());
    world.tunnel.fail_with(Some(taken));
    let reply = admin.post("/api/admin/interface/restart", &json!({}));
    reply.assert_refused(409, "Interface wg0 already exists");
}

#[test]
fn the_tunnel_is_looked_after_even_if_nothing_can_be_saved() {
    let world = World::new();
    world.edit_database("UPDATE clients_table SET expires_at = '2026-01-01' WHERE id = 1");
    world.change_schema(
        "CREATE TRIGGER broken BEFORE UPDATE ON clients_table
         BEGIN SELECT RAISE(ABORT, 'full'); END;",
    );
    let (inspections, count) = (world.tunnel.inspections(), world.tunnel.applied().len());
    world.tunnel.postpone(Scope::Changes);
    world.panel.maintain().unwrap_err();
    assert_eq!(world.tunnel.inspections(), inspections + 1);
    let applied = world.tunnel.applied();
    assert_eq!(applied.len(), count + 1);
    let (saved, _) = applied.last().unwrap();
    assert!(!saved.clients[0].enabled, "expired in any case");
}

#[test]
fn a_change_that_cannot_be_read_back_is_not_forgotten() {
    let world = World::new();
    world.change_schema("ALTER TABLE hooks_table RENAME TO away");
    let result = world.panel.commit_and_restart(|_| Ok(()));
    result.unwrap_err();
    assert_eq!(world.tunnel.unfinished(), Some(Scope::Restart));
    world.change_schema("ALTER TABLE away RENAME TO hooks_table");
    world.panel.maintain().unwrap();
    assert_eq!(world.tunnel.unfinished(), None);
}

#[test]
fn the_condition_of_the_tunnel_is_known() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let healthy = json!({
        "name": "wg0",
        "isRunning": true,
        "isComplete": true,
        "advice": null,
        "restartRequired": false,
        "unknownHosts": [],
    });
    assert_eq!(admin.get("/api/tunnel").json(), healthy);

    let advice = "Correct the hook";
    let failure = perigee_net::TunnelError::NeedsAttention(advice.to_owned());
    world.tunnel.fail_with(Some(failure));
    world
        .tunnel
        .set_unknown_hosts(["public key 3".to_owned()].into());
    admin.post("/api/client/1/disable", &json!({}));
    let condition = admin.get("/api/tunnel").json();
    assert_eq!(condition["isComplete"], false);
    assert_eq!(condition["advice"], advice);
    assert_eq!(condition["unknownHosts"], json!([2]));

    world.tunnel.fail_with(None);
    world.panel.maintain().unwrap();
    assert_eq!(admin.get("/api/tunnel").json()["advice"], json!(null));
}

#[test]
fn others_only_learn_whether_the_tunnel_runs() {
    let world = World::new();
    let mut owner = world.signed_in(OWNER);
    let condition = json!({ "name": "wg0", "isRunning": true });
    assert_eq!(owner.get("/api/tunnel").json(), condition);
    assert_eq!(world.browser().get("/api/tunnel").status, 401);
}
