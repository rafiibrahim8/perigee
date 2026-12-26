//! How browsers get the web interface.

use axum::http::{HeaderValue, Method, header};
use jiff::SignedDuration;
use serde_json::json;

use super::world::{ADMIN, ADMIN_ID, Browser, OWNER_ID, World};

const PAGE: &str = "text/html,application/xhtml+xml,*/*;q=0.8";

fn person(world: &World) -> Browser<'_> {
    let mut browser = world.browser();
    let accept = HeaderValue::from_static(PAGE);
    browser.headers.insert(header::ACCEPT, accept);
    browser
}

fn first_script(page: &str) -> String {
    let (_, rest) = page.split_once("src=\"").unwrap();
    rest.split('"').next().unwrap().to_owned()
}

#[test]
fn people_get_the_page_and_its_script() {
    let world = World::new();
    let mut browser = person(&world);
    for path in ["/", "/login", "/clients/1", "/admin/interface"] {
        let page = browser.get(path);
        assert_eq!(page.status, 200, "{path}");
        assert_eq!(page.header("content-type"), "text/html; charset=utf-8");
        assert_eq!(page.header("cache-control"), "no-store");
        assert_eq!(page.header("x-frame-options"), "DENY");
    }
    let script = first_script(&browser.get("/").text());
    let script = browser.get(&script);
    assert_eq!(script.status, 200);
    let kind = script.header("content-type");
    assert_eq!(kind, "text/javascript; charset=utf-8");
    assert_eq!(script.header("x-content-type-options"), "nosniff");
    assert!(script.header("cache-control").contains("immutable"));
}

#[test]
fn phones_can_install_the_panel() {
    let world = World::new();
    let mut phone = world.browser();
    let manifest = phone.get("/app/manifest.json");
    assert_eq!(manifest.header("content-type"), "application/json");
    let manifest = manifest.json();
    let icons = manifest["icons"].as_array().unwrap();
    for icon in icons.iter().map(|icon| icon["src"].as_str().unwrap()) {
        assert_eq!(phone.get(icon).header("content-type"), "image/png");
    }
    assert_eq!(phone.get("/app/missing.png").status, 404);
}

#[test]
fn the_page_only_runs_our_own_code() {
    let world = World::new();
    let page = person(&world).get("/");
    let policies = page.headers.get_all(header::CONTENT_SECURITY_POLICY);
    assert_eq!(policies.iter().count(), 1);
    let policy = page.header("content-security-policy");
    assert!(policy.starts_with("default-src 'none'; script-src 'self';"));
    assert!(policy.contains("require-trusted-types-for 'script'"));
    assert!(!policy.contains("unsafe"));
}

#[test]
fn files_are_compressed_for_browsers_that_ask() {
    let world = World::new();
    let mut browser = person(&world);
    let plain = browser.get("/");
    assert_eq!(plain.header("content-encoding"), "");
    let encoding = HeaderValue::from_static("gzip, deflate, br, zstd");
    browser.headers.insert(header::ACCEPT_ENCODING, encoding);
    let compressed = browser.get("/");
    assert_eq!(compressed.header("content-encoding"), "br");
    assert_eq!(compressed.header("vary"), "accept-encoding");
    assert!(compressed.body.len() < plain.body.len());
}

#[test]
fn unknown_addresses_are_explained_to_people_and_programs() {
    let world = World::new();
    let page = person(&world).get("/nowhere");
    assert_eq!(page.status, 404);
    assert!(page.text().starts_with("<!doctype html>"));
    for path in ["/nowhere", "/assets/missing.js", "/assets/../index.html"] {
        let reply = world.browser().get(path);
        reply.assert_refused(404, "Page not found");
    }
    for path in ["/api/nowhere", "/assets/%2e%2e/index.html"] {
        person(&world)
            .get(path)
            .assert_refused(404, "Page not found");
    }
    let reply = person(&world).send(&Method::POST, "/login", Vec::new());
    reply.assert_refused(404, "Page not found");
}

#[test]
fn refused_links_are_explained_on_a_page() {
    let world = World::new();
    for (path, status) in [("/cnf/unknown", 404), ("/api/auth/github/callback", 403)] {
        let page = person(&world).get(path);
        assert_eq!(page.status, status, "{path}");
        assert_eq!(page.header("content-type"), "text/html; charset=utf-8");
        assert_eq!(page.header("cache-control"), "no-store");
        assert!(
            page.header("content-security-policy")
                .contains("script-src 'self'")
        );
        assert!(page.text().contains("<meta name=\"refusal\" content=\""));
        let reply = world.browser().get(path);
        assert_eq!(reply.status, status);
        assert_eq!(reply.header("content-type"), "application/json");
    }
}

#[test]
fn the_setup_can_load_its_files() {
    let world = World::before_setup(&[]);
    let mut browser = person(&world);
    assert_eq!(browser.get("/").header("location"), "/setup/1");
    let page = browser.get("/setup/1");
    assert_eq!(page.status, 200);
    browser.get(&first_script(&page.text())).assert_success();
}

#[test]
fn a_page_that_nobody_uses_does_not_keep_its_session() {
    let world = World::new();
    let mut unattended = world.signed_in(ADMIN);
    let mut used = world.signed_in(ADMIN);
    let automatic = HeaderValue::from_static("1");
    unattended.headers.insert("panel-automatic", automatic);
    for _ in 0..3 {
        world.wait(SignedDuration::from_hours(10));
        unattended.get("/api/client/overview");
        used.get("/api/client/overview").assert_success();
    }
    let reply = unattended.get("/api/client/overview");
    assert_eq!(reply.status, 401);
}

#[test]
fn a_page_cannot_change_an_account_that_it_does_not_show() {
    let world = World::new();
    let mut browser = world.signed_in(ADMIN);
    let profile = json!({ "name": "Somebody", "email": "owner@example.test" });
    let owner = HeaderValue::from(OWNER_ID.0);
    browser.headers.insert("panel-account", owner);
    browser
        .post("/api/me", &profile)
        .assert_refused(401, "Another account signed in");
    let admin = HeaderValue::from(ADMIN_ID.0);
    browser.headers.insert("panel-account", admin);
    browser.get("/api/session").assert_success();
}

#[test]
fn an_email_address_belongs_to_one_user() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let profile = |email: &str| json!({ "name": "Somebody", "email": email });
    admin
        .post("/api/me", &profile("owner@example.test"))
        .assert_refused(409, "Another user already has this email address.");
    for _ in 0..2 {
        let reply = admin.post("/api/me", &profile("new@example.test"));
        reply.assert_success();
    }
}

#[test]
fn forms_learn_which_field_is_wrong() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let body = json!({ "name": "", "email": "nobody" });
    let reply = admin.post("/api/me", &body);
    assert_eq!(reply.status, 400);
    let issues = &reply.json()["issues"];
    assert_eq!(issues[0]["field"], "name");
    assert_eq!(issues[1]["field"], "email");
    assert_eq!(issues[1]["message"], "Email must be a valid email");
    let others = admin.get("/api/client/999").json();
    assert_eq!(others.get("issues"), None);
}
