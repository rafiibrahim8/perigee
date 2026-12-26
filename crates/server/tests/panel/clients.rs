use jiff::SignedDuration;
use perigee_net::{PeerStatus, Scope, TunnelError};
use serde_json::{Value, json};

use super::world::{ADMIN, Browser, OWNER, World};

const DEVICE_KEY: &str = "/ku/Ez05GDM7VLCk8BJvvrOvA1GbsXy6utK4PhvuMBE=";
const OTHER_KEY: &str = "cVG9cjYVvLZ2dqNeG32M1T6IaASIgWD7x8NBBcnyixQ=";

fn create(browser: &mut Browser, body: &Value) -> i64 {
    let reply = browser.post("/api/client", body);
    reply.assert_success();
    reply.json()["clientId"].as_i64().unwrap()
}

fn connected_keys(world: &World) -> Vec<String> {
    use perigee_net::Tunnel;
    let peers = world.tunnel.peers().unwrap().into_iter();
    peers.map(|peer| peer.public_key).collect()
}

#[test]
fn a_new_client_gets_free_addresses_and_connects_at_once() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let id = create(&mut admin, &json!({ "name": "Laptop", "expiresAt": null }));
    let client = admin.get(&format!("/api/client/{id}")).json();
    assert_eq!(client["ipv4Address"], "10.8.0.4");
    assert_eq!(client["ipv6Address"], "fdcc:ad94:bacf:61a4::cafe:4");
    assert_eq!(client["hasPreSharedKey"], true);
    let key = client["publicKey"].as_str().unwrap().to_owned();
    assert!(connected_keys(&world).contains(&key));

    let configuration = admin.get(&format!("/api/client/{id}/configuration"));
    let disposition = configuration.header("content-disposition");
    assert_eq!(disposition, "attachment; filename=\"Laptop.conf\"");
    assert!(
        configuration
            .text()
            .starts_with("[Interface]\nPrivateKey = ")
    );
    let image = admin.get(&format!("/api/client/{id}/qrcode.svg"));
    assert_eq!(image.header("content-type"), "image/svg+xml");
    assert!(image.text().contains("<svg"));
}

#[test]
fn private_keys_only_leave_the_panel_in_configurations() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    for path in [
        "/api/client",
        "/api/client/1",
        "/api/client/overview",
        "/api/admin/interface",
        "/api/admin/userconfig",
    ] {
        let text = admin.get(path).text();
        assert!(!text.contains("private key"), "{path}");
        assert!(!text.contains("\"privateKey\""), "{path}");
        assert!(!text.contains("\"preSharedKey\""), "{path}");
    }
}

#[test]
fn addresses_must_be_free_and_inside_the_subnet() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let current = admin.get("/api/client/1").json();
    for (address, status, message) in [
        ("10.8.0.3", 409, "IPv4 address is already in use"),
        ("10.8.0.1", 422, "IPv4 address is reserved"),
        ("10.8.0.0", 422, "IPv4 address is reserved"),
        (
            "192.0.2.1",
            422,
            "IPv4 address is not within the CIDR range",
        ),
    ] {
        let mut update = current.clone();
        update["ipv4Address"] = json!(address);
        let reply = admin.post("/api/client/1", &update);
        reply.assert_refused(status, message);
    }
}

#[test]
fn devices_can_keep_their_private_key() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let body = json!({ "name": "Phone", "expiresAt": null, "publicKey": DEVICE_KEY });
    let id = create(&mut admin, &body);
    let path = format!("/api/client/{id}");
    let reply = admin.post("/api/client", &body);
    reply.assert_refused(409, "Another client already uses this public key.");
    let reply = admin.get(&format!("{path}/qrcode.svg"));
    assert_eq!(reply.status, 409);
    let reply = admin.post(&format!("{path}/rotateKeyPair"), &json!({}));
    assert_eq!(reply.status, 409);

    let replace = |current: &str| json!({ "currentPublicKey": current, "publicKey": OTHER_KEY });
    let reply = admin.put(&format!("{path}/publicKey"), &replace(OTHER_KEY));
    let message = "The client keys have changed. Refresh and try again.";
    reply.assert_refused(409, message);
    let reply = admin.put(&format!("{path}/publicKey"), &replace(DEVICE_KEY));
    reply.assert_success();
    assert!(connected_keys(&world).contains(&OTHER_KEY.to_owned()));
    assert!(!connected_keys(&world).contains(&DEVICE_KEY.to_owned()));

    let managed = json!({ "mode": "managed", "currentPublicKey": OTHER_KEY });
    admin
        .put(&format!("{path}/keyMode"), &managed)
        .assert_success();
    assert_eq!(admin.get(&path).json()["hasPrivateKey"], true);
    let device =
        json!({ "mode": "device", "currentPublicKey": OTHER_KEY, "publicKey": DEVICE_KEY });
    admin
        .put(&format!("{path}/keyMode"), &device)
        .assert_refused(409, message);
}

#[test]
fn clients_lose_access_when_they_expire() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let body = json!({ "name": "Guest", "expiresAt": "2026-12-24T11:00:00.000Z" });
    let id = create(&mut admin, &body);
    let count = connected_keys(&world).len();
    world.panel.maintain().unwrap();
    assert_eq!(connected_keys(&world).len(), count);

    world.wait(SignedDuration::from_mins(61));
    world.panel.maintain().unwrap();
    assert_eq!(connected_keys(&world).len(), count - 1);
    let expired = "Client is expired. Please update the expiration date first.";
    let reply = admin.post(&format!("/api/client/{id}/enable"), &json!({}));
    reply.assert_refused(422, expired);
    let bulk = json!({ "action": "enable", "clientIds": [1, id] });
    assert_eq!(admin.post("/api/client/bulk", &bulk).status, 422);
    let past = json!({ "name": "Late", "expiresAt": "2026-12-24T10:00:00.000Z" });
    admin
        .post("/api/client", &past)
        .assert_refused(422, expired);
}

#[test]
fn several_clients_change_together_or_not_at_all() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let bulk = |action: &str, ids: &[i64]| json!({ "action": action, "clientIds": ids });
    let reply = admin.post("/api/client/bulk", &bulk("disable", &[1, 999]));
    assert_eq!(reply.status, 404);
    assert_eq!(connected_keys(&world).len(), 2);
    let reply = admin.post("/api/client/bulk", &bulk("disable", &[1, 2]));
    assert_eq!(reply.json(), json!({ "success": true, "count": 2 }));
    assert_eq!(connected_keys(&world).len(), 0);
    admin
        .post("/api/client/bulk", &bulk("delete", &[1, 2]))
        .assert_success();
    assert_eq!(admin.get("/api/client").json()["total"], 0);
}

#[test]
fn a_failed_change_is_repeated_until_it_works() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    world
        .tunnel
        .fail_with(Some(TunnelError::NeedsAttention("Port in use".to_owned())));
    let reply = admin.delete("/api/client/1");
    reply.assert_refused(503, "Port in use");
    assert_eq!(connected_keys(&world).len(), 1, "access ends anyway");
    let applied = world.tunnel.applied();
    assert_eq!(applied.last().unwrap().0.clients.len(), 2);
    assert!(world.panel.maintain().is_err());
    world.tunnel.fail_with(None);
    world.panel.maintain().unwrap();
    let applied = world.tunnel.applied();
    assert_eq!(applied.last().unwrap().0.clients.len(), 1);
    let count = world.tunnel.applied().len();
    world.panel.maintain().unwrap();
    assert_eq!(world.tunnel.applied().len(), count, "nothing is left to do");
}

#[test]
fn one_time_links_work_for_a_moment_and_cannot_be_guessed() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let new_link = |admin: &mut Browser| {
        let reply = admin.post("/api/client/1/generateOneTimeLink", &json!({}));
        reply.assert_success();
        let link = admin.get("/api/client").json()["clients"][0]["oneTimeLink"].clone();
        for part in ["oneTimeLink", "expiresAt"] {
            assert_eq!(reply.json()[part], link[part]);
        }
        format!("/cnf/{}", link["oneTimeLink"].as_str().unwrap())
    };
    let link = new_link(&mut admin);
    let mut device = world.browser();
    assert!(device.get(&link).text().contains("private key 2"));
    device.get(&link).assert_success();
    world.wait(SignedDuration::from_secs(11));
    device
        .get(&link)
        .assert_refused(410, "One Time Link has expired");
    world.panel.maintain().unwrap();
    device
        .get(&link)
        .assert_refused(404, "Invalid One Time Link");

    let unused = new_link(&mut admin);
    assert_ne!(unused, link);
    world.wait(SignedDuration::from_mins(6));
    device
        .get(&unused)
        .assert_refused(410, "One Time Link has expired");
    let replaced = new_link(&mut admin);
    let valid = new_link(&mut admin);
    device
        .get(&replaced)
        .assert_refused(404, "Invalid One Time Link");
    device.get(&valid).assert_success();
    for _ in 0..3 {
        assert_eq!(device.get("/cnf/guess").status, 404);
    }
    assert_eq!(device.get(&valid).status, 429, "guessing slows down");
}

#[test]
fn a_one_time_link_ends_when_the_device_makes_its_own_key() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let id = create(&mut admin, &json!({ "name": "Phone", "expiresAt": null }));
    let path = format!("/api/client/{id}");
    let link = admin.post(&format!("{path}/generateOneTimeLink"), &json!({}));
    let link = format!("/cnf/{}", link.json()["oneTimeLink"].as_str().unwrap());
    world.browser().get(&link).assert_success();
    let current = &admin.get(&path).json()["publicKey"];
    let device = json!({ "mode": "device", "currentPublicKey": current, "publicKey": DEVICE_KEY });
    admin
        .put(&format!("{path}/keyMode"), &device)
        .assert_success();
    world
        .browser()
        .get(&link)
        .assert_refused(404, "Invalid One Time Link");
}

#[test]
fn the_list_shows_who_is_connected() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    world.tunnel.report(PeerStatus {
        public_key: "public key 3".to_owned(),
        endpoint: Some("192.0.2.4:4711".to_owned()),
        latest_handshake: Some(world.panel.now()),
        received_bytes: 5,
        sent_bytes: 7,
    });
    let online = admin.get("/api/client?status=online").json();
    assert_eq!(online["total"], 1);
    let client = &online["clients"][0];
    assert_eq!(client["latestHandshakeAt"], "2026-12-24T10:00:00.000Z");
    assert_eq!(
        (&client["transferRx"], &client["transferTx"]),
        (&json!(5), &json!(7))
    );
    assert_eq!(client["endpoint"], "192.0.2.4:4711");
}

#[test]
fn ordinary_changes_do_not_disconnect_anyone() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let before = world.tunnel.applied().len();
    admin
        .post("/api/client/1/disable", &json!({}))
        .assert_success();
    create(&mut admin, &json!({ "name": "Laptop", "expiresAt": null }));
    let applied = world.tunnel.applied();
    let scopes: Vec<_> = applied
        .iter()
        .skip(before)
        .map(|(_, scope)| *scope)
        .collect();
    assert_eq!(scopes, [Scope::Changes, Scope::Changes]);
}

#[test]
fn access_ends_at_once_even_while_a_hook_runs() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let hook = world.tunnel.hold_changes();
    std::thread::scope(|scope| {
        let request = scope.spawn(|| admin.post("/api/client/1/disable", &json!({})));
        let started = std::time::Instant::now();
        while connected_keys(&world).len() > 1 {
            let waited = started.elapsed();
            assert!(
                waited < std::time::Duration::from_secs(5),
                "still connected"
            );
            std::thread::yield_now();
        }
        assert!(!request.is_finished());
        drop(hook);
        request.join().unwrap().assert_success();
    });
}

#[test]
fn whoever_expired_while_the_panel_was_off_is_not_let_in() {
    let world = World::new();
    world.edit_database("UPDATE clients_table SET expires_at = '2026-01-01' WHERE id = 1");
    world.panel.commit_and_restart(|_| Ok(())).unwrap();
    assert_eq!(connected_keys(&world).len(), 1);
    let (saved, _) = world.tunnel.applied().pop().unwrap();
    assert!(!saved.clients[0].enabled);
}

#[test]
fn access_expires_even_while_a_hook_runs() {
    let world = World::new();
    world.edit_database("UPDATE clients_table SET expires_at = '2026-01-01' WHERE id = 1");
    let _hook = world.tunnel.hold_changes();
    world.panel.end_access().unwrap();
    assert_eq!(connected_keys(&world).len(), 1);
}

#[test]
fn the_overview_has_what_a_list_needs() {
    let world = World::new();
    let overview = world.signed_in(OWNER).get("/api/client/overview").json();
    let entry = json!({
        "id": 2,
        "name": "Client 3",
        "enabled": true,
        "ipv4Address": "10.8.0.3",
        "ipv6Address": "fdcc:ad94:bacf:61a4::cafe:3",
        "hasPrivateKey": true,
        "expiresAt": null,
        "createdAt": overview["clients"][0]["createdAt"],
        "latestHandshakeAt": null,
        "endpoint": null,
        "transferRx": 0,
        "transferTx": 0,
    });
    assert_eq!(overview, json!({ "clients": [entry] }));
}
