use std::collections::HashSet;

use perigee_core::{
    form::{ClientUpdate, DefaultsUpdate, Form, GeneralUpdate, InterfaceUpdate, SubnetUpdate},
    model::{ClientId, OAuthAccount, OAuthProvider},
    permission::{Role, UserId},
    secret::Secret,
};
use perigee_store::{NewClient, NewUser, OneTimeLink, SetupStep, Store, StoreError, Tables};
use serde_json::{Value, json};

use crate::{Fixture, dump::Dump};

fn user(username: &str) -> NewUser {
    NewUser {
        username: username.to_owned(),
        password_hash: Some(Secret::new("hash")),
        email: None,
        name: "Name".to_owned(),
        role: Role::Client,
        oauth: None,
    }
}

fn add_client(tables: &Tables, owner: UserId, number: u8) -> Result<ClientId, StoreError> {
    let private_key = Secret::new(format!("private-{number}"));
    let pre_shared_key = Secret::new(format!("shared-{number}"));
    let client = NewClient {
        owner,
        name: "Laptop",
        ipv4_address: format!("10.8.0.{number}").parse().unwrap(),
        ipv6_address: format!("fd00::{number}").parse().unwrap(),
        private_key: Some(&private_key),
        public_key: &format!("public-{number}"),
        pre_shared_key: Some(&pre_shared_key),
        expires_at: None,
        enabled: true,
    };
    let defaults = tables.interfaces().defaults()?;
    tables.clients().insert(&client, &defaults)
}

/// Compares the saved columns themselves, because reading them back through the
/// store would hide a mistake made in both directions.
fn assert_saved(fixture: &Fixture, table: &str, row: usize, expected: &Value) {
    let dump = Dump::of(&fixture.connect());
    let table = &dump.tables[table];
    for (column, value) in expected.as_object().unwrap() {
        let index = table.columns.iter().position(|name| name == column);
        let index = index.unwrap_or_else(|| panic!("no column {column}"));
        assert_eq!(&table.rows[row][index], value, "{column}");
    }
}

fn store_with_two_owners(fixture: &Fixture) -> (Store, [UserId; 2], [ClientId; 3]) {
    let mut store = fixture.open();
    let (users, clients) = store
        .change(|tables| {
            let first = tables.users().insert(&user("first"))?;
            let second = tables.users().insert(&user("second"))?;
            let clients = [
                add_client(tables, first, 2)?,
                add_client(tables, second, 3)?,
                add_client(tables, second, 4)?,
            ];
            Ok::<_, StoreError>(([first, second], clients))
        })
        .unwrap();
    (store, users, clients)
}

#[test]
fn a_failed_change_saves_nothing() {
    let fixture = Fixture::new();
    let mut store = fixture.open();
    let result = store.change(|tables| {
        tables.users().insert(&user("first"))?;
        Err::<(), _>(StoreError::Missing("anything"))
    });
    assert!(result.is_err());
    let users = store.read(|tables| tables.users().all()).unwrap();
    assert!(users.is_empty());
}

#[test]
fn a_new_client_starts_with_the_defaults() {
    let fixture = Fixture::new();
    let (mut store, [owner, _], [id, ..]) = store_with_two_owners(&fixture);
    let (saved, defaults) = store
        .read(|tables| {
            let saved = tables.clients().get(id)?.unwrap();
            Ok::<_, StoreError>((saved.client, tables.interfaces().defaults()?))
        })
        .unwrap();
    assert_eq!(saved.owner, owner);
    assert_eq!(saved.private_key, Some(Secret::new("private-2")));
    assert_eq!(saved.mtu, defaults.mtu);
    assert_eq!(saved.persistent_keepalive, defaults.persistent_keepalive);
    assert_eq!(saved.obfuscation, defaults.obfuscation);
    assert_eq!((saved.allowed_ips, saved.dns), (None, None));
}

#[test]
fn every_client_setting_is_saved_in_its_own_column() {
    let fixture = Fixture::new();
    let (mut store, _, [id, other, _]) = store_with_two_owners(&fixture);
    let update = ClientUpdate::parse(&json!({
        "name": "Phone", "enabled": false, "expiresAt": "2027-01-01",
        "ipv4Address": "10.8.0.77", "ipv6Address": "fd00::77",
        "preUp": "a", "postUp": "b", "preDown": "c", "postDown": "d",
        "allowedIps": ["10.0.0.0/8"], "serverAllowedIps": ["10.1.0.0/16"],
        "firewallIps": ["10.0.0.1"], "mtu": 1300, "persistentKeepalive": 25,
        "serverEndpoint": "vpn.example.test:51820", "dns": ["9.9.9.9"],
        "jC": 5, "jMin": 10, "jMax": 20,
        "i1": "<b 0x01>", "i2": "<b 0x02>", "i3": "<b 0x03>", "i4": "<b 0x04>", "i5": "<b 0x05>",
        "contentPaddingAddition": "1-2", "rekeyAfterTime": "100-101", "rekeyTimeout": "5-6",
        "rejectAfterTime": "180-181", "keepaliveTimeout": "10-11",
        "maxHandshakeAttempts": "18-19", "disableCookies": true,
    }))
    .unwrap();
    let untouched = store.read(|tables| tables.clients().get(other)).unwrap();

    store
        .change(|tables| tables.clients().update(id, &update))
        .unwrap();

    let saved = store.read(|tables| tables.clients().get(id)).unwrap();
    let saved = saved.unwrap().client;
    assert_eq!(saved.name, update.name);
    assert_eq!(saved.enabled, update.enabled);
    assert_eq!(saved.expires_at, update.expires_at);
    assert_eq!(saved.ipv4_address, "10.8.0.77");
    assert_eq!(saved.ipv6_address, "fd00::77");
    assert_eq!(saved.allowed_ips, update.allowed_ips);
    assert_eq!(saved.server_allowed_ips, update.server_allowed_ips);
    assert_eq!(saved.firewall_ips, update.firewall_ips);
    assert_eq!(saved.mtu, update.mtu.map(Into::into));
    assert_eq!(
        saved.persistent_keepalive,
        update.persistent_keepalive.into()
    );
    assert_eq!(saved.server_endpoint, update.server_endpoint);
    assert_eq!(saved.dns, update.dns);
    assert_eq!(saved.hooks, update.hooks);
    assert_eq!(saved.obfuscation, update.obfuscation);
    assert_eq!(saved.private_key, Some(Secret::new("private-2")));
    let still = store.read(|tables| tables.clients().get(other)).unwrap();
    assert_eq!(still, untouched);
    assert_saved(
        &fixture,
        "clients_table",
        0,
        &json!({
            "name": "Phone", "enabled": 0, "expires_at": "2027-01-01",
            "ipv4_address": "10.8.0.77", "ipv6_address": "fd00::77",
            "pre_up": "a", "post_up": "b", "pre_down": "c", "post_down": "d",
            "allowed_ips": "[\"10.0.0.0/8\"]", "server_allowed_ips": "[\"10.1.0.0/16\"]",
            "firewall_ips": "[\"10.0.0.1\"]", "mtu": 1300, "persistent_keepalive": 25,
            "server_endpoint": "vpn.example.test:51820", "dns": "[\"9.9.9.9\"]",
            "j_c": 5, "j_min": 10, "j_max": 20, "i1": "<b 0x01>", "i2": "<b 0x02>",
            "i3": "<b 0x03>", "i4": "<b 0x04>", "i5": "<b 0x05>",
            "content_padding_addition": "1-2", "rekey_after_time": "100-101",
            "rekey_timeout": "5-6", "reject_after_time": "180-181", "keepalive_timeout": "10-11",
            "max_handshake_attempts": "18-19", "disable_cookies": 1,
            "user_id": 1, "interface_id": "wg0",
            "private_key": "private-2", "public_key": "public-2", "pre_shared_key": "shared-2",
        }),
    );
}

#[test]
fn keys_that_older_versions_saved_as_empty_are_absent() {
    let fixture = Fixture::new();
    let (mut store, _, [id, ..]) = store_with_two_owners(&fixture);
    fixture
        .connect()
        .execute(
            "UPDATE clients_table SET private_key = '', pre_shared_key = ''",
            [],
        )
        .unwrap();
    let client = store.read(|tables| tables.clients().get(id)).unwrap();
    let client = client.unwrap().client;
    assert_eq!((client.private_key, client.pre_shared_key), (None, None));
}

#[test]
fn bulk_changes_touch_only_the_selected_clients() {
    let fixture = Fixture::new();
    let (mut store, _, [first, second, third]) = store_with_two_owners(&fixture);
    let selected = HashSet::from([first, third, ClientId(999)]);
    let changed = store
        .change(|tables| tables.clients().update_enabled(&selected, false))
        .unwrap();
    assert_eq!(changed, 2);
    let clients = store.read(|tables| tables.clients().all()).unwrap();
    let enabled: Vec<_> = clients.iter().map(|saved| saved.client.enabled).collect();
    assert_eq!(enabled, [false, true, false]);

    store
        .change(|tables| tables.clients().delete(&selected))
        .unwrap();
    let left = store.read(|tables| tables.clients().all()).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].client.id, second);
}

#[test]
fn a_public_key_is_taken_unless_it_is_the_clients_own() {
    let fixture = Fixture::new();
    let (mut store, _, [first, second, _]) = store_with_two_owners(&fixture);
    let mut is_taken = |key: &str, except| {
        store
            .read(|tables| tables.clients().is_public_key_taken(key, except))
            .unwrap()
    };
    assert!(is_taken("public-2", None));
    assert!(is_taken("public-2", Some(second)));
    assert!(!is_taken("public-2", Some(first)));
    assert!(!is_taken("public-9", None));
}

fn save_link(store: &mut Store, client: ClientId, token: &str, expires_at: &str) {
    let token = Secret::new(token);
    store
        .change(|tables| tables.one_time_links().save(client, &token, expires_at))
        .unwrap();
}

fn find_link(store: &mut Store, token: &str) -> Option<OneTimeLink> {
    store
        .read(|tables| tables.one_time_links().find(token))
        .unwrap()
}

const LATER: &str = "2026-12-24T12:05:00.000Z";

#[test]
fn a_new_link_replaces_the_one_before_and_ends_with_its_client() {
    let fixture = Fixture::new();
    let (mut store, _, [id, ..]) = store_with_two_owners(&fixture);
    save_link(&mut store, id, "first-token", LATER);
    save_link(&mut store, id, "other-token", LATER);
    assert_eq!(find_link(&mut store, "first-token"), None);
    let link = find_link(&mut store, "other-token").unwrap();
    assert_eq!((link.client, link.expires_at.as_str()), (id, LATER));

    store
        .change(|tables| tables.clients().delete(&HashSet::from([id])))
        .unwrap();
    assert_eq!(find_link(&mut store, "other-token"), None);
}

#[test]
fn two_factor_cannot_be_enabled_without_a_key() {
    let fixture = Fixture::new();
    let (mut store, [id, other], _) = store_with_two_owners(&fixture);
    assert!(
        store
            .change(|tables| tables.users().enable_two_factor(id))
            .is_err()
    );
    let key = Secret::new("KEY");
    store
        .change(|tables| {
            tables.users().prepare_two_factor(id, &key)?;
            tables.users().enable_two_factor(id)
        })
        .unwrap();
    let state = |store: &mut Store, id| {
        let user = store
            .read(|tables| tables.users().get(id))
            .unwrap()
            .unwrap();
        (user.two_factor_key, user.two_factor_enabled)
    };
    assert_eq!(state(&mut store, id), (Some(key.clone()), true));
    assert_eq!(state(&mut store, other), (None, false));

    store
        .change(|tables| tables.users().prepare_two_factor(id, &key))
        .unwrap();
    assert_eq!(state(&mut store, id), (Some(key), false));
}

#[test]
fn accounts_are_found_by_exact_values_only() {
    let fixture = Fixture::new();
    let mut store = fixture.open();
    let account = |provider| OAuthAccount {
        provider,
        subject: "42".to_owned(),
    };
    let google = account(OAuthProvider::Google);
    store
        .change(|tables| {
            tables.users().insert(&NewUser {
                email: Some("a@example.test".to_owned()),
                oauth: Some(google.clone()),
                ..user("admin")
            })
        })
        .unwrap();
    store
        .read(|tables| {
            let users = tables.users();
            assert!(users.by_username("admin")?.is_some());
            assert!(users.by_username("ADMIN")?.is_none());
            assert!(users.by_username("' OR 1=1 --")?.is_none());
            assert!(users.by_email("a@example.test")?.is_some());
            assert_eq!(
                users.by_oauth(&google)?.unwrap().oauth.as_ref(),
                Some(&google)
            );
            assert!(users.by_oauth(&account(OAuthProvider::GitHub))?.is_none());
            Ok::<_, StoreError>(())
        })
        .unwrap();
}

#[test]
fn a_user_with_clients_cannot_disappear() {
    let fixture = Fixture::new();
    let (store, [id, _], _) = store_with_two_owners(&fixture);
    drop(store);
    let connection = fixture.connect();
    connection
        .pragma_update(None, "foreign_keys", true)
        .unwrap();
    assert!(
        connection
            .execute("DELETE FROM users_table WHERE id = ?", [id.0])
            .is_err()
    );
}

#[test]
fn every_interface_setting_is_saved_in_its_own_column() {
    let fixture = Fixture::new();
    let mut store = fixture.open();
    let update = InterfaceUpdate::parse(&json!({
        "device": "eth7", "port": 51999, "mtu": 1400, "routingTable": "off",
        "enabled": false, "firewallEnabled": true,
        "jC": 5, "jMin": 10, "jMax": 20, "s1": 1, "s2": 2, "s3": 3, "s4": 4,
        "h1": "11", "h2": "12", "h3": "13", "h4": "14",
        "i1": "<b 0x01>", "i2": "<b 0x02>", "i3": "<b 0x03>", "i4": "<b 0x04>", "i5": "<b 0x05>",
        "headerProtectionKey": null, "randomTrailers": true,
        "contentPaddingAddition": "1-2", "rekeyAfterTime": "100-101", "rekeyTimeout": "5-6",
        "rejectAfterTime": "180-181", "keepaliveTimeout": "10-11",
        "maxHandshakeAttempts": "18-19", "disableCookies": true,
    }))
    .unwrap();
    let subnets = SubnetUpdate::parse(&json!({
        "ipv4Cidr": "10.9.0.0/24", "ipv6Cidr": "fd09::/112",
    }))
    .unwrap();
    store
        .change(|tables| {
            tables.interfaces().update(&update)?;
            tables.interfaces().update_subnets(&subnets)?;
            tables
                .interfaces()
                .update_keys(&Secret::new("private"), "public")
        })
        .unwrap();
    let saved = store.read(|tables| tables.interfaces().get()).unwrap();
    assert_eq!(saved.device, update.device);
    assert_eq!(saved.port, update.port);
    assert_eq!(saved.mtu, update.mtu.map(Into::into));
    assert_eq!(saved.routing_table, update.routing_table);
    assert_eq!(saved.enabled, update.enabled);
    assert_eq!(saved.firewall_enabled, update.firewall_enabled);
    assert_eq!(saved.shared_obfuscation, update.shared_obfuscation);
    assert_eq!(saved.obfuscation, update.obfuscation);
    assert_eq!(
        (saved.ipv4_subnet, saved.ipv6_subnet),
        (subnets.ipv4, subnets.ipv6)
    );
    assert_eq!(saved.private_key, Secret::new("private"));
    assert_eq!(saved.public_key, "public");
    assert_saved(
        &fixture,
        "interfaces_table",
        0,
        &json!({
            "device": "eth7", "port": 51999, "mtu": 1400, "routing_table": "off",
            "enabled": 0, "firewall_enabled": 1, "j_c": 5, "j_min": 10, "j_max": 20,
            "s1": 1, "s2": 2, "s3": 3, "s4": 4, "h1": "11", "h2": "12", "h3": "13", "h4": "14",
            "i1": "<b 0x01>", "i2": "<b 0x02>", "i3": "<b 0x03>", "i4": "<b 0x04>",
            "i5": "<b 0x05>", "header_protection_key": null, "random_trailers": 1,
            "content_padding_addition": "1-2", "rekey_after_time": "100-101",
            "rekey_timeout": "5-6", "reject_after_time": "180-181", "keepalive_timeout": "10-11",
            "max_handshake_attempts": "18-19", "disable_cookies": 1,
            "ipv4_cidr": "10.9.0.0/24", "ipv6_cidr": "fd09::/112",
            "private_key": "private", "public_key": "public",
        }),
    );
}

#[test]
fn a_subnet_of_the_wrong_family_is_refused() {
    let fixture = Fixture::new();
    let mut store = fixture.open();
    fixture
        .connect()
        .execute("UPDATE interfaces_table SET ipv4_cidr = ipv6_cidr", [])
        .unwrap();
    assert!(store.read(|tables| tables.interfaces().get()).is_err());
}

#[test]
fn every_default_is_saved_in_its_own_column() {
    let fixture = Fixture::new();
    let mut store = fixture.open();
    let update = DefaultsUpdate::parse(&json!({
        "host": "vpn.example.test", "port": 51999, "defaultMtu": 1300,
        "defaultPersistentKeepalive": 25, "defaultGeneratePreSharedKey": false,
        "defaultDns": ["9.9.9.9"], "defaultAllowedIps": ["10.0.0.0/8"],
        "defaultJC": 5, "defaultJMin": 10, "defaultJMax": 20,
        "defaultI1": "<b 0x01>", "defaultI2": "<b 0x02>", "defaultI3": "<b 0x03>",
        "defaultI4": "<b 0x04>", "defaultI5": "<b 0x05>",
    }))
    .unwrap();
    store
        .change(|tables| tables.interfaces().update_defaults(&update))
        .unwrap();
    let saved = store.read(|tables| tables.interfaces().defaults()).unwrap();
    assert_eq!(saved.host, update.host);
    assert_eq!(saved.port, update.port);
    assert_eq!(saved.mtu, update.mtu.map(Into::into));
    assert_eq!(
        saved.persistent_keepalive,
        update.persistent_keepalive.into()
    );
    assert_eq!(
        saved.generate_pre_shared_key,
        update.generate_pre_shared_key
    );
    assert_eq!(
        (saved.dns, saved.allowed_ips),
        (update.dns, update.allowed_ips)
    );
    assert_eq!(saved.obfuscation, update.obfuscation);
    assert_saved(
        &fixture,
        "user_configs_table",
        0,
        &json!({
            "host": "vpn.example.test", "port": 51999, "default_mtu": 1300,
            "default_persistent_keepalive": 25, "default_generate_pre_shared_key": 0,
            "default_dns": "[\"9.9.9.9\"]", "default_allowed_ips": "[\"10.0.0.0/8\"]",
            "default_j_c": 5, "default_j_min": 10, "default_j_max": 20,
            "default_i1": "<b 0x01>", "default_i2": "<b 0x02>", "default_i3": "<b 0x03>",
            "default_i4": "<b 0x04>", "default_i5": "<b 0x05>",
        }),
    );
}

#[test]
fn general_settings_never_store_the_plain_metrics_password() {
    let fixture = Fixture::new();
    let mut store = fixture.open();
    let update = GeneralUpdate::parse(&json!({
        "sessionTimeout": 600, "metricsPrometheus": true, "metricsJson": false,
        "metricsPassword": "plain-password",
    }))
    .unwrap();
    let hash = Secret::new("hash");
    store
        .change(|tables| {
            assert_eq!(
                tables.general().setup_step()?,
                SetupStep::CreateAdministrator
            );
            tables
                .general()
                .update_setup_step(SetupStep::ConfigureServer)?;
            tables.general().update(&update, Some(&hash))
        })
        .unwrap();
    store
        .read(|tables| {
            let general = tables.general();
            assert_eq!(general.setup_step()?, SetupStep::ConfigureServer);
            assert!((general.session_timeout()? - 600.0).abs() < f64::EPSILON);
            let metrics = general.metrics()?;
            assert_eq!((metrics.prometheus, metrics.json), (true, false));
            assert_eq!(metrics.password_hash, Some(hash));
            Ok::<_, StoreError>(())
        })
        .unwrap();
    assert_saved(
        &fixture,
        "general_table",
        0,
        &json!({
            "setup_step": 3, "session_timeout": 600, "metrics_prometheus": 1,
            "metrics_json": 0, "metrics_password": "hash",
        }),
    );
}

#[test]
fn accounts_are_saved_with_the_roles_that_wg_easy_knows() {
    let fixture = Fixture::new();
    let mut store = fixture.open();
    let admin = NewUser {
        role: Role::Admin,
        email: Some("a@example.test".to_owned()),
        oauth: Some(OAuthAccount {
            provider: OAuthProvider::GitHub,
            subject: "42".to_owned(),
        }),
        ..user("admin")
    };
    store
        .change(|tables| {
            tables.users().insert(&admin)?;
            tables.users().insert(&user("client"))
        })
        .unwrap();
    assert_saved(
        &fixture,
        "users_table",
        0,
        &json!({
            "username": "admin", "password": "hash", "email": "a@example.test", "name": "Name",
            "role": 1, "totp_key": null, "totp_verified": 0, "enabled": 1,
            "oauth_provider": "github", "oauth_id": "42",
        }),
    );
    assert_saved(
        &fixture,
        "users_table",
        1,
        &json!({ "role": 2, "oauth_id": null }),
    );
    let users = store.read(|tables| tables.users().all()).unwrap();
    assert_eq!(users[0].role, Role::Admin);
    assert_eq!(users[1].role, Role::Client);
}

#[test]
fn new_addresses_leave_every_other_setting_alone() {
    let fixture = Fixture::new();
    let (mut store, _, [id, ..]) = store_with_two_owners(&fixture);
    // Older versions accepted this, but today's form does not.
    fixture
        .connect()
        .execute("UPDATE clients_table SET mtu = 1300.5", [])
        .unwrap();
    let (ipv4, ipv6) = ("10.9.0.2".parse().unwrap(), "fd09::2".parse().unwrap());
    store
        .change(|tables| tables.clients().update_addresses(id, ipv4, ipv6))
        .unwrap();
    let expected = json!({
        "ipv4_address": "10.9.0.2", "ipv6_address": "fd09::2", "mtu": 1300.5, "name": "Laptop",
    });
    assert_saved(&fixture, "clients_table", 0, &expected);
}

#[test]
fn an_unreadable_client_is_named_in_the_error() {
    let fixture = Fixture::new();
    let (mut store, _, [_, second, _]) = store_with_two_owners(&fixture);
    let connection = fixture.connect();
    connection
        .execute("UPDATE clients_table SET dns = 'null'", [])
        .unwrap();
    assert_eq!(
        store.read(|tables| tables.clients().all()).unwrap().len(),
        3
    );
    connection
        .execute(
            "UPDATE clients_table SET dns = '[' WHERE id = ?",
            [second.0],
        )
        .unwrap();
    let error = store.read(|tables| tables.clients().all()).unwrap_err();
    let name = format!("client {} cannot be read", second.0);
    assert!(error.to_string().contains(&name), "{error}");
}
