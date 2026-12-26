//! What every request has to respect, whatever it asks for.

use axum::{
    body::Body,
    http::{HeaderValue, Method, header},
};
use base64::{Engine, prelude::BASE64_STANDARD};
use rusqlite::Connection;
use serde_json::json;

use super::world::{ADMIN, Browser, Meanwhile, OWNER, PASSWORD, World};

#[test]
fn every_answer_protects_the_browser() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    for path in [
        "/api/information",
        "/api/client/1/qrcode.svg",
        "/api/client/1/configuration",
        "/api/client/999",
        "/nowhere",
    ] {
        let reply = admin.get(path);
        assert_eq!(reply.header("x-content-type-options"), "nosniff", "{path}");
        assert_eq!(reply.header("x-frame-options"), "DENY", "{path}");
        assert_eq!(reply.header("cache-control"), "no-store", "{path}");
        assert_eq!(reply.header("referrer-policy"), "no-referrer", "{path}");
        let policy = reply.header("content-security-policy");
        assert!(policy.starts_with("default-src 'none'"), "{path}");
    }
}

#[test]
fn other_websites_cannot_act_for_a_visitor() {
    let world = World::new();
    let admin = world.signed_in(ADMIN);
    let try_with = |name: header::HeaderName, value: &str| {
        let mut browser = admin.clone();
        browser.headers.insert(name, value.parse().unwrap());
        browser.post("/api/client/1/disable", &json!({}))
    };
    let site = header::HeaderName::from_static("sec-fetch-site");
    for (name, value) in [
        (header::ORIGIN, "https://evil.example.test"),
        (header::ORIGIN, "null"),
        (site.clone(), "cross-site"),
        (site.clone(), "same-site"),
    ] {
        try_with(name, value).assert_refused(403, "Invalid request origin");
    }
    let foreign_type = try_with(header::CONTENT_TYPE, "text/plain");
    assert_eq!(foreign_type.status, 200, "nothing reads this body");
    let mut browser = admin.clone();
    let text = "text/plain".parse().unwrap();
    browser.headers.insert(header::CONTENT_TYPE, text);
    let reply = browser.post("/api/client", &json!({ "name": "x", "expiresAt": null }));
    reply.assert_refused(415, "The content type must be application/json");
    try_with(header::ORIGIN, "https://panel.example.test").assert_success();
    try_with(site, "same-origin").assert_success();
}

#[test]
fn behind_a_proxy_the_origin_is_required() {
    let world = World::with(&[("TRUSTED_PROXIES", "172.18.0.2")]);
    let mut browser = world.browser();
    browser.address = "172.18.0.2".parse().unwrap();
    let reply = browser.log_in(ADMIN, "wrong password");
    reply.assert_refused(403, "Invalid request origin");
    let host = header::HeaderName::from_static("x-forwarded-host");
    browser
        .headers
        .insert(host, "vpn.example.test".parse().unwrap());
    let origin = "https://vpn.example.test".parse().unwrap();
    browser.headers.insert(header::ORIGIN, origin);
    let reply = browser.log_in(ADMIN, "wrong password");
    reply.assert_refused(401, "Invalid username or password");
}

#[test]
fn unusable_requests_are_explained() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let reply = admin.get("/nowhere?token=secret");
    let address = "https://panel.example.test/nowhere?token=secret";
    assert_eq!(reply.json()["url"], address);
    reply.assert_refused(404, "Page not found");
    let reply = admin.delete("/api/information");
    reply.assert_refused(405, "Method Not Allowed");
    let large = vec![b' '; 256 * 1024 + 1];
    let reply = admin.send(&Method::POST, "/api/client", large);
    reply.assert_refused(413, "The request is incomplete or too large");
    let broken = admin.send(&Method::POST, "/api/client", b"{\"name\":".to_vec());
    assert_eq!(broken.status, 400);
    let twice = admin.get("/api/client?page=1&page=2");
    assert_eq!(twice.status, 400);
}

#[test]
fn problems_are_explained_in_the_language_of_the_visitor() {
    let world = World::new();
    let mut browser = world.browser();
    let english = browser.log_in(ADMIN, "short").refusal();
    browser
        .headers
        .insert(header::ACCEPT_LANGUAGE, "de".parse().unwrap());
    let german = browser.log_in(ADMIN, "short").refusal();
    assert_eq!((english.0, german.0), (400, 400));
    assert_ne!(english.1, german.1);
}

#[test]
fn causes_of_internal_problems_stay_in_the_log() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let failure = perigee_net::TunnelError::Failed("secret detail".to_owned());
    world.tunnel.fail_with(Some(failure));
    let reply = admin.post("/api/client/1/disable", &json!({}));
    reply.assert_refused(500, "Server Error");
}

#[test]
fn a_name_that_repeats_endlessly_is_refused() {
    let world = World::new();
    let query = "status&".repeat(8000);
    let reply = world.signed_in(OWNER).get(&format!("/api/client?{query}"));
    assert_eq!(reply.status, 400);
    let query = "a&".repeat(30_000);
    let reply = world.signed_in(OWNER).get(&format!("/api/client?{query}"));
    reply.assert_success();
}

#[test]
fn nothing_is_read_from_strangers_that_they_may_not_send() {
    let world = World::new();
    for (path, status) in [
        ("/api/setup/migrate", 401),
        ("/api/client", 401),
        ("/api/auth/password", 413),
    ] {
        let body = Meanwhile {
            event: Some(|| ()),
            body: Some(vec![b' '; 20 * 1024]),
        };
        let reply = world.browser().send(&Method::POST, path, Body::new(body));
        assert_eq!(reply.status, status, "{path}");
    }
    let unread = Meanwhile {
        event: Some(|| panic!("the body was read")),
        body: None,
    };
    let reply = world
        .browser()
        .send(&Method::POST, "/api/client", Body::new(unread));
    assert_eq!(reply.status, 401);
}

#[test]
fn access_that_ends_while_a_request_arrives_has_ended() {
    let world = World::new();
    let hooks = json!({ "preUp": "", "postUp": "id", "preDown": "", "postDown": "" });
    let send = |browser: &mut Browser, change: &'static str| {
        let database = world.database();
        let body = Meanwhile {
            event: Some(move || {
                Connection::open(&database)
                    .unwrap()
                    .execute(change, [])
                    .unwrap();
            }),
            body: Some(hooks.to_string().into()),
        };
        let reply = browser.send(&Method::POST, "/api/admin/hooks", Body::new(body));
        assert!(matches!(reply.status.as_u16(), 401 | 403), "{change}");
    };
    send(&mut world.signed_in(ADMIN), "DELETE FROM panel_sessions");
    let database = world.database();
    let nothing = Meanwhile {
        event: Some(move || {
            let database = Connection::open(&database).unwrap();
            database.execute("DELETE FROM panel_sessions", []).unwrap();
        }),
        body: None,
    };
    let reply =
        world
            .signed_in(ADMIN)
            .send(&Method::POST, "/api/client/1/disable", Body::new(nothing));
    assert_eq!(reply.status, 401, "without a body too");
    let demote = "UPDATE users_table SET role = 2 WHERE id = 1";
    send(&mut world.signed_in(ADMIN), demote);
    world.edit_database("UPDATE users_table SET role = 1 WHERE id = 1");
    let mut script = world.browser();
    let credentials = BASE64_STANDARD.encode(format!("{ADMIN}:{PASSWORD}"));
    let credentials = format!("Basic {credentials}").parse().unwrap();
    script.headers.insert(header::AUTHORIZATION, credentials);
    send(
        &mut script,
        "UPDATE users_table SET enabled = 0 WHERE id = 1",
    );
}

#[test]
fn a_request_that_only_reads_has_no_body() {
    let world = World::new();
    let reply = world.browser().send(&Method::GET, "/api/information", "x");
    assert_eq!(reply.status, 413);
}

#[test]
fn one_visitor_behind_a_proxy_leaves_room_for_others() {
    let world = World::with(&[("TRUSTED_PROXIES", "10.0.0.1")]);
    let busy = "203.0.113.66".parse().unwrap();
    let uploads: Vec<_> = std::iter::from_fn(|| world.panel.uploads.take(busy, false)).collect();
    let status = |visitor: &'static str| {
        let mut browser = world.browser();
        browser.address = "10.0.0.1".parse().unwrap();
        let visitor = HeaderValue::from_static(visitor);
        browser.headers.insert("x-forwarded-for", visitor);
        browser.get("/api/information").status
    };
    assert_eq!(status("203.0.113.66"), 429);
    assert_eq!(status("203.0.113.67"), 200);
    drop(uploads);
    assert_eq!(status("203.0.113.66"), 200);
}
