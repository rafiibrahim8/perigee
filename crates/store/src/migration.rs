use rusqlite::{Connection, OptionalExtension, TransactionBehavior};

use crate::{StoreError, fingerprint::fingerprint};

/// One of wg-easy's own upgrade steps, unchanged.
pub struct Migration {
    /// Milliseconds since 1970. wg-easy recognises its steps by this moment.
    created_at: i64,
    sql: &'static str,
}

const MIGRATIONS: [Migration; 12] = [
    Migration {
        created_at: 1_748_426_990_392,
        sql: include_str!("../migrations/0000_short_skin.sql"),
    },
    Migration {
        created_at: 1_748_427_001_203,
        sql: include_str!("../migrations/0001_classy_the_stranger.sql"),
    },
    Migration {
        created_at: 1_761_298_328_460,
        sql: include_str!("../migrations/0002_keen_sleepwalker.sql"),
    },
    Migration {
        created_at: 1_770_902_426_367,
        sql: include_str!("../migrations/0003_breezy_colossus.sql"),
    },
    Migration {
        created_at: 1_771_352_889_394,
        sql: include_str!("../migrations/0004_optimal_mandrill.sql"),
    },
    Migration {
        created_at: 1_780_035_570_366,
        sql: include_str!("../migrations/0005_clumsy_korg.sql"),
    },
    Migration {
        created_at: 1_782_122_902_196,
        sql: include_str!("../migrations/0006_clear_leech.sql"),
    },
    Migration {
        created_at: 1_785_630_544_322,
        sql: include_str!("../migrations/0007_blushing_electro.sql"),
    },
    Migration {
        created_at: 1_788_760_134_302,
        sql: include_str!("../migrations/0008_thin_patch.sql"),
    },
    Migration {
        created_at: 1_790_082_534_310,
        sql: include_str!("../migrations/0009_dusty_prodigy.sql"),
    },
    Migration {
        created_at: 1_793_280_872_381,
        sql: include_str!("../migrations/0010_unknown_ozymandias.sql"),
    },
    Migration {
        created_at: 1_795_429_973_029,
        sql: include_str!("../migrations/0011_yielding_talisman.sql"),
    },
];

pub fn has_tables(connection: &Connection) -> Result<bool, StoreError> {
    let query = "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table')";
    Ok(connection.query_row(query, [], |row| row.get(0))?)
}

pub fn pending(connection: &Connection) -> Result<&'static [Migration], StoreError> {
    let latest = latest_applied(connection)?;
    let is_newer_version = MIGRATIONS
        .last()
        .is_some_and(|ours| latest > ours.created_at);
    if is_newer_version {
        return Err(StoreError::NewerVersion);
    }
    let applied = MIGRATIONS.partition_point(|migration| migration.created_at <= latest);
    Ok(MIGRATIONS.get(applied..).unwrap_or_default())
}

fn latest_applied(connection: &Connection) -> Result<i64, StoreError> {
    if !connection.table_exists(None, "__drizzle_migrations")? {
        return Ok(0);
    }
    let query = "SELECT created_at FROM __drizzle_migrations ORDER BY created_at DESC LIMIT 1";
    let latest = connection
        .query_row(query, [], |row| row.get(0))
        .optional()?;
    Ok(latest.unwrap_or(0))
}

/// Applies all missing steps or none. Some rebuild tables that others refer to,
/// so references are checked at the end instead of along the way.
pub fn run(connection: &mut Connection) -> Result<(), StoreError> {
    connection.pragma_update(None, "foreign_keys", false)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let is_new = !has_tables(&transaction)?;
    let broken_before = broken_references(&transaction)?;
    transaction.execute_batch(
        "CREATE TABLE IF NOT EXISTS \"__drizzle_migrations\" (
			id SERIAL PRIMARY KEY,
			hash text NOT NULL,
			created_at numeric
		)",
    )?;
    // Another process may have upgraded the database a moment ago.
    for migration in pending(&transaction)? {
        transaction.execute_batch(migration.sql)?;
        transaction.execute(
            "INSERT INTO __drizzle_migrations (hash, created_at) VALUES (?, ?)",
            (fingerprint(migration.sql), migration.created_at),
        )?;
    }
    transaction.execute_batch(include_str!("own_tables.sql"))?;
    if is_new {
        transaction.execute_batch(include_str!("own_defaults.sql"))?;
    }
    if broken_references(&transaction)? > broken_before {
        return Err(StoreError::BrokenReferences);
    }
    Ok(transaction.commit()?)
}

fn broken_references(connection: &Connection) -> Result<usize, StoreError> {
    let mut check = connection.prepare("PRAGMA foreign_key_check")?;
    let mut rows = check.query([])?;
    let mut count = 0;
    while rows.next()?.is_some() {
        count += 1;
    }
    Ok(count)
}
