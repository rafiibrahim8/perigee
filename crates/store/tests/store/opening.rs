use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
};

use perigee_store::{Store, StoreError};

use crate::{Fixture, NOW, dump::Dump};

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// Asks for the last upgrade step again, but takes away what it works on.
fn make_last_upgrade_fail(fixture: &Fixture) -> Dump {
    let connection = fixture.connect();
    connection
        .execute_batch("PRAGMA foreign_keys = OFF; DROP TABLE clients_table;")
        .unwrap();
    connection
        .execute(
            "DELETE FROM __drizzle_migrations
             WHERE created_at = (SELECT max(created_at) FROM __drizzle_migrations)",
            [],
        )
        .unwrap();
    Dump::of(&connection)
}

#[test]
fn only_the_service_can_read_the_database_and_its_backup() {
    let fixture = Fixture::new();
    drop(fixture.open());
    fs::set_permissions(fixture.path(), fs::Permissions::from_mode(0o644)).unwrap();

    let _store = fixture.open();

    let backups = fixture.backups();
    assert_eq!(backups.len(), 1);
    assert_eq!(mode(&backups[0]), 0o600);
    assert_eq!(mode(&fixture.path()), 0o600);
    assert_eq!(mode(&fixture.folder.path().join("backups")), 0o700);
}

#[test]
fn a_new_database_is_private_from_the_start() {
    let fixture = Fixture::new();
    let _store = fixture.open();
    for file in fixture.folder.path().read_dir().unwrap() {
        let path = file.unwrap().path();
        assert_eq!(mode(&path), 0o600, "{}", path.display());
    }
    assert!(fixture.backups().is_empty());
}

/// Such files could later undo a restored backup.
#[test]
fn recent_changes_beside_the_database_are_merged_into_it() {
    let running = Fixture::new();
    drop(running.open());
    let connection = running.connect();
    connection
        .pragma_update(None, "journal_mode", "wal")
        .unwrap();
    connection
        .execute("UPDATE hooks_table SET pre_up = 'recent'", [])
        .unwrap();
    let stopped = Fixture::new();
    for name in ["wg-easy.db", "wg-easy.db-wal", "wg-easy.db-shm"] {
        let copy = stopped.folder.path().join(name);
        fs::copy(running.folder.path().join(name), copy).unwrap();
    }

    let hooks = stopped
        .open()
        .read(|tables| tables.interfaces().hooks())
        .unwrap();

    assert_eq!(hooks.pre_up, "recent");
    let mut names: Vec<_> = stopped
        .folder
        .path()
        .read_dir()
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["backups", "wg-easy.db", "wg-easy.lock"]);
}

#[test]
fn a_database_is_never_created_through_a_dangling_link() {
    let fixture = Fixture::new();
    let elsewhere = fixture.folder.path().join("elsewhere.db");
    symlink(&elsewhere, fixture.path()).unwrap();
    assert!(matches!(fixture.try_open(), Err(StoreError::File { .. })));
    assert!(!elsewhere.exists());
}

#[test]
fn the_backup_holds_the_data_from_before_the_upgrade() {
    let fixture = Fixture::new();
    drop(fixture.open());
    let before = {
        let connection = fixture.connect();
        connection
            .execute("UPDATE hooks_table SET pre_up = 'before'", [])
            .unwrap();
        Dump::of(&connection)
    };
    drop(fixture.open());
    let backup = rusqlite::Connection::open(&fixture.backups()[0]).unwrap();
    assert_eq!(Dump::of(&backup), before);
}

#[test]
fn a_database_that_is_up_to_date_is_backed_up_only_once() {
    let fixture = Fixture::new();
    for _ in 0..3 {
        drop(fixture.open());
    }
    assert_eq!(fixture.backups().len(), 1);
}

#[test]
fn other_files_beside_the_backups_do_not_count_as_one() {
    let fixture = Fixture::new();
    drop(fixture.open());
    let folder = fixture.folder.path().join("backups");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("my-old-copy.db"), "").unwrap();
    drop(fixture.open());
    assert_eq!(fixture.backups().len(), 2);
}

#[test]
fn a_failed_upgrade_changes_nothing_and_does_not_fill_the_disk() {
    let fixture = Fixture::new();
    drop(fixture.open());
    let before = make_last_upgrade_fail(&fixture);
    for _ in 0..3 {
        assert!(matches!(fixture.try_open(), Err(StoreError::Database(_))));
    }
    assert_eq!(Dump::of(&fixture.connect()), before);
    assert_eq!(fixture.backups().len(), 1);
}

#[test]
fn backups_from_the_same_second_are_all_kept() {
    let fixture = Fixture::new();
    drop(fixture.open());
    make_last_upgrade_fail(&fixture);
    for change in 1..=3 {
        fixture
            .connect()
            .execute("UPDATE hooks_table SET pre_up = ?", [change])
            .unwrap();
        assert!(fixture.try_open().is_err());
    }
    assert_eq!(fixture.backups().len(), 3);
}

#[test]
fn an_interrupted_backup_does_not_stop_the_next_one() {
    let fixture = Fixture::new();
    drop(fixture.open());
    let folder = fixture.folder.path().join("backups");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("unfinished.partial"), "half a copy").unwrap();
    drop(fixture.open());
    assert_eq!(fixture.backups().len(), 1);
}

#[test]
fn a_damaged_database_is_not_touched() {
    let fixture = Fixture::new();
    drop(fixture.open());
    let connection = fixture.connect();
    // The index no longer matches its definition.
    connection
        .execute_batch(
            "CREATE TABLE damaged (a, b);
             INSERT INTO damaged VALUES (1, 2);
             CREATE INDEX damaged_index ON damaged (a);
             PRAGMA writable_schema = ON;
             UPDATE sqlite_master SET sql = 'CREATE INDEX damaged_index ON damaged (b)'
             WHERE name = 'damaged_index';",
        )
        .unwrap();
    drop(connection);
    let before = fs::read(fixture.path()).unwrap();
    assert!(matches!(fixture.try_open(), Err(StoreError::Damaged)));
    assert_eq!(fs::read(fixture.path()).unwrap(), before);
    assert!(fixture.backups().is_empty());
}

#[test]
fn a_database_from_a_newer_version_is_left_alone() {
    let fixture = Fixture::new();
    drop(fixture.open());
    fixture
        .connect()
        .execute(
            "INSERT INTO __drizzle_migrations (hash, created_at) VALUES ('new', 9999999999999)",
            [],
        )
        .unwrap();
    assert!(matches!(fixture.try_open(), Err(StoreError::NewerVersion)));
    assert!(fixture.backups().is_empty());
}

#[test]
fn a_renamed_interface_keeps_its_clients_and_settings() {
    let fixture = Fixture::new();
    drop(fixture.open());
    fixture
        .connect()
        .execute_batch(
            "INSERT INTO users_table (id, username, name, role, totp_verified, enabled)
             VALUES (1, 'admin', 'Administrator', 1, 0, 1);
             INSERT INTO clients_table (user_id, interface_id, name, ipv4_address, ipv6_address,
                 public_key, server_allowed_ips, persistent_keepalive, enabled)
             VALUES (1, 'wg0', 'Laptop', '10.8.0.2', 'fd00::2', 'key', '[]', 0, 1);",
        )
        .unwrap();
    let mut store = Store::open(&fixture.path(), "wg7".parse().unwrap(), true, NOW).unwrap();
    store
        .read(|tables| {
            assert_eq!(tables.interfaces().get()?.name.as_str(), "wg7");
            tables.interfaces().hooks()?;
            tables.interfaces().defaults()?;
            assert!(tables.clients().is_public_key_taken("key", None)?);
            Ok::<_, StoreError>(())
        })
        .unwrap();
}

#[test]
fn without_ipv6_only_the_default_ipv6_hooks_are_removed() {
    let fixture = Fixture::new();
    let mut store = fixture.open();
    let hooks = |store: &mut Store| store.read(|tables| tables.interfaces().hooks()).unwrap();
    let with_ipv6 = hooks(&mut store);
    drop(store);
    assert!(with_ipv6.post_up.contains(" ip6tables "));

    let mut store = Store::open(&fixture.path(), "wg0".parse().unwrap(), false, NOW).unwrap();
    let without = hooks(&mut store);
    for (before, after) in [
        (&with_ipv6.post_up, &without.post_up),
        (&with_ipv6.post_down, &without.post_down),
    ] {
        assert!(after.starts_with("iptables "), "{after}");
        assert!(!after.contains("ip6tables"), "{after}");
        assert!(before.starts_with(after.as_str()));
    }

    let own = perigee_core::model::Hooks {
        post_up: "ip6tables -A INPUT -j DROP".to_owned(),
        ..without
    };
    store
        .change(|tables| tables.interfaces().update_hooks(&own))
        .unwrap();
    drop(store);
    let mut store = Store::open(&fixture.path(), "wg0".parse().unwrap(), false, NOW).unwrap();
    assert_eq!(hooks(&mut store), own);
}
