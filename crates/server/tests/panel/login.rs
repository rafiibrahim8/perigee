use std::{
    net::IpAddr,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

use axum::http::{StatusCode, header};
use jiff::SignedDuration;
use perigee::security::password::Applicant;
use perigee_core::secret::Secret;
use serde_json::{Value, json};

use super::world::{ADMIN, Browser, OWNER, PASSWORD, World};

const WRONG: &str = "not the password";
const NEW_PASSWORD: &str = "another long password";
const SESSION: &str = "__Host-perigee";
const HALF_MINUTE: SignedDuration = SignedDuration::from_secs(30);

fn is_signed_in(browser: &mut Browser) -> bool {
    browser.get("/api/session").status.is_success()
}

fn failures(browser: &mut Browser, username: &str, count: usize) {
    for _ in 0..count {
        let reply = browser.log_in(username, WRONG);
        reply.assert_refused(401, "Invalid username or password");
    }
}

#[test]
fn a_login_starts_a_session_that_a_logout_ends_on_the_server() {
    let world = World::new();
    let mut browser = world.browser();
    browser
        .get("/api/session")
        .assert_refused(401, "Not authenticated");
    let reply = browser.log_in(ADMIN, PASSWORD);
    let cookie = reply.header("set-cookie");
    assert!(cookie.ends_with("; Path=/; HttpOnly; Secure; SameSite=Lax"));
    assert_eq!(browser.get("/api/session").json()["username"], ADMIN);

    let mut thief = browser.clone();
    browser.delete("/api/session").assert_success();
    assert!(!browser.cookies.contains_key(SESSION));
    assert!(!is_signed_in(&mut thief));
}

#[test]
fn every_login_gets_a_new_session() {
    let world = World::new();
    let mut browser = world.signed_in(ADMIN);
    let mut earlier = browser.clone();
    browser.log_in(ADMIN, PASSWORD).assert_success();
    assert_ne!(browser.cookies[SESSION], earlier.cookies[SESSION]);
    assert!(!is_signed_in(&mut earlier));
}

#[test]
fn sessions_end_when_nobody_uses_them() {
    let world = World::new();
    let mut browser = world.signed_in(ADMIN);
    let almost_a_day = SignedDuration::from_hours(23);
    for _ in 0..3 {
        world.wait(almost_a_day);
        assert!(is_signed_in(&mut browser));
    }
    world.wait(SignedDuration::from_hours(25));
    assert!(!is_signed_in(&mut browser));

    let login = json!({ "username": ADMIN, "password": PASSWORD, "remember": true });
    let reply = browser.post("/api/auth/password", &login);
    assert!(reply.header("set-cookie").contains("; Max-Age=604800;"));
    world.wait(SignedDuration::from_hours(7 * 24 - 1));
    assert!(is_signed_in(&mut browser));
    world.wait(SignedDuration::from_hours(2));
    assert!(!is_signed_in(&mut browser));
}

#[test]
fn guessing_passwords_soon_takes_too_long() {
    let world = World::new();
    let mut attacker = world.browser();
    failures(&mut attacker, ADMIN, 5);
    let reply = attacker.log_in(ADMIN, PASSWORD);
    assert_eq!(reply.status, 429, "even the right one has to wait");
    assert_eq!(reply.header("retry-after"), "2");

    let mut guesses = 0;
    for _ in 0..120 {
        world.wait(SignedDuration::from_secs(60));
        guesses += u32::from(attacker.log_in(ADMIN, WRONG).status == 401);
    }
    assert!((10..25).contains(&guesses), "{guesses} within two hours");

    // The attacker's address is slowed down, others wait ten seconds at most.
    world.wait(SignedDuration::from_secs(10));
    let mut admin = world.browser();
    admin.address = "203.0.113.5".parse().unwrap();
    admin.log_in(ADMIN, PASSWORD).assert_success();
    world.wait(SignedDuration::from_mins(16));
    attacker.log_in(ADMIN, PASSWORD).assert_success();
}

#[test]
fn many_addresses_do_not_help_to_guess_a_password() {
    let world = World::new();
    let mut known = world.signed_in(ADMIN);
    let mut attacker = world.browser();
    for number in 1..=10 {
        attacker.address = format!("203.0.113.{number}").parse().unwrap();
        failures(&mut attacker, ADMIN, 1);
    }
    attacker.address = "203.0.113.99".parse().unwrap();
    assert_eq!(attacker.log_in(ADMIN, PASSWORD).status, 429);
    // Where the administrator logged in before, they still can.
    known.log_in(ADMIN, PASSWORD).assert_success();
}

/// Type, detail and user of what the security log says, newest first.
fn security_log(world: &World) -> Vec<(String, Value, Value)> {
    let events = world
        .signed_in(ADMIN)
        .get("/api/admin/security-events")
        .json();
    let events = events.as_array().unwrap().iter().skip(1);
    let entry = |event: &Value| {
        let kind = event["type"].as_str().unwrap().to_owned();
        (kind, event["detail"].clone(), event["username"].clone())
    };
    events.map(entry).collect()
}

#[test]
fn failed_logins_are_written_down_without_mistyped_passwords() {
    let world = World::new();
    let mut browser = world.browser();
    failures(&mut browser, OWNER, 1);
    failures(&mut browser, "my secret password", 1);
    let password = || "password".to_owned();
    assert_eq!(
        security_log(&world),
        [
            (password(), Value::Null, Value::Null),
            (password(), Value::Null, json!(OWNER)),
        ]
    );
}

#[test]
fn what_an_intruder_would_do_is_written_down() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    TwoFactor::enable(&world, &mut admin);
    let disable = json!({ "type": "delete", "currentPassword": PASSWORD });
    admin.post("/api/me/totp", &disable).assert_success();
    let hooks = json!({ "preUp": "", "postUp": "id", "preDown": "", "postDown": "" });
    let failure = perigee_net::TunnelError::NeedsAttention("hook failed".to_owned());
    world.tunnel.fail_with(Some(failure));
    let reply = admin.post("/api/admin/hooks", &hooks);
    assert_eq!(reply.status, 503, "saved, but not applied");
    admin.post("/api/admin/hooks", &json!({}));
    admin.get("/api/admin/hooks").assert_success();
    let log = security_log(&world);
    let kinds: Vec<_> = log.iter().map(|(kind, _, _)| kind.as_str()).collect();
    assert_eq!(
        kinds,
        ["settings-changed", "2fa-disabled", "2fa-enabled", "login"]
    );
    assert_eq!(log[0].1, "admin/hooks");
    assert!(log.iter().all(|(_, _, username)| username == ADMIN));
}

fn basic(browser: &mut Browser, credentials: &str) {
    use base64::{Engine, prelude::BASE64_STANDARD};
    let value = format!("Basic {}", BASE64_STANDARD.encode(credentials));
    browser
        .headers
        .insert(header::AUTHORIZATION, value.parse().unwrap());
}

#[test]
fn scripts_may_send_the_password_with_every_request() {
    let world = World::new();
    let mut script = world.browser();
    basic(&mut script, &format!("{ADMIN}:{PASSWORD}"));
    let reply = script.get("/api/client");
    reply.assert_success();
    assert_eq!(reply.header("set-cookie"), "");
    basic(&mut script, "admin:wrong:password");
    script
        .get("/api/client")
        .assert_refused(401, "Session failed");
    basic(&mut script, "admin");
    let reply = script.get("/api/client");
    reply.assert_refused(400, "Invalid Basic Authorization");
}

struct TwoFactor<'a> {
    world: &'a World,
    key: Secret,
}

impl<'a> TwoFactor<'a> {
    fn enable(world: &'a World, browser: &mut Browser) -> Self {
        let reply = browser
            .post("/api/me/totp", &json!({ "type": "setup" }))
            .json();
        let key = Secret::new(reply["key"].as_str().unwrap());
        let image = reply["qrCode"].as_str().unwrap();
        assert!(image.contains("<svg "), "{image}");
        let app = Self { world, key };
        let body = json!({ "type": "create", "code": app.code() });
        browser.post("/api/me/totp", &body).assert_success();
        app
    }

    /// What an authenticator app shows at this moment.
    fn code(&self) -> String {
        let key = totp_rs::Secret::try_from_base32(self.key.expose()).unwrap();
        let app = totp_rs::Builder::new().with_secret(key);
        let now = u64::try_from(self.world.panel.now().as_second()).unwrap();
        app.build_noncompliant().generate(now).to_string()
    }
}

fn finish(browser: &mut Browser, code: &str) -> String {
    let reply = browser.post("/api/auth/verify-2fa", &json!({ "totpCode": code }));
    reply.assert_success();
    reply.json()["status"].as_str().unwrap().to_owned()
}

#[test]
fn a_second_factor_is_needed_once_it_is_enabled() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let mut other_session = world.signed_in(ADMIN);
    let app = TwoFactor::enable(&world, &mut admin);
    assert!(is_signed_in(&mut admin), "this session continues");
    assert!(!is_signed_in(&mut other_session));

    let mut browser = world.browser();
    let reply = browser.log_in(ADMIN, PASSWORD);
    assert_eq!(reply.json()["status"], "TOTP_REQUIRED");
    let reply = browser.get("/api/client");
    reply.assert_refused(401, "Authentication pending");
    assert_eq!(browser.get("/api/auth/pending").json()["type"], "password");

    let used = app.code();
    assert_eq!(
        finish(&mut browser, &used),
        "INVALID_TOTP_CODE",
        "already used"
    );
    world.wait(HALF_MINUTE);
    let unfinished = browser.clone();
    assert_eq!(finish(&mut browser, &app.code()), "success");
    assert!(is_signed_in(&mut browser));
    let reply = unfinished
        .clone()
        .post("/api/auth/verify-2fa", &json!({ "totpCode": app.code() }));
    reply.assert_refused(401, "No pending authentication");

    let mut script = world.browser();
    basic(&mut script, &format!("{ADMIN}:{PASSWORD}"));
    script
        .get("/api/client")
        .assert_refused(401, "Session failed");
}

#[test]
fn second_factors_cannot_be_guessed() {
    let world = World::new();
    let app = TwoFactor::enable(&world, &mut world.signed_in(ADMIN));
    world.wait(HALF_MINUTE);
    let right = app.code();
    let wrong = if right == "000000" {
        "000001"
    } else {
        "000000"
    };
    for number in 1..=5 {
        let mut browser = world.browser();
        browser.address = format!("203.0.113.{number}").parse().unwrap();
        browser.log_in(ADMIN, PASSWORD).assert_success();
        assert_eq!(finish(&mut browser, wrong), "INVALID_TOTP_CODE");
    }
    let mut browser = world.browser();
    browser.log_in(ADMIN, PASSWORD).assert_success();
    let reply = browser.post("/api/auth/verify-2fa", &json!({ "totpCode": right }));
    assert_eq!(reply.status, 429, "a new login does not start over");
}

#[test]
fn someone_who_enters_wrong_codes_is_noticed_until_the_password_changes() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    TwoFactor::enable(&world, &mut admin);
    let warnings = |browser: &mut Browser| browser.get("/api/me/warnings").json();
    assert_eq!(warnings(&mut admin), json!({ "wrongCodes": 0 }));
    let mut thief = world.browser();
    thief.log_in(ADMIN, PASSWORD).assert_success();
    for _ in 0..2 {
        assert_eq!(finish(&mut thief, "000000"), "INVALID_TOTP_CODE");
    }
    assert_eq!(warnings(&mut admin), json!({ "wrongCodes": 2 }));
    let mut owner = world.signed_in(OWNER);
    assert_eq!(warnings(&mut owner), json!({ "wrongCodes": 0 }));

    world.wait(SignedDuration::from_secs(1));
    let change = json!({
        "currentPassword": PASSWORD,
        "newPassword": "another long password",
        "confirmPassword": "another long password",
    });
    admin.post("/api/me/password", &change).assert_success();
    assert_eq!(warnings(&mut admin), json!({ "wrongCodes": 0 }));
}

#[test]
fn unfinished_logins_expire_and_can_be_cancelled() {
    let world = World::new();
    let app = TwoFactor::enable(&world, &mut world.signed_in(ADMIN));
    let mut browser = world.browser();
    browser.log_in(ADMIN, PASSWORD).assert_success();
    world.wait(SignedDuration::from_mins(6));
    assert_eq!(finish(&mut browser, &app.code()), "PENDING_LOGIN_EXPIRED");

    browser.log_in(ADMIN, PASSWORD).assert_success();
    let mut other_tab = browser.clone();
    browser
        .post("/api/auth/cancel", &json!({}))
        .assert_success();
    let reply = other_tab.get("/api/auth/pending");
    reply.assert_refused(401, "No pending authentication");
}

#[test]
fn a_changed_password_ends_other_sessions() {
    let world = World::new();
    let mut owner = world.signed_in(OWNER);
    let mut thief = world.signed_in(OWNER);
    let change = |current: &str| {
        json!({
            "currentPassword": current,
            "newPassword": NEW_PASSWORD,
            "confirmPassword": NEW_PASSWORD,
        })
    };
    let reply = thief.post("/api/me/password", &change(WRONG));
    reply.assert_refused(400, "Invalid password");
    owner
        .post("/api/me/password", &change(PASSWORD))
        .assert_success();
    assert!(is_signed_in(&mut owner));
    assert!(!is_signed_in(&mut thief));
    let reply = thief.log_in(OWNER, PASSWORD);
    reply.assert_refused(401, "Invalid username or password");
    thief.log_in(OWNER, NEW_PASSWORD).assert_success();
}

#[test]
fn a_changed_password_stops_unfinished_logins() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let app = TwoFactor::enable(&world, &mut admin);
    let mut thief = world.browser();
    thief.log_in(ADMIN, PASSWORD).assert_success();
    let change = json!({
        "currentPassword": PASSWORD,
        "newPassword": NEW_PASSWORD,
        "confirmPassword": NEW_PASSWORD,
    });
    admin.post("/api/me/password", &change).assert_success();
    world.wait(HALF_MINUTE);
    assert_eq!(finish(&mut thief, &app.code()), "INVALID_TOTP_CODE");
    assert!(!is_signed_in(&mut thief));
}

#[test]
fn a_stolen_session_cannot_guess_the_password() {
    let world = World::new();
    let mut thief = world.signed_in(ADMIN);
    TwoFactor::enable(&world, &mut thief);
    let guess = json!({ "type": "delete", "currentPassword": WRONG });
    for _ in 0..5 {
        thief
            .post("/api/me/totp", &guess)
            .assert_refused(400, "Invalid password");
    }
    assert_eq!(thief.post("/api/me/totp", &guess).status, 429);
}

#[test]
fn an_enabled_second_factor_cannot_be_replaced_without_the_password() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    TwoFactor::enable(&world, &mut admin);
    let reply = admin.post("/api/me/totp", &json!({ "type": "setup" }));
    reply.assert_refused(409, "TOTP is already enabled");
    let disable = json!({ "type": "delete", "currentPassword": PASSWORD });
    admin.post("/api/me/totp", &disable).assert_success();
    assert_eq!(
        world.browser().log_in(ADMIN, PASSWORD).json()["status"],
        "success"
    );
}

#[test]
fn people_see_and_end_only_their_own_sessions() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let mut owner = world.signed_in(OWNER);
    let mut elsewhere = world.signed_in(OWNER);
    let sessions = owner.get("/api/me/sessions").json();
    assert_eq!(sessions.as_array().unwrap().len(), 2);
    let ids: Vec<_> = sessions
        .as_array()
        .unwrap()
        .iter()
        .map(|session| session["id"].as_i64().unwrap())
        .collect();
    for id in &ids {
        let reply = admin.delete(&format!("/api/me/sessions/{id}"));
        reply.assert_refused(404, "Session not found");
    }
    owner.delete("/api/me/sessions").assert_success();
    assert!(is_signed_in(&mut owner) && is_signed_in(&mut admin));
    assert!(!is_signed_in(&mut elsewhere));
    let current = owner.get("/api/me/sessions").json()[0]["id"].clone();
    owner
        .delete(&format!("/api/me/sessions/{current}"))
        .assert_success();
    assert!(!is_signed_in(&mut owner));
}

#[test]
fn password_login_can_be_switched_off() {
    let world = World::with(&[("DISABLE_PASSWORD_AUTH", "true")]);
    let message = "Password authentication is disabled";
    let mut browser = world.browser();
    browser.log_in(ADMIN, PASSWORD).assert_refused(403, message);
    basic(&mut browser, &format!("{ADMIN}:{PASSWORD}"));
    browser.get("/api/client").assert_refused(403, message);
}

/// Fails as often as the panel allows, for this long.
fn keep_failing(world: &World, browser: &mut Browser, username: &str, seconds: usize) {
    for _ in 0..seconds {
        browser.log_in(username, WRONG);
        world.wait(SignedDuration::from_secs(1));
    }
}

#[test]
fn strangers_cannot_slow_down_a_browser_that_is_known() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let mut attacker = world.browser();
    keep_failing(&world, &mut attacker, ADMIN, 60);
    assert_eq!(attacker.log_in(ADMIN, WRONG).status, 429);
    let mut new_browser = world.browser();
    assert_eq!(new_browser.log_in(ADMIN, PASSWORD).status, 429);
    admin.log_in(ADMIN, PASSWORD).assert_success();

    // It is only known to the user who signed in with it.
    attacker.cookies = admin.cookies;
    assert_eq!(attacker.log_in(OWNER, PASSWORD).status, 429);
    failures(&mut attacker, ADMIN, 5);
    assert_eq!(attacker.log_in(ADMIN, PASSWORD).status, 429);
}

#[test]
fn whoever_knows_the_password_cannot_block_the_second_factor() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let app = TwoFactor::enable(&world, &mut admin);
    world.wait(HALF_MINUTE);
    let mut attacker = world.browser();
    attacker.address = "203.0.113.66".parse().unwrap();
    attacker.log_in(ADMIN, PASSWORD).assert_success();
    for _ in 0..5 {
        finish(&mut attacker, "000000");
    }
    let guess = json!({ "totpCode": "000000" });
    assert_eq!(attacker.post("/api/auth/verify-2fa", &guess).status, 429);
    admin.log_in(ADMIN, PASSWORD).assert_success();
    assert_eq!(finish(&mut admin, &app.code()), "success");
}

#[test]
fn the_password_brings_no_more_guesses_at_the_second_factor() {
    let world = World::new();
    let mut browser = world.signed_in(ADMIN);
    let app = TwoFactor::enable(&world, &mut browser);
    world.wait(HALF_MINUTE);
    for wrong_codes in [3, 2] {
        browser.log_in(ADMIN, PASSWORD).assert_success();
        for _ in 0..wrong_codes {
            assert_eq!(finish(&mut browser, "000000"), "INVALID_TOTP_CODE");
        }
    }
    browser.log_in(ADMIN, PASSWORD).assert_success();
    let right = json!({ "totpCode": app.code() });
    assert_eq!(browser.post("/api/auth/verify-2fa", &right).status, 429);
    world.wait(SignedDuration::from_secs(1));
    assert_eq!(finish(&mut browser, &app.code()), "success");
}

const FORGET_LATEST_BROWSER: &str =
    "DELETE FROM panel_known_devices WHERE id = (SELECT max(id) FROM panel_known_devices)";

#[test]
fn a_new_browser_does_not_inherit_wrong_passwords() {
    let world = World::new();
    failures(&mut world.signed_in(ADMIN), ADMIN, 5);
    world.edit_database(FORGET_LATEST_BROWSER);
    failures(&mut world.signed_in(ADMIN), ADMIN, 5);
}

#[test]
fn a_new_browser_does_not_inherit_wrong_codes() {
    let world = World::new();
    let app = TwoFactor::enable(&world, &mut world.signed_in(ADMIN));
    let fail_in_new_browser = || {
        world.wait(HALF_MINUTE);
        let mut browser = world.browser();
        browser.log_in(ADMIN, PASSWORD).assert_success();
        assert_eq!(finish(&mut browser, &app.code()), "success");
        browser.log_in(ADMIN, PASSWORD).assert_success();
        for _ in 0..5 {
            assert_eq!(finish(&mut browser, "000000"), "INVALID_TOTP_CODE");
        }
    };
    fail_in_new_browser();
    world.edit_database(FORGET_LATEST_BROWSER);
    fail_in_new_browser();
}

#[test]
fn strangers_cannot_take_all_places_of_a_known_browser() {
    let world = World::new();
    let mut known = world.signed_in(ADMIN);
    let passwords = &world.panel.passwords;
    let is_over = AtomicBool::new(false);
    thread::scope(|scope| {
        for number in 0..30 {
            let stranger = Applicant::stranger(IpAddr::from([192, 0, 2, number]));
            let is_over = &is_over;
            scope.spawn(move || {
                while !is_over.load(Ordering::Relaxed) {
                    let turn = passwords.take_turn(stranger);
                    thread::sleep(Duration::from_millis(5));
                    drop(turn);
                }
            });
        }
        let of_known_browser: Vec<_> = (0..20)
            .map(|_| known.log_in(ADMIN, PASSWORD).status)
            .collect();
        let mut of_strangers = (0..20).map(|_| world.browser().log_in(ADMIN, PASSWORD).status);
        let is_crowded = of_strangers.any(|status| status == StatusCode::SERVICE_UNAVAILABLE);
        is_over.store(true, Ordering::Relaxed);
        assert_eq!(of_known_browser, [StatusCode::OK; 20]);
        assert!(is_crowded, "a new browser waits with the strangers");
    });
}

#[test]
fn a_password_is_not_changed_if_the_account_changed_meanwhile() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let somebody = Applicant::stranger(IpAddr::from([192, 0, 2, 1]));
    let turns = [(); 2].map(|()| world.panel.passwords.take_turn(somebody).unwrap());
    let reply = thread::scope(|scope| {
        let change = scope.spawn(|| {
            let change = json!({
                "currentPassword": PASSWORD,
                "newPassword": NEW_PASSWORD,
                "confirmPassword": NEW_PASSWORD,
            });
            admin.post("/api/me/password", &change)
        });
        // Until it waits for the calculation.
        thread::sleep(Duration::from_millis(500));
        world.edit_database("UPDATE users_table SET totp_verified = 1 WHERE username = 'admin'");
        drop(turns);
        change.join().unwrap()
    });
    reply.assert_refused(409, "The account has changed. Refresh and try again.");
}

#[test]
fn an_own_account_does_not_help_to_guess_another_password() {
    let world = World::new();
    let mut attacker = world.browser();
    failures(&mut attacker, "somebody", 4);
    attacker.log_in(OWNER, PASSWORD).assert_success();
    failures(&mut attacker, "somebody", 1);
    assert_eq!(attacker.log_in("somebody", WRONG).status, 429);
}

#[test]
fn an_outdated_metrics_password_keeps_nobody_out() {
    let world = World::new();
    world.edit_database(
        "UPDATE general_table SET metrics_prometheus = 1, metrics_password = 'unusable'",
    );
    let mut monitoring = world.browser();
    let token = "Bearer outdated".parse().unwrap();
    monitoring.headers.insert(header::AUTHORIZATION, token);
    let mut statuses = (0..6).map(|_| monitoring.get("/metrics/prometheus").status);
    assert!(statuses.any(|status| status == 429));
    world.signed_in(ADMIN);
}

#[test]
fn a_flood_of_failures_cannot_hide_an_attack() {
    let world = World::new();
    failures(&mut world.browser(), ADMIN, 2);
    let mut flood = world.browser();
    flood.address = "203.0.113.66".parse().unwrap();
    let malformed = "Basic x".parse().unwrap();
    flood.headers.insert(header::AUTHORIZATION, malformed);
    let mut statuses = (0..50).map(|_| flood.get("/api/client").status);
    assert!(statuses.any(|status| status == 429));
    let mut admin = world.signed_in(ADMIN);
    let events = admin.get("/api/admin/security-events").json();
    let failures = events.as_array().unwrap().iter();
    let failures = failures.filter(|event| event["isFailure"] == true);
    let failures: Vec<_> = failures
        .map(|event| (&event["type"], &event["times"]))
        .collect();
    assert_eq!(
        failures,
        [
            (&json!("basic"), &json!(5)),
            (&json!("password"), &json!(2))
        ]
    );
}

#[test]
fn effortless_failures_do_not_keep_the_disk_busy() {
    let world = World::new();
    let fail_from_many_networks = || {
        for number in 0..50 {
            let mut stranger = world.browser();
            stranger.address = format!("2001:db8:0:{number}::1").parse().unwrap();
            let malformed = "Basic x".parse().unwrap();
            stranger.headers.insert(header::AUTHORIZATION, malformed);
            assert_eq!(stranger.get("/api/client").status, 400);
            assert_eq!(stranger.get("/cnf/guess").status, 404);
        }
    };
    let mut admin = world.signed_in(ADMIN);
    let mut saved = |kind: &str| {
        let events = admin.get("/api/admin/security-events").json();
        let events = events.as_array().unwrap().iter();
        events.filter(|event| event["type"] == kind).count()
    };
    fail_from_many_networks();
    assert_eq!((saved("basic"), saved("one-time-link")), (20, 20));
    world.wait(SignedDuration::from_mins(1));
    failures(&mut world.browser(), ADMIN, 1);
    fail_from_many_networks();
    assert_eq!(saved("password"), 1);
    assert_eq!(saved("basic"), 20, "the same ones, counted again");
}

#[test]
fn a_stolen_session_cannot_prepare_a_way_back() {
    let world = World::new();
    let mut stolen = world.signed_in(ADMIN);
    world.wait(SignedDuration::from_mins(10));
    let refused = "Confirm your password first";
    let profile = json!({ "name": "Admin", "email": "thief@example.org" });
    stolen
        .post("/api/me", &profile)
        .assert_refused(403, refused);
    let setup = json!({ "type": "setup" });
    stolen
        .post("/api/me/totp", &setup)
        .assert_refused(403, refused);
    let enable = json!({ "type": "create", "code": "000000" });
    stolen
        .post("/api/me/totp", &enable)
        .assert_refused(403, refused);
    let hooks = json!({ "preUp": "", "postUp": "id", "preDown": "", "postDown": "" });
    let reply = stolen.post("/api/admin/hooks", &hooks);
    reply.assert_refused(403, refused);
    let same_address = json!({ "name": "Renamed", "email": "admin@example.test" });
    stolen.post("/api/me", &same_address).assert_success();

    let wrong = json!({ "currentPassword": WRONG });
    let reply = stolen.post("/api/me/confirm", &wrong);
    reply.assert_refused(400, "Invalid password");
    stolen
        .post("/api/me", &profile)
        .assert_refused(403, refused);
    let right = json!({ "currentPassword": PASSWORD });
    stolen.post("/api/me/confirm", &right).assert_success();
    stolen.post("/api/me", &profile).assert_success();
}

#[test]
fn a_changed_password_makes_other_browsers_unknown() {
    let world = World::new();
    let mut admin = world.signed_in(ADMIN);
    let mut thief = world.signed_in(ADMIN);
    let change = json!({
        "currentPassword": PASSWORD,
        "newPassword": NEW_PASSWORD,
        "confirmPassword": NEW_PASSWORD,
    });
    admin.post("/api/me/password", &change).assert_success();
    keep_failing(&world, &mut world.browser(), ADMIN, 60);
    assert_eq!(thief.log_in(ADMIN, NEW_PASSWORD).status, 429);
    admin.log_in(ADMIN, NEW_PASSWORD).assert_success();
}
