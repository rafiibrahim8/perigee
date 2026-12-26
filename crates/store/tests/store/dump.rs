//! Everything in a database, in the format of the recordings.

use std::collections::BTreeMap;

use rusqlite::{Connection, params_from_iter, types::ValueRef};
use serde::Deserialize;
use serde_json::Value;

const SQLITE_OWN_TABLE: &str = "sqlite_sequence";

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dump {
    journal_mode: String,
    objects: Vec<Object>,
    pub tables: BTreeMap<String, Table>,
}

#[derive(Debug, PartialEq, Deserialize)]
struct Object {
    name: String,
    sql: String,
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
}

impl Dump {
    pub fn of(connection: &Connection) -> Self {
        let objects = "SELECT name, sql FROM sqlite_master
             WHERE sql IS NOT NULL AND name NOT LIKE 'panel_%' ORDER BY type DESC, name";
        let mut objects = connection.prepare(objects).unwrap();
        let objects: Vec<_> = objects
            .query_map([], |row| {
                Ok(Object {
                    name: row.get(0)?,
                    sql: row.get(1)?,
                })
            })
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let is_table = |object: &&Object| object.sql.starts_with("CREATE TABLE");
        let tables = objects
            .iter()
            .filter(is_table)
            .map(|table| (table.name.clone(), Table::of(connection, &table.name)))
            .collect();
        let journal_mode = connection
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .unwrap();
        Self {
            journal_mode,
            objects,
            tables,
        }
    }

    pub fn restore(&self, connection: &Connection) {
        connection
            .pragma_update(None, "foreign_keys", false)
            .unwrap();
        for object in &self.objects {
            if object.name != SQLITE_OWN_TABLE {
                connection.execute(&object.sql, []).unwrap();
            }
        }
        // SQLite fills its own table while the others are filled.
        let (own, others): (Vec<_>, Vec<_>) = self
            .tables
            .iter()
            .partition(|(name, _)| *name == SQLITE_OWN_TABLE);
        for (name, table) in others.into_iter().chain(own) {
            connection
                .execute(&format!("DELETE FROM `{name}`"), [])
                .unwrap();
            table.restore(name, connection);
        }
    }

    /// Every new database gets its own times and session password, so only their
    /// lengths can be compared.
    pub fn hide_generated_values(&mut self) {
        const GENERATED: [&str; 3] = ["created_at", "updated_at", "session_password"];
        for table in self.tables.values_mut() {
            for row in &mut table.rows {
                for (column, value) in table.columns.iter().zip(row) {
                    if let (true, Value::String(text)) = (GENERATED.contains(&&**column), &value) {
                        *value = text.len().into();
                    }
                }
            }
        }
    }

    /// For what we preset differently on purpose.
    pub fn replace(&mut self, table: &str, column: &str, theirs: &Value, ours: &Value) {
        let table = self.tables.get_mut(table).unwrap();
        let index = table.columns.iter().position(|name| name == column);
        for row in &mut table.rows {
            let value = &mut row[index.unwrap()];
            assert_eq!(value, theirs);
            *value = ours.clone();
        }
    }
}

impl Table {
    fn of(connection: &Connection, name: &str) -> Self {
        let mut query = connection
            .prepare(&format!("SELECT * FROM `{name}` ORDER BY rowid"))
            .unwrap();
        let columns: Vec<_> = query.column_names().map(str::to_owned).collect();
        let rows = query
            .query_map([], |row| {
                Ok((0..columns.len())
                    .map(|index| as_json(row.get_ref_unwrap(index)))
                    .collect())
            })
            .unwrap()
            .map(Result::unwrap)
            .collect();
        Self { columns, rows }
    }

    fn restore(&self, name: &str, connection: &Connection) {
        let columns = self.columns.join("`, `");
        let places = vec!["?"; self.columns.len()].join(", ");
        let query = format!("INSERT INTO `{name}` (`{columns}`) VALUES ({places})");
        for row in &self.rows {
            connection
                .execute(&query, params_from_iter(row.iter().map(as_sql)))
                .unwrap();
        }
    }
}

fn as_json(value: ValueRef) -> Value {
    match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(number) => number.into(),
        ValueRef::Real(number) => number.into(),
        ValueRef::Text(text) => std::str::from_utf8(text).unwrap().into(),
        ValueRef::Blob(_) => panic!("wg-easy saves no binary data"),
    }
}

fn as_sql(value: &Value) -> rusqlite::types::Value {
    match value {
        Value::Null => rusqlite::types::Value::Null,
        Value::Number(number) => number
            .as_i64()
            .map_or_else(|| number.as_f64().unwrap().into(), Into::into),
        Value::String(text) => text.clone().into(),
        _ => panic!("not a saved value: {value}"),
    }
}
