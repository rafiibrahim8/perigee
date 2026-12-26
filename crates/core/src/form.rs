//! Checks what people submit before it reaches the database, a file or a
//! command. Reading a form reports the first problem of every field at once.

#[macro_use]
mod declare;

mod account;
mod client;
mod interface;
mod obfuscation;
mod problem;
mod rule;
mod settings;

use serde_json::{Map, Value};

pub use account::{
    AccountSetup, Confirmation, Login, PasswordChange, Profile, TwoFactorCode, TwoFactorRequest,
};
pub use client::{
    BulkAction, ClientBulk, ClientChoice, ClientCreate, ClientPublicKeyChange, ClientQuery,
    ClientUpdate, ExpiryFilter, KeyModeChange, SortDirection, SortField, StatusFilter,
};
pub use interface::{InterfaceUpdate, SubnetUpdate};
pub use problem::{FieldName, Issue, Message, Problem};
pub use settings::{
    DefaultsUpdate, GeneralUpdate, HooksUpdate, InitialDefaults, LegacyImport, ServerSetup,
};

/// Nothing when the field had a problem, which is then already reported.
pub type Valid<T> = Option<T>;

/// Collects problems while a form reads its fields.
pub struct Fields<'a> {
    values: &'a Map<String, Value>,
    issues: Vec<Issue>,
}

pub trait Form: Sized {
    /// Reads every field before giving up, so that all problems are reported.
    fn read(fields: &mut Fields) -> Valid<Self>;

    fn parse(body: &Value) -> Result<Self, Vec<Issue>> {
        parse_with(body, Self::read)
    }
}

pub(crate) fn parse_with<T>(
    body: &Value,
    read: impl FnOnce(&mut Fields) -> Valid<T>,
) -> Result<T, Vec<Issue>> {
    let Value::Object(values) = body else {
        return Err(vec![Issue::about_whole_form(Problem::NotAnObject)]);
    };
    let mut fields = Fields {
        values,
        issues: Vec::new(),
    };
    match read(&mut fields) {
        Some(form) if fields.issues.is_empty() => Ok(form),
        _ => Err(fields.issues),
    }
}

impl Fields<'_> {
    fn required<T>(&mut self, name: &str, rule: impl Fn(&Value) -> Result<T, Problem>) -> Valid<T> {
        let result = self
            .values
            .get(name)
            .ok_or(Problem::Required)
            .and_then(rule);
        self.keep(name, result)
    }

    fn optional<T>(
        &mut self,
        name: &str,
        rule: impl Fn(&Value) -> Result<T, Problem>,
    ) -> Valid<Option<T>> {
        let result = self.values.get(name).map(rule).transpose();
        self.keep(name, result)
    }

    fn keep<T>(&mut self, name: &str, result: Result<T, Problem>) -> Valid<T> {
        result.map_err(|problem| self.report(name, problem)).ok()
    }

    fn report(&mut self, name: &str, problem: Problem) {
        self.issues.push(Issue::about_field(name, problem));
    }
}
