//! Replays what the original did. `tests/comparison/record.sh` records it.

use std::{fs, path::Path, thread};

use jiff::Timestamp;
use perigee_core::{
    form::{ClientQuery, Form},
    permission::UserId,
};
use perigee_store::{ClientPage, StoreError};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::{Fixture, dump::Dump};

fn recording<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/comparison/recorded")
        .join(name);
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[derive(Deserialize)]
struct Upgrade {
    stage: usize,
    before: Dump,
    after: Dump,
}

#[test]
fn every_older_database_is_upgraded_like_the_original_does() {
    for mut upgrade in recording::<Vec<Upgrade>>("upgrades.json") {
        let fixture = Fixture::new();
        let connection = fixture.connect();
        upgrade.before.restore(&connection);
        assert_eq!(Dump::of(&connection), upgrade.before);

        drop(fixture.open());

        let mut after = Dump::of(&connection);
        if upgrade.stage == 0 {
            let (an_hour, a_week) = (json!(3600), json!(604_800));
            upgrade
                .after
                .replace("general_table", "session_timeout", &an_hour, &a_week);
            upgrade.after.hide_generated_values();
            after.hide_generated_values();
        }
        assert_eq!(after, upgrade.after, "from stage {}", upgrade.stage);
    }
}

/// The server and a command may start at the same moment.
#[test]
fn processes_that_open_an_old_database_together_upgrade_and_back_it_up_once() {
    let upgrades: Vec<Upgrade> = recording("upgrades.json");
    let old = &upgrades[5].before;
    for _ in 0..5 {
        let fixture = Fixture::new();
        old.restore(&fixture.connect());
        thread::scope(|scope| {
            let openings: Vec<_> = (0..6)
                .map(|_| scope.spawn(|| drop(fixture.open())))
                .collect();
            for opening in openings {
                opening.join().unwrap();
            }
        });
        let backups = fixture.backups();
        assert_eq!(backups.len(), 1);
        let backup = rusqlite::Connection::open(&backups[0]).unwrap();
        assert_eq!(&Dump::of(&backup), old);
    }
}

#[test]
fn an_upgrade_that_loses_linked_data_is_undone() {
    let upgrades: Vec<Upgrade> = recording("upgrades.json");
    let almost_new = &upgrades[upgrades.len() - 2].before;
    let fixture = Fixture::new();
    let connection = fixture.connect();
    almost_new.restore(&connection);
    connection
        .execute_batch(
            "CREATE TRIGGER lose_users AFTER INSERT ON __drizzle_migrations
             BEGIN DELETE FROM users_table; END",
        )
        .unwrap();
    let before = Dump::of(&connection);

    assert!(matches!(
        fixture.try_open(),
        Err(StoreError::BrokenReferences)
    ));
    assert_eq!(Dump::of(&connection), before);
}

#[derive(Deserialize)]
struct ClientList {
    now: String,
    online: Vec<String>,
    database: Dump,
    answers: Vec<Answer>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    query: Value,
    user_id: Option<i64>,
    ids: Vec<i64>,
    total: u32,
    page: u32,
}

#[test]
fn the_client_list_answers_like_the_original() {
    let recording: ClientList = recording("client-list.json");
    let fixture = Fixture::new();
    recording.database.restore(&fixture.connect());
    let mut store = fixture.open();
    let now: Timestamp = recording.now.parse().unwrap();
    for answer in recording.answers {
        let query = ClientQuery::parse(&answer.query).unwrap();
        let owner = answer.user_id.map(UserId);
        let page: ClientPage = store
            .read(|tables| tables.clients().page(&query, owner, &recording.online, now))
            .unwrap_or_else(|error: StoreError| panic!("{}: {error}", answer.query));
        let ids: Vec<_> = page.clients.iter().map(|saved| saved.client.id.0).collect();
        assert_eq!(
            (ids, page.total, page.page),
            (answer.ids, answer.total, answer.page),
            "{}",
            answer.query
        );
    }
}
