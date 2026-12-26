//! Who may use what. The expectations are written down here a second time, so
//! that a slip in the route table does not open anything unnoticed.

use axum::http::{Method, header};
use perigee::http::routes::{Handler, ROUTES, Route};
use serde_json::json;

use super::world::{ADMIN, ADMINS_CLIENT, Browser, OWNER, OWNERS_CLIENT, PASSWORD, Reply, World};

/// Everything that works without logging in.
const OPEN_TO_EVERYONE: [(&str, &str); 15] = [
    ("GET", "/api/information"),
    ("GET", "/api/session"),
    ("DELETE", "/api/session"),
    ("GET", "/api/auth/methods"),
    ("POST", "/api/auth/password"),
    ("POST", "/api/auth/verify-2fa"),
    ("GET", "/api/auth/pending"),
    ("POST", "/api/auth/cancel"),
    ("GET", "/api/auth/{provider}"),
    ("GET", "/api/auth/{provider}/callback"),
    ("GET", "/api/setup/status"),
    ("POST", "/api/setup/2"),
    ("GET", "/cnf/{oneTimeLink}"),
    ("GET", "/metrics/json"),
    ("GET", "/metrics/prometheus"),
];

fn is_open(route: &Route) -> bool {
    OPEN_TO_EVERYONE.contains(&(route.method.as_str(), route.path))
}

fn needs_administrator(route: &Route) -> bool {
    let is_setup = route.path.starts_with("/api/setup/") && !is_open(route);
    is_setup || route.path.starts_with("/api/admin/")
}

fn try_route(browser: &mut Browser, route: &Route) -> Reply {
    let id = ADMINS_CLIENT.0.to_string();
    let path = route
        .path
        .replace("{clientId}", &id)
        .replace("{provider}", "github")
        .replace("{sessionId}", "1");
    browser.send(&route.method, &path, b"{}".to_vec())
}

#[test]
fn strangers_only_reach_what_is_open_to_everyone() {
    let world = World::new();
    for route in ROUTES.iter().filter(|route| !is_open(route)) {
        let reply = try_route(&mut world.browser(), route);
        assert_eq!(reply.status, 401, "{} {}", route.method, route.path);
    }
}

#[test]
fn only_administrators_reach_the_settings_of_the_server() {
    let world = World::new();
    let mut owner = world.signed_in(OWNER);
    for route in ROUTES.iter().filter(|route| needs_administrator(route)) {
        try_route(&mut owner, route).assert_refused(403, "Permission denied");
    }
    let mut admin = world.signed_in(ADMIN);
    for route in ROUTES.iter().filter(|route| needs_administrator(route)) {
        let reply = try_route(&mut admin, route);
        assert!(
            ![401, 403].contains(&reply.status.as_u16()),
            "{}",
            route.path
        );
    }
}

#[test]
fn the_route_table_agrees() {
    let count = ROUTES.iter().filter(|route| is_open(route)).count();
    assert_eq!(count, OPEN_TO_EVERYONE.len());
    for route in ROUTES {
        let is_as_expected = match route.handler {
            Handler::Everyone(_) | Handler::Metrics(..) => is_open(route),
            Handler::Administrator(_) | Handler::ServerSetup(_) => needs_administrator(route),
            Handler::SignedIn(_) => !is_open(route) && !needs_administrator(route),
        };
        assert!(is_as_expected, "{} {}", route.method, route.path);
    }
}

#[test]
fn clients_of_others_stay_hidden() {
    let world = World::new();
    let mut owner = world.signed_in(OWNER);
    let about_clients = |route: &&Route| route.path.contains("{clientId}");
    for route in ROUTES.iter().filter(about_clients) {
        // Someone else's client looks the same as one that does not exist.
        for id in [ADMINS_CLIENT.0, 999] {
            let path = route.path.replace("{clientId}", &id.to_string());
            let body = match route.path.rsplit('/').next().unwrap() {
                "publicKey" => json!({ "currentPublicKey": "x", "publicKey": KEY }),
                "keyMode" => json!({ "mode": "managed", "currentPublicKey": "x" }),
                "{clientId}" => update_of(&mut world.signed_in(ADMIN), ADMINS_CLIENT.0),
                _ => json!({}),
            };
            let body = match route.method {
                Method::GET => String::new(),
                _ => body.to_string(),
            };
            let reply = owner.send(&route.method, &path, body);
            reply.assert_refused(403, "Permission denied");
        }
    }
    let bulk = json!({ "action": "delete", "clientIds": [OWNERS_CLIENT.0, ADMINS_CLIENT.0] });
    let reply = owner.post("/api/client/bulk", &bulk);
    reply.assert_refused(403, "Permission denied");
    for path in ["/api/client", "/api/client/overview"] {
        let clients = owner.get(path).json()["clients"].clone();
        let ids: Vec<_> = clients
            .as_array()
            .unwrap()
            .iter()
            .map(|client| &client["id"])
            .collect();
        assert_eq!(ids, [OWNERS_CLIENT.0], "{path}");
    }
}

const KEY: &str = "/ku/Ez05GDM7VLCk8BJvvrOvA1GbsXy6utK4PhvuMBE=";

fn update_of(browser: &mut Browser, id: i64) -> serde_json::Value {
    browser.get(&format!("/api/client/{id}")).json()
}

#[test]
fn owners_cannot_lift_the_limits_of_their_client() {
    let world = World::new();
    let mut owner = world.signed_in(OWNER);
    let path = format!("/api/client/{}", OWNERS_CLIENT.0);
    let current = update_of(&mut owner, OWNERS_CLIENT.0);

    let mut renamed = current.clone();
    renamed["name"] = json!("Renamed");
    owner.post(&path, &renamed).assert_success();

    for (field, value) in [
        ("enabled", json!(false)),
        ("expiresAt", json!("2030-01-01T00:00:00.000Z")),
        ("firewallIps", json!(["10.0.0.0/8"])),
        ("allowedIps", json!(["0.0.0.0/0"])),
        ("serverAllowedIps", json!(["192.168.0.0/16"])),
        ("serverEndpoint", json!("device.example.test:51820")),
        ("ipv4Address", json!("10.8.0.99")),
        ("ipv6Address", json!("fdcc:ad94:bacf:61a4::cafe:99")),
    ] {
        let mut update = renamed.clone();
        update[field] = value;
        owner
            .post(&path, &update)
            .assert_refused(403, "Permission denied");
    }
    for action in ["enable", "disable"] {
        let reply = owner.post(&format!("{path}/{action}"), &json!({}));
        reply.assert_refused(403, "Permission denied");
    }
    owner
        .post("/api/client", &json!({}))
        .assert_refused(400, "name is required; expiresAt is required");
    let new = json!({ "name": "Mine", "expiresAt": null });
    let reply = owner.post("/api/client", &new);
    reply.assert_refused(403, "Permission denied");
}

#[test]
fn a_disabled_user_loses_access_at_once() {
    let world = World::new();
    let mut owner = world.signed_in(OWNER);
    owner.get("/api/session").assert_success();
    world.edit_database("UPDATE users_table SET enabled = 0 WHERE username = 'owner'");
    let reply = owner.get("/api/client");
    assert!(
        matches!(reply.status.as_u16(), 401 | 403),
        "{}",
        reply.text()
    );
    let mut browser = world.browser();
    let reply = browser.log_in(OWNER, PASSWORD);
    reply.assert_refused(401, "User disabled");
    let credentials = "Basic b3duZXI6Y29ycmVjdCBob3JzZSBiYXR0ZXJ5";
    let authorization = credentials.parse().unwrap();
    browser.headers.insert(header::AUTHORIZATION, authorization);
    let reply = browser.send(&Method::GET, "/api/client", Vec::new());
    reply.assert_refused(403, "User is disabled");
}

#[test]
fn nobody_can_find_out_which_clients_exist() {
    let world = World::new();
    let mut owner = world.signed_in(OWNER);
    let mut delete = |id| {
        let body = json!({ "action": "delete", "clientIds": [id] });
        owner.post("/api/client/bulk", &body).refusal()
    };
    assert_eq!(delete(ADMINS_CLIENT.0), delete(999));
}
