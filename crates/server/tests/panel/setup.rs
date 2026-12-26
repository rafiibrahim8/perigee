use perigee_net::Scope;
use serde_json::{Value, json};

use super::world::{ADMIN, Browser, PASSWORD, World};

fn account(username: &str) -> Value {
    json!({ "username": username, "password": PASSWORD, "confirmPassword": PASSWORD })
}

fn first_administrator(world: &World) -> Browser<'_> {
    let mut browser = world.browser();
    browser
        .post("/api/setup/2", &account(ADMIN))
        .assert_success();
    browser.log_in(ADMIN, PASSWORD).assert_success();
    browser
}

#[test]
fn the_setup_happens_step_by_step_and_once() {
    let world = World::before_setup(&[]);
    let mut browser = world.browser();
    let status = |browser: &mut Browser| browser.get("/api/setup/status").json();
    assert_eq!(status(&mut browser), json!({ "step": 1, "done": false }));
    assert_eq!(browser.get("/metrics/json").header("location"), "/setup/1");

    let mut admin = first_administrator(&world);
    assert_eq!(status(&mut browser), json!({ "step": 3, "done": false }));
    let reply = browser.post("/api/setup/2", &account("intruder"));
    reply.assert_refused(400, "Invalid step");
    let endpoint = json!({ "host": "vpn.example.test", "port": 51999 });
    let reply = browser.post("/api/setup/4", &endpoint);
    reply.assert_refused(401, "Not authenticated");

    let hosts = admin.get("/api/setup/4").json();
    assert_eq!(
        hosts[0],
        json!({ "value": "192.0.2.80", "label": "IPv4 - Public" })
    );
    admin.post("/api/setup/4", &endpoint).assert_success();
    assert_eq!(status(&mut browser), json!({ "step": 0, "done": true }));
    let (saved, scope) = world.tunnel.applied().pop().unwrap();
    assert_eq!((saved.interface.port, scope), (51999, Scope::Restart));

    for path in ["/api/setup/2", "/api/setup/4", "/api/setup/migrate"] {
        let reply = admin.post(path, &account("intruder"));
        reply.assert_refused(400, "Invalid state");
    }
}

/// Hashing the password takes long enough for both to pass the first check.
#[test]
fn only_one_of_two_simultaneous_setups_succeeds() {
    let world = World::before_setup(&[]);
    let create = |username: &'static str| {
        let world = &world;
        move || {
            world
                .browser()
                .post("/api/setup/2", &account(username))
                .status
        }
    };
    let statuses = std::thread::scope(|scope| {
        let both = [scope.spawn(create(ADMIN)), scope.spawn(create("intruder"))];
        both.map(|attempt| attempt.join().unwrap().as_u16())
    });
    assert!(
        statuses == [200, 400] || statuses == [400, 200],
        "{statuses:?}"
    );
    let count = world.panel.read(|tables| tables.users().count()).unwrap();
    assert_eq!(count, 1);
}

const SERVER_KEY: &str = "GAWzZl5/fTWJ1mZIjFUcOPzGdfn4j2aVEJZFdQP5QWM=";
const CLIENT_KEY: &str = "SEKJBHWzTqBNTlpM9mOcUPNIOK2AAKvAJcE6Bv8/yFk=";

fn backup(change: impl FnOnce(&mut Value)) -> Value {
    use perigee::security::keys::public_key_of;
    use perigee_core::secret::Secret;
    let public = |key: &str| public_key_of(&Secret::new(key)).unwrap();
    let mut backup = json!({
        "server": {
            "privateKey": SERVER_KEY,
            "publicKey": public(SERVER_KEY),
            "address": "10.9.0.1",
        },
        "clients": {
            "a": {
                "name": "Old phone",
                "address": "10.9.0.7",
                "privateKey": CLIENT_KEY,
                "publicKey": public(CLIENT_KEY),
                "preSharedKey": CLIENT_KEY,
                "createdAt": "2024-01-01T00:00:00.000Z",
                "updatedAt": "2024-01-01T00:00:00.000Z",
                "enabled": false,
            },
        },
    });
    change(&mut backup);
    json!({ "file": backup.to_string() })
}

#[test]
fn a_backup_of_version_14_is_taken_over() {
    let world = World::before_setup(&[]);
    let mut admin = first_administrator(&world);
    admin
        .post("/api/setup/migrate", &backup(|_| {}))
        .assert_success();
    let client = admin.get("/api/client/1").json();
    assert_eq!(client["name"], "Old phone");
    assert_eq!(client["ipv4Address"], "10.9.0.7");
    assert_eq!(client["enabled"], false);
    let interface = admin.get("/api/admin/interface").json();
    assert_eq!(interface["ipv4Cidr"], "10.9.0.1/24");
    assert_eq!(interface["restartRequired"], false);
    let configuration = admin.get("/api/client/1/configuration").text();
    assert!(configuration.contains(CLIENT_KEY));
}

#[test]
fn a_backup_keeps_missing_keys_and_the_end_of_access() {
    let world = World::before_setup(&[]);
    let mut admin = first_administrator(&world);
    let backup = backup(|backup| {
        let client = &mut backup["clients"]["a"];
        client["privateKey"] = json!(null);
        client["preSharedKey"] = json!(null);
        client["enabled"] = json!(true);
        client["expiredAt"] = json!("2026-12-24T00:00:00.000Z");
    });
    admin.post("/api/setup/migrate", &backup).assert_success();
    let client = admin.get("/api/client/1").json();
    assert_eq!(client["expiresAt"], "2026-12-24T00:00:00.000Z");
    world.panel.maintain().unwrap();
    assert_eq!(admin.get("/api/client/1").json()["enabled"], false);
}

type Change = fn(&mut Value);

#[test]
fn an_inconsistent_backup_changes_nothing() {
    let world = World::before_setup(&[]);
    let mut admin = first_administrator(&world);
    let before = admin.get("/api/admin/interface").json();
    let cases: [(&str, Change); 5] = [
        ("Key pair mismatch at server.publicKey", |backup| {
            backup["server"]["privateKey"] = json!(CLIENT_KEY);
        }),
        ("Key pair mismatch at clients.0.publicKey", |backup| {
            backup["clients"]["a"]["privateKey"] = json!(SERVER_KEY);
        }),
        ("Unusable peer address at clients.0.address", |backup| {
            backup["clients"]["a"]["address"] = json!("10.9.0.1");
        }),
        ("Duplicate address at clients.1.address", |backup| {
            backup["clients"]["b"] = backup["clients"]["a"].clone();
        }),
        ("Duplicate public key at clients.1.publicKey", |backup| {
            backup["clients"]["b"] = backup["clients"]["a"].clone();
            backup["clients"]["b"]["address"] = json!("10.9.0.8");
        }),
    ];
    for (message, change) in cases {
        let reply = admin.post("/api/setup/migrate", &backup(change));
        reply.assert_refused(400, message);
    }
    let reply = admin.post("/api/setup/migrate", &json!({ "file": "no JSON" }));
    reply.assert_refused(400, "The backup must be a JSON document.");
    assert_eq!(admin.get("/api/admin/interface").json(), before);
    assert_eq!(admin.get("/api/client").json()["total"], 0);
}

const INITIAL: [(&str, &str); 9] = [
    ("INIT_ENABLED", "true"),
    ("INIT_USERNAME", ADMIN),
    ("INIT_PASSWORD", PASSWORD),
    ("INIT_HOST", "vpn.example.test"),
    ("INIT_PORT", "51999"),
    ("INIT_IPV4_CIDR", "10.77.0.0/24"),
    ("INIT_IPV6_CIDR", "fd77::/64"),
    ("INIT_DNS", "9.9.9.9"),
    ("INIT_ALLOWED_IPS", "10.77.0.0/24"),
];

#[test]
fn the_environment_can_do_the_setup() {
    let world = World::before_setup(&INITIAL);
    let setup = world.panel.settings.initial_setup.clone().unwrap();
    world.panel.initialize(&setup).unwrap();
    world.panel.commit_and_restart(|_| Ok(())).unwrap();
    let mut admin = world.signed_in(ADMIN);
    assert_eq!(admin.get("/api/session").json()["role"], 1);
    let interface = admin.get("/api/admin/interface").json();
    assert_eq!(
        (&interface["port"], &interface["ipv4Cidr"]),
        (&json!(51999), &json!("10.77.0.0/24"))
    );
    let defaults = admin.get("/api/admin/userconfig").json();
    assert_eq!(defaults["defaultDns"], json!(["9.9.9.9"]));
    assert_eq!(defaults["defaultAllowedIps"], json!(["10.77.0.0/24"]));

    // After the setup, the environment does not matter any more.
    let changed = perigee::settings::InitialSetup {
        username: Some("intruder".to_owned()),
        ..setup
    };
    world.panel.initialize(&changed).unwrap();
    let reply = world.browser().log_in("intruder", PASSWORD);
    assert_eq!(reply.status, 401);
}

#[test]
fn unusable_values_in_the_environment_are_named_but_not_shown() {
    let mut variables = INITIAL;
    variables[2] = ("INIT_PASSWORD", "too short");
    let world = World::before_setup(&variables);
    let setup = world.panel.settings.initial_setup.clone().unwrap();
    let message = world.panel.initialize(&setup).unwrap_err().to_string();
    assert!(message.contains("password") && !message.contains("too short"));
    for (name, value) in [
        ("INIT_DNS", "9.9.9.9\nPostUp = reboot"),
        ("INIT_ALLOWED_IPS", "everything"),
    ] {
        let mut variables = INITIAL.to_vec();
        variables.push((name, value));
        let world = World::before_setup(&variables);
        let setup = world.panel.settings.initial_setup.clone().unwrap();
        let message = world.panel.initialize(&setup).unwrap_err().to_string();
        assert!(message.contains(name), "{message}");
    }
    let status = world.browser().get("/api/setup/status").json();
    assert_eq!(status["step"], 1);
}
