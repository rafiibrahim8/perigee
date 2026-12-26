use jiff::{SignedDuration, Timestamp};
use perigee_core::{
    model::User,
    permission::{Role, UserId},
    secret::Secret,
};
use perigee_store::{NewSession, NewUser, SecurityEvent, Session, Store, StoreError};

use crate::{Fixture, NOW, dump::Dump};

fn token(text: &str) -> Secret {
    Secret::new(text)
}

fn store_with_user(fixture: &Fixture) -> (Store, User) {
    let mut store = fixture.open();
    let new = NewUser {
        username: "admin".to_owned(),
        password_hash: Some(Secret::new("hash")),
        email: None,
        name: "Name".to_owned(),
        role: Role::Admin,
        oauth: None,
    };
    let user = store
        .change(|tables| {
            let id = tables.users().insert(&new)?;
            Ok::<_, StoreError>(tables.users().get(id)?.unwrap())
        })
        .unwrap();
    (store, user)
}

fn start(store: &mut Store, user: &User, name: &str, expires_at: Option<Timestamp>) {
    let session = NewSession {
        token: &token(name),
        user,
        expires_at,
        address: "192.0.2.1",
        browser: "Browser",
    };
    store
        .change(|tables| tables.sessions().start(&session, NOW))
        .unwrap();
}

fn find(store: &mut Store, name: &str, now: Timestamp) -> Option<(Session, User)> {
    store
        .read(|tables| tables.sessions().find(&token(name), now))
        .unwrap()
}

#[test]
fn only_the_exact_token_opens_a_session() {
    let fixture = Fixture::new();
    let (mut store, user) = store_with_user(&fixture);
    start(&mut store, &user, "secret-token", None);
    assert_eq!(find(&mut store, "secret-token", NOW).unwrap().1, user);
    assert!(find(&mut store, "Secret-token", NOW).is_none());
    assert!(find(&mut store, "", NOW).is_none());
    drop(store);
    let bytes = std::fs::read(fixture.path()).unwrap();
    let is_saved = bytes.windows(12).any(|window| window == b"secret-token");
    assert!(!is_saved, "the token itself was saved");
}

#[test]
fn sessions_end_on_time() {
    let fixture = Fixture::new();
    let (mut store, user) = store_with_user(&fixture);
    let hour = SignedDuration::from_hours(1);
    let second = SignedDuration::from_secs(1);
    start(&mut store, &user, "remembered", Some(NOW + hour));
    start(&mut store, &user, "browser", None);
    assert!(find(&mut store, "remembered", NOW + hour - second).is_some());
    assert!(find(&mut store, "remembered", NOW + hour).is_none());
    assert!(find(&mut store, "browser", NOW + hour * 24 - second).is_some());
    assert!(find(&mut store, "browser", NOW + hour * 24).is_none());

    let (session, _) = find(&mut store, "browser", NOW).unwrap();
    store
        .change(|tables| {
            tables.sessions().touch(session.id, NOW + hour * 23)?;
            tables.sessions().delete_ended(NOW + hour * 30)
        })
        .unwrap();
    assert!(find(&mut store, "browser", NOW + hour * 30).is_some());
    let left = store
        .read(|tables| tables.sessions().of_user(&user, NOW))
        .unwrap();
    assert_eq!(left.len(), 1);
}

#[test]
fn changed_credentials_end_every_older_session() {
    for change in [
        "UPDATE users_table SET password = 'other'",
        "UPDATE users_table SET totp_key = 'KEY', totp_verified = 1",
        "DELETE FROM users_table",
    ] {
        let fixture = Fixture::new();
        let (mut store, user) = store_with_user(&fixture);
        start(&mut store, &user, "token", None);
        fixture.connect().execute(change, []).unwrap();
        assert!(find(&mut store, "token", NOW).is_none(), "{change}");
    }
}

#[test]
fn preparing_a_second_factor_keeps_the_session() {
    let fixture = Fixture::new();
    let (mut store, user) = store_with_user(&fixture);
    start(&mut store, &user, "token", None);
    store
        .change(|tables| {
            tables
                .users()
                .prepare_two_factor(user.id, &Secret::new("KEY"))
        })
        .unwrap();
    assert!(find(&mut store, "token", NOW).is_some());
}

#[test]
fn a_user_can_only_end_their_own_sessions() {
    let fixture = Fixture::new();
    let (mut store, user) = store_with_user(&fixture);
    start(&mut store, &user, "first", None);
    start(&mut store, &user, "second", None);
    let (first, _) = find(&mut store, "first", NOW).unwrap();
    store
        .change(|tables| {
            let someone_else = perigee_core::permission::UserId(user.id.0 + 1);
            assert!(!tables.sessions().end_one(someone_else, first.id)?);
            tables.sessions().end_all(someone_else, None)
        })
        .unwrap();
    assert!(find(&mut store, "first", NOW).is_some());
    store
        .change(|tables| tables.sessions().end_all(user.id, Some(first.id)))
        .unwrap();
    assert!(find(&mut store, "first", NOW).is_some());
    assert!(find(&mut store, "second", NOW).is_none());
}

#[test]
fn a_user_cannot_collect_endless_sessions() {
    let fixture = Fixture::new();
    let (mut store, user) = store_with_user(&fixture);
    for number in 0..55 {
        start(&mut store, &user, &format!("token-{number}"), None);
    }
    assert!(find(&mut store, "token-4", NOW).is_none());
    assert!(find(&mut store, "token-5", NOW).is_some());
}

#[test]
fn a_code_works_once_and_no_older_one_follows_it() {
    let fixture = Fixture::new();
    let (mut store, user) = store_with_user(&fixture);
    let mut use_once = |period| {
        store
            .change(|tables| tables.used_codes().use_once(user.id, period))
            .unwrap()
    };
    assert!(use_once(100));
    assert!(!use_once(100));
    assert!(!use_once(99));
    assert!(use_once(101));
}

#[test]
fn many_failures_do_not_push_out_what_succeeded() {
    let fixture = Fixture::new();
    let mut store = fixture.open();
    let event = |number: i32, is_failure| SecurityEvent {
        happened_at: NOW,
        kind: "password".to_owned(),
        is_failure,
        detail: None,
        username: Some(format!("user-{number}")),
        address: "192.0.2.1".to_owned(),
    };
    store
        .change(|tables| {
            let log = tables.security_log();
            log.add(&event(0, false))?;
            (0..1005).try_for_each(|number| log.add(&event(number, true)))?;
            (0..1005).try_for_each(|_| log.add(&event(7, false)))
        })
        .unwrap();
    let events = store
        .read(|tables| tables.security_log().newest_first())
        .unwrap();
    assert_eq!(events.len(), 2001);
    let newest = events.iter().find(|saved| saved.event.is_failure);
    assert_eq!(newest.unwrap().event, event(1004, true));
    assert!(events.iter().any(|saved| saved.event == event(0, false)));
}

#[test]
fn one_kind_of_failure_does_not_push_out_another() {
    let fixture = Fixture::new();
    let mut store = fixture.open();
    let failure = |kind: &str, number: i32| SecurityEvent {
        happened_at: NOW + SignedDuration::from_secs(number.into()),
        kind: kind.to_owned(),
        is_failure: true,
        detail: None,
        username: None,
        address: format!("address {number}"),
    };
    let events = store
        .change(|tables| {
            let log = tables.security_log();
            log.add(&failure("2fa", 0))?;
            (1..1005).try_for_each(|number| log.add(&failure("one-time-link", number)))?;
            log.newest_first()
        })
        .unwrap();
    assert_eq!(events.len(), 1001);
    assert_eq!(events.last().unwrap().event, failure("2fa", 0));
}

#[test]
fn equal_failures_are_counted_for_an_hour() {
    let fixture = Fixture::new();
    let mut store = fixture.open();
    let failure = |minutes| SecurityEvent {
        happened_at: NOW + SignedDuration::from_mins(minutes),
        kind: "basic".to_owned(),
        is_failure: true,
        detail: None,
        username: None,
        address: "192.0.2.1".to_owned(),
    };
    let elsewhere = SecurityEvent {
        address: "192.0.2.2".to_owned(),
        ..failure(31)
    };
    let events = store
        .change(|tables| {
            let log = tables.security_log();
            for event in [&failure(0), &failure(30), &elsewhere, &failure(90)] {
                log.add(event)?;
            }
            log.newest_first()
        })
        .unwrap();
    let events: Vec<_> = events
        .into_iter()
        .map(|saved| (saved.event, saved.times))
        .collect();
    assert_eq!(events, [(failure(90), 1), (elsewhere, 1), (failure(30), 2)]);
}

#[test]
fn a_device_is_known_to_one_user_for_half_a_year() {
    let fixture = Fixture::new();
    let (mut store, user) = store_with_user(&fixture);
    let day = SignedDuration::from_hours(24);
    store
        .change(|tables| {
            let devices = tables.known_devices();
            devices.add(&token("device"), user.id, NOW)?;
            let find = |name, id, now| devices.find(&token(name), id, now);
            assert!(find("other", user.id, NOW)?.is_none());
            assert!(find("device", UserId(99), NOW)?.is_none());
            assert!(find("device", user.id, NOW + 180 * day)?.is_none());
            let known = find("device", user.id, NOW + 179 * day)?.unwrap();
            devices.touch(known, NOW + 179 * day)?;
            assert!(find("device", user.id, NOW + 300 * day)?.is_some());
            for number in 0..10 {
                devices.add(&token(&number.to_string()), user.id, NOW + 200 * day)?;
            }
            assert!(find("device", user.id, NOW + 200 * day)?.is_none());
            let kept = find("5", user.id, NOW + 200 * day)?;
            devices.forget_all(user.id, kept)?;
            assert!(find("5", user.id, NOW + 200 * day)?.is_some());
            assert!(find("6", user.id, NOW + 200 * day)?.is_none());
            Ok::<_, StoreError>(())
        })
        .unwrap();
}

#[test]
fn wg_easy_tables_stay_free_of_ours() {
    let fixture = Fixture::new();
    drop(fixture.open());
    let tables = Dump::of(&fixture.connect()).tables;
    assert!(tables.keys().all(|name| !name.starts_with("panel_")));
}
