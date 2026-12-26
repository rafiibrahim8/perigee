use rusqlite::{Connection, ToSql, params_from_iter};

use crate::StoreError;

/// Values to save, each next to the name of its column. Names are always
/// written in our code, never taken from a request.
#[derive(Default)]
pub struct Columns<'a>(Vec<(&'static str, Box<dyn ToSql + 'a>)>);

impl<'a> Columns<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(mut self, name: &'static str, value: impl ToSql + 'a) -> Self {
        self.0.push((name, Box::new(value)));
        self
    }

    pub fn and(mut self, others: Columns<'a>) -> Self {
        self.0.extend(others.0);
        self
    }

    pub fn insert_into(self, table: &str, connection: &Connection) -> rusqlite::Result<i64> {
        let names: Vec<_> = self.0.iter().map(|(name, _)| *name).collect();
        let places = vec!["?"; names.len()].join(", ");
        let query = format!(
            "INSERT INTO {table} ({}) VALUES ({places})",
            names.join(", ")
        );
        connection.execute(&query, params_from_iter(self.values()))?;
        Ok(connection.last_insert_rowid())
    }

    /// Fails if there is no such row, so a lost change cannot go unnoticed.
    pub fn update_one(
        self,
        table: &str,
        condition: &'static str,
        wanted: impl ToSql + 'a,
        connection: &Connection,
        what: &'static str,
    ) -> Result<(), StoreError> {
        match self.update(table, condition, wanted, connection)? {
            0 => Err(StoreError::Missing(what)),
            _ => Ok(()),
        }
    }

    /// Returns how many rows the condition matched.
    pub fn update(
        self,
        table: &str,
        condition: &'static str,
        wanted: impl ToSql + 'a,
        connection: &Connection,
    ) -> rusqlite::Result<usize> {
        let assignments: Vec<_> = self
            .0
            .iter()
            .map(|(name, _)| format!("{name} = ?"))
            .collect();
        let query = format!(
            "UPDATE {table} SET {}, updated_at = CURRENT_TIMESTAMP WHERE {condition}",
            assignments.join(", ")
        );
        let values = self
            .values()
            .chain([Box::new(wanted) as Box<dyn ToSql + 'a>]);
        connection.execute(&query, params_from_iter(values))
    }

    fn values(self) -> impl Iterator<Item = Box<dyn ToSql + 'a>> {
        self.0.into_iter().map(|(_, value)| value)
    }
}
