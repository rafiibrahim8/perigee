use std::collections::HashMap;

use axum::http::HeaderValue;
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use jiff::SignedDuration;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::world::{ADMIN, Browser, FakeInternet, OWNER, Reply, World};

const ISSUER: &str = "https://login.example.test";
const CLIENT: &str = "our client id";
const CLIENT_SECRET: &str = "a client secret that is long enough for HS256";
/// Made for these tests only.
const PROVIDER_KEY: &[u8] = include_bytes!("provider-key.der");
const MODULUS: &str = include_str!("provider-key.modulus");

/// A test changes one detail of an otherwise correct token.
type Change = fn(&mut Value);

const OIDC: [(&str, &str); 4] = [
    ("OAUTH_PROVIDERS", "oidc"),
    ("OAUTH_OIDC_SERVER", ISSUER),
    ("OAUTH_OIDC_CLIENT_ID", CLIENT),
    ("OAUTH_OIDC_CLIENT_SECRET", CLIENT_SECRET),
];
const REGISTER: (&str, &str) = ("OAUTH_AUTO_REGISTER", "true");

/// An `OpenID Connect` provider where this person has an account.
struct Provider<'a> {
    internet: &'a FakeInternet,
    person: Value,
}

impl<'a> Provider<'a> {
    fn new(world: &'a World, email: &str) -> Self {
        let internet = &world.internet;
        let configuration = json!({
            "issuer": ISSUER,
            "authorization_endpoint": format!("{ISSUER}/authorize"),
            "token_endpoint": format!("{ISSUER}/token"),
            "userinfo_endpoint": format!("{ISSUER}/me"),
            "jwks_uri": format!("{ISSUER}/keys"),
        });
        let address = format!("{ISSUER}/.well-known/openid-configuration");
        internet.publish(&address, configuration);
        let key = json!({ "kty": "RSA", "kid": "1", "use": "sig", "n": MODULUS, "e": "AQAB" });
        internet.publish(&format!("{ISSUER}/keys"), json!({ "keys": [key] }));
        let person = json!({
            "sub": "person-1",
            "email": email,
            "email_verified": true,
            "preferred_username": "someone",
            "name": "Some One",
        });
        Self { internet, person }
    }

    /// Lets the person agree, and returns to the panel.
    fn finish(
        &self,
        browser: &mut Browser,
        visit: &Visit,
        change: impl FnOnce(&mut Value),
    ) -> Reply {
        self.finish_signed(browser, visit, change, |claims| {
            let header = Header {
                kid: Some("1".to_owned()),
                ..Header::new(Algorithm::RS256)
            };
            encode(&header, claims, &EncodingKey::from_rsa_der(PROVIDER_KEY)).unwrap()
        })
    }

    fn finish_signed(
        &self,
        browser: &mut Browser,
        visit: &Visit,
        change: impl FnOnce(&mut Value),
        sign: impl FnOnce(&Value) -> String,
    ) -> Reply {
        let mut claims = json!({
            "iss": ISSUER,
            "aud": CLIENT,
            "sub": "person-1",
            "exp": "2026-12-24T10:05:00Z".parse::<jiff::Timestamp>().unwrap().as_second(),
            "nonce": visit.parameters["nonce"],
        });
        change(&mut claims);
        let tokens = json!({ "access_token": "access", "id_token": sign(&claims) });
        self.internet.publish(&format!("{ISSUER}/token"), tokens);
        self.internet
            .publish(&format!("{ISSUER}/me"), self.person.clone());
        browser.get(&visit.return_path("the code"))
    }
}

/// What the panel tells the provider when it sends a visitor there.
struct Visit {
    parameters: HashMap<String, String>,
}

impl Visit {
    fn start(browser: &mut Browser, path: &str) -> Self {
        let reply = browser.get(path);
        assert_eq!(reply.status, 302, "{}", reply.text());
        let (_, query) = reply.header("location").split_once('?').unwrap();
        let parameters = form_urlencoded::parse(query.as_bytes()).into_owned();
        Self {
            parameters: parameters.collect(),
        }
    }

    fn return_path(&self, code: &str) -> String {
        let back = &self.parameters["redirect_uri"];
        let path = back.strip_prefix("https://panel.example.test").unwrap();
        let mut query = form_urlencoded::Serializer::new(String::new());
        query.append_pair("code", code);
        query.append_pair("state", &self.parameters["state"]);
        format!("{path}?{}", query.finish())
    }
}

fn with_oidc(more: &[(&str, &str)]) -> World {
    let variables: Vec<_> = OIDC.iter().chain(more).copied().collect();
    World::with(&variables)
}

fn who_is(browser: &mut Browser) -> Value {
    browser.get("/api/session").json()["username"].clone()
}

#[test]
fn a_known_email_address_signs_in() {
    let world = with_oidc(&[]);
    let provider = Provider::new(&world, "owner@example.test");
    let mut browser = world.browser();
    let visit = Visit::start(&mut browser, "/api/auth/oidc");
    assert_eq!(visit.parameters["client_id"], CLIENT);
    assert_eq!(visit.parameters["scope"], "openid email profile");
    let reply = provider.finish(&mut browser, &visit, |_| {});
    assert_eq!(reply.header("location"), "/", "{}", reply.text());
    assert_eq!(who_is(&mut browser), OWNER);

    // The secret half of the challenge only reaches the provider directly.
    let questions = world.internet.questions();
    let exchange = questions
        .iter()
        .find_map(|question| question.form.as_ref())
        .unwrap();
    let (_, verifier) = exchange
        .iter()
        .find(|(name, _)| *name == "code_verifier")
        .unwrap();
    let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.expose()));
    assert_eq!(visit.parameters["code_challenge"], challenge);
    assert_eq!(visit.parameters["code_challenge_method"], "S256");
}

#[test]
fn only_an_honest_token_signs_in() {
    let world = with_oidc(&[]);
    let provider = Provider::new(&world, "owner@example.test");
    let lies: [(&str, Change); 7] = [
        ("issuer", |claims| {
            claims["iss"] = json!("https://evil.example.test");
        }),
        ("audience", |claims| claims["aud"] = json!("someone else")),
        ("shared audience", |claims| {
            claims["aud"] = json!([CLIENT, "someone else"]);
        }),
        ("party", |claims| claims["azp"] = json!("someone else")),
        ("nonce", |claims| claims["nonce"] = json!("another login")),
        ("age", |claims| claims["exp"] = json!(1_000_000_000)),
        ("person", |claims| claims["sub"] = json!("person-2")),
    ];
    for (number, (lie, change)) in lies.into_iter().enumerate() {
        let mut browser = world.browser();
        browser.address = format!("203.0.113.{number}").parse().unwrap();
        let visit = Visit::start(&mut browser, "/api/auth/oidc");
        let reply = provider.finish(&mut browser, &visit, change);
        assert_eq!(reply.status, 502, "{lie}");
        assert_eq!(who_is(&mut browser), Value::Null, "{lie}");
    }
}

#[test]
fn a_forged_signature_does_not_sign_in() {
    let world = with_oidc(&[]);
    let provider = Provider::new(&world, "owner@example.test");
    let attempt = |sign: fn(&Value) -> String| {
        let mut browser = world.browser();
        let visit = Visit::start(&mut browser, "/api/auth/oidc");
        let reply = provider.finish_signed(&mut browser, &visit, |_| {}, sign);
        reply.status.as_u16()
    };
    assert_eq!(attempt(with_client_secret), 302);
    assert_eq!(attempt(with_public_key_as_secret), 502);
    assert_eq!(attempt(unsigned), 502);
}

fn with_client_secret(claims: &Value) -> String {
    with_secret(claims, CLIENT_SECRET)
}

/// Everyone knows the public key, so it must never serve as a secret.
fn with_public_key_as_secret(claims: &Value) -> String {
    with_secret(claims, MODULUS)
}

fn with_secret(claims: &Value, secret: &str) -> String {
    let key = EncodingKey::from_secret(secret.as_bytes()).unwrap();
    encode(&Header::new(Algorithm::HS256), claims, &key).unwrap()
}

fn unsigned(claims: &Value) -> String {
    let part = |value: &Value| BASE64_URL_SAFE_NO_PAD.encode(value.to_string());
    format!("{}.{}.", part(&json!({ "alg": "none" })), part(claims))
}

#[test]
fn a_return_belongs_to_one_browser_and_one_attempt() {
    let world = with_oidc(&[]);
    let provider = Provider::new(&world, "owner@example.test");
    let mut browser = world.browser();
    let visit = Visit::start(&mut browser, "/api/auth/oidc");
    let reply = provider.finish(&mut world.browser(), &visit, |_| {});
    reply.assert_refused(400, "Missing OAuth State");

    let copy = browser.clone();
    provider.finish(&mut browser, &visit, |_| {});
    let reply = provider.finish(&mut copy.clone(), &visit, |_| {});
    reply.assert_refused(400, "Missing OAuth State");

    let mut browser = world.browser();
    let mut visit = Visit::start(&mut browser, "/api/auth/oidc");
    visit
        .parameters
        .insert("state".to_owned(), "guessed".to_owned());
    let reply = provider.finish(&mut browser, &visit, |_| {});
    reply.assert_refused(400, "Invalid OAuth State");

    let visit = Visit::start(&mut browser, "/api/auth/oidc");
    world.wait(SignedDuration::from_mins(6));
    let reply = provider.finish(&mut browser, &visit, |_| {});
    reply.assert_refused(400, "Missing OAuth State");
}

#[test]
fn email_addresses_must_be_verified_and_allowed() {
    let world = with_oidc(&[("OAUTH_ALLOWED_DOMAINS", "example.org")]);
    let mut provider = Provider::new(&world, "owner@example.test");
    let try_it = |provider: &Provider| {
        let mut browser = world.browser();
        let visit = Visit::start(&mut browser, "/api/auth/oidc");
        provider.finish(&mut browser, &visit, |_| {})
    };
    try_it(&provider).assert_refused(401, "Email domain not allowed");
    for unverified in [json!(false), json!(null), json!("false")] {
        provider.person["email_verified"] = unverified;
        try_it(&provider).assert_refused(401, "Email is not verified");
    }
}

#[test]
fn strangers_only_get_an_account_if_that_is_allowed() {
    let sign_in = |world: &World| {
        let provider = Provider::new(world, "stranger@example.org");
        let mut browser = world.browser();
        let visit = Visit::start(&mut browser, "/api/auth/oidc");
        let reply = provider.finish(&mut browser, &visit, |_| {});
        (reply, browser.get("/api/session").json())
    };
    let (reply, _) = sign_in(&with_oidc(&[]));
    reply.assert_refused(401, "Auto registration is disabled");
    let (_, session) = sign_in(&with_oidc(&[REGISTER]));
    assert_eq!(
        (&session["username"], &session["role"]),
        (&json!("someone"), &json!(1))
    );
    let as_client = ("OAUTH_AUTO_REGISTER_ROLE", "client");
    let (_, session) = sign_in(&with_oidc(&[REGISTER, as_client]));
    assert_eq!(session["role"], 2);
    let variables: Vec<_> = OIDC.iter().chain(&[REGISTER]).copied().collect();
    let (reply, _) = sign_in(&World::before_setup(&variables));
    reply.assert_refused(401, "Auto registration is disabled");
}

#[test]
fn an_account_is_linked_to_whoever_started_it() {
    let world = with_oidc(&[]);
    let provider = Provider::new(&world, "private@example.org");
    let mut admin = world.signed_in(ADMIN);
    let visit = Visit::start(&mut admin, "/api/auth/oidc?link=true");
    let mut owner = world.signed_in(OWNER);
    owner.cookies.extend(
        admin
            .cookies
            .clone()
            .into_iter()
            .filter(|(name, _)| name.ends_with("oauth")),
    );
    let reply = provider.finish(&mut owner, &visit, |_| {});
    reply.assert_refused(400, "Invalid OAuth State");

    let visit = Visit::start(&mut admin, "/api/auth/oidc?link=true");
    let reply = provider.finish(&mut admin, &visit, |_| {});
    assert_eq!(reply.header("location"), "/me", "{}", reply.text());
    let mut browser = world.browser();
    let visit = Visit::start(&mut browser, "/api/auth/oidc");
    provider.finish(&mut browser, &visit, |_| {});
    assert_eq!(
        who_is(&mut browser),
        ADMIN,
        "found by account, not by email"
    );

    admin.post("/api/auth/unlink", &json!({})).assert_success();
    assert_eq!(
        admin.get("/api/session").json()["oauthProvider"],
        Value::Null
    );
}

#[test]
fn an_email_address_does_not_open_an_account_that_is_linked_or_disabled() {
    let world = with_oidc(&[]);
    let sign_in_as = |person: &str| {
        let mut provider = Provider::new(&world, "owner@example.test");
        provider.person["sub"] = json!(person);
        let mut browser = world.browser();
        let visit = Visit::start(&mut browser, "/api/auth/oidc");
        provider.finish(&mut browser, &visit, |claims| claims["sub"] = json!(person))
    };
    world.edit_database("UPDATE users_table SET enabled = 0 WHERE email = 'owner@example.test'");
    sign_in_as("person-1").assert_refused(401, "User disabled");
    world.edit_database("UPDATE users_table SET enabled = 1 WHERE email = 'owner@example.test'");
    let reply = sign_in_as("person-2");
    assert_eq!(reply.header("location"), "/", "person 1 was not linked");
    let reason = "User already linked with different account or provider";
    sign_in_as("person-1").assert_refused(401, reason);
}

#[test]
fn an_account_of_the_provider_belongs_to_one_user() {
    let world = with_oidc(&[]);
    let provider = Provider::new(&world, "private@example.org");
    let link = |username: &str| {
        let mut browser = world.signed_in(username);
        let visit = Visit::start(&mut browser, "/api/auth/oidc?link=true");
        provider.finish(&mut browser, &visit, |_| {})
    };
    assert_eq!(link(ADMIN).header("location"), "/me");
    link(OWNER).assert_refused(409, "OAuth account already linked with another user");
}

#[test]
fn the_answer_of_another_provider_is_refused() {
    let world = with_oidc(&[]);
    Provider::new(&world, "owner@example.test");
    let mut browser = world.browser();
    let visit = Visit::start(&mut browser, "/api/auth/oidc");
    let path = visit.return_path("the code");
    browser
        .get(&format!("{path}&iss=https://evil.example.test"))
        .assert_refused(400, "Unexpected OAuth provider");
}

#[test]
fn other_websites_cannot_start_linking() {
    let world = with_oidc(&[]);
    Provider::new(&world, "private@example.org");
    let mut admin = world.signed_in(ADMIN);
    for (origin, status) in [
        ("cross-site", 403),
        ("same-site", 403),
        ("same-origin", 302),
    ] {
        let origin = HeaderValue::from_static(origin);
        admin.headers.insert("sec-fetch-site", origin);
        assert_eq!(admin.get("/api/auth/oidc?link=true").status, status);
    }
    admin
        .headers
        .insert("sec-fetch-site", HeaderValue::from_static("cross-site"));
    assert_eq!(admin.get("/api/auth/oidc").status, 302, "signing in may");
}

#[test]
fn the_only_way_to_sign_in_cannot_be_removed() {
    let world = with_oidc(&[REGISTER]);
    let provider = Provider::new(&world, "stranger@example.org");
    let mut browser = world.browser();
    let visit = Visit::start(&mut browser, "/api/auth/oidc");
    provider.finish(&mut browser, &visit, |_| {});
    let reply = browser.post("/api/auth/unlink", &json!({}));
    reply.assert_refused(409, "Password login not enabled");
    assert_eq!(browser.get("/api/session").json()["oauthProvider"], "oidc");
}

#[test]
fn a_provider_must_be_who_it_should_be() {
    let world = with_oidc(&[]);
    Provider::new(&world, "owner@example.test");
    let address = format!("{ISSUER}/.well-known/openid-configuration");
    let publish = |field: &str, value: &str| {
        let mut configuration = json!({
            "issuer": ISSUER,
            "authorization_endpoint": format!("{ISSUER}/authorize"),
            "token_endpoint": format!("{ISSUER}/token"),
            "userinfo_endpoint": format!("{ISSUER}/me"),
            "jwks_uri": format!("{ISSUER}/keys"),
        });
        configuration[field] = json!(value);
        world.internet.publish(&address, configuration);
        world.wait(SignedDuration::from_mins(1));
        world.browser().get("/api/auth/oidc").status.as_u16()
    };
    assert_eq!(publish("issuer", ISSUER), 302);
    assert_eq!(publish("issuer", "https://evil.example.test"), 502);
    assert_eq!(
        publish("token_endpoint", "http://login.example.test/token"),
        502
    );
    let mut browser = world.browser();
    let reply = browser.get("/api/auth/github");
    reply.assert_refused(403, "Provider is not enabled");
    let reply = browser.get("/api/auth/facebook");
    reply.assert_refused(400, "Invalid provider");
}

const GITHUB: [(&str, &str); 3] = [
    ("OAUTH_PROVIDERS", "github"),
    ("OAUTH_GITHUB_CLIENT_ID", CLIENT),
    ("OAUTH_GITHUB_CLIENT_SECRET", CLIENT_SECRET),
];

#[test]
fn github_only_vouches_for_verified_addresses() {
    let world = World::with(&GITHUB);
    let sign_in = |emails: Value| {
        let publish = |address: &str, answer| world.internet.publish(address, answer);
        let token = "https://github.com/login/oauth/access_token";
        publish(token, json!({ "access_token": "access" }));
        let user = json!({ "id": 7, "login": "x", "email": "owner@example.test" });
        publish("https://api.github.com/user", user);
        publish("https://api.github.com/user/emails", emails);
        let mut browser = world.browser();
        let visit = Visit::start(&mut browser, "/api/auth/github");
        let reply = browser.get(&visit.return_path("code"));
        (reply, who_is(&mut browser))
    };
    let email = |address: &str, primary: bool, verified: bool| json!({ "email": address, "primary": primary, "verified": verified });
    let (reply, _) = sign_in(json!([email("owner@example.test", true, false)]));
    reply.assert_refused(401, "Email is not verified");
    let public_is_unverified = json!([
        email("owner@example.test", false, false),
        email("admin@example.test", true, true),
    ]);
    let (_, username) = sign_in(public_is_unverified);
    assert_eq!(username, ADMIN);
}

#[test]
fn a_stolen_session_cannot_link_another_account() {
    let world = with_oidc(&[REGISTER]);
    let provider = Provider::new(&world, "stranger@example.org");
    let mut admin = world.signed_in(ADMIN);
    let mut newcomer = world.browser();
    let visit = Visit::start(&mut newcomer, "/api/auth/oidc");
    provider.finish(&mut newcomer, &visit, |_| {});
    world.wait(SignedDuration::from_mins(10));
    let reply = admin.get("/api/auth/oidc?link=true");
    reply.assert_refused(403, "Confirm your password first");

    // Without a password, only the provider can confirm who it is.
    let first_password = json!({
        "currentPassword": null, "newPassword": "a new password", "confirmPassword": "a new password",
    });
    let reply = newcomer.post("/api/me/password", &first_password);
    reply.assert_refused(403, "Sign in again first");
    let visit = Visit::start(&mut newcomer, "/api/auth/oidc");
    let in_an_hour = world.panel.now().as_second() + 3600;
    provider.finish(&mut newcomer, &visit, |claims| {
        claims["exp"] = json!(in_an_hour);
    });
    let reply = newcomer.post("/api/me/password", &first_password);
    reply.assert_success();
}

#[test]
fn strangers_cannot_push_out_the_visits_of_others() {
    let world = with_oidc(&[]);
    let provider = Provider::new(&world, "owner@example.test");
    let mut browser = world.browser();
    let visit = Visit::start(&mut browser, "/api/auth/oidc");
    for _ in 0..1100 {
        Visit::start(&mut world.browser(), "/api/auth/oidc");
    }
    provider.finish(&mut browser, &visit, |_| {});
    assert_eq!(who_is(&mut browser), OWNER);
}

#[test]
fn a_slow_provider_is_asked_once_and_by_a_few() {
    let world = with_oidc(&[]);
    let _provider = Provider::new(&world, "owner@example.test");
    *world.internet.delay.lock().unwrap() = std::time::Duration::from_millis(500);
    let statuses: Vec<_> = std::thread::scope(|scope| {
        let visit = || world.browser().get("/api/auth/oidc").status.as_u16();
        let visits: Vec<_> = (0..40).map(|_| scope.spawn(visit)).collect();
        visits
            .into_iter()
            .map(|visit| visit.join().unwrap())
            .collect()
    });
    assert_eq!(world.internet.questions().len(), 1);
    assert!(
        statuses.contains(&302) && statuses.contains(&503),
        "{statuses:?}"
    );
}

#[test]
fn invented_codes_keep_nobody_else_from_signing_in() {
    let world = with_oidc(&[]);
    let provider = Provider::new(&world, "owner@example.test");
    let return_with_invented_code = |address: &str| {
        let mut stranger = world.browser();
        stranger.address = address.parse().unwrap();
        let visit = Visit::start(&mut stranger, "/api/auth/oidc");
        let reply = stranger.get(&visit.return_path("invented"));
        reply.status.as_u16()
    };
    // Afterwards, only the exchange of codes is slow.
    return_with_invented_code("203.0.113.1");
    let slow = std::time::Duration::from_millis(300);
    *world.internet.delay.lock().unwrap() = slow;
    let statuses: Vec<_> = std::thread::scope(|scope| {
        // One customer has many networks, and so many addresses.
        let flood = |number| return_with_invented_code(&format!("2001:db8:1:{number}::1"));
        let returns: Vec<_> = (0..8)
            .map(|number| scope.spawn(move || flood(number)))
            .collect();
        std::thread::sleep(slow / 3);
        let mut browser = world.browser();
        let visit = Visit::start(&mut browser, "/api/auth/oidc");
        provider.finish(&mut browser, &visit, |_| {});
        assert_eq!(who_is(&mut browser), OWNER);
        returns
            .into_iter()
            .map(|visit| visit.join().unwrap())
            .collect()
    });
    let refused = statuses.iter().filter(|status| **status == 503);
    assert_eq!(refused.count(), 6, "{statuses:?}");

    *world.internet.delay.lock().unwrap() = std::time::Duration::ZERO;
    let mut statuses =
        (10..16).map(|number| return_with_invented_code(&format!("2001:db8:1:{number}::1")));
    assert!(statuses.any(|status| status == 429));
}
