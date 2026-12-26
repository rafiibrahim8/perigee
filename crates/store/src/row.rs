//! Translates between saved values and the types of the core crate.

use std::{error::Error, str::FromStr};

use perigee_core::{
    model::{Hooks, PeerObfuscation},
    number::Number,
    secret::Secret,
};
use rusqlite::{Result, Row, types::Type};

use crate::columns::Columns;

pub fn number(row: &Row, column: &str) -> Result<Option<Number>> {
    let value: Option<f64> = row.get(column)?;
    Ok(value.map(Number::from))
}

/// Older versions saved an empty text where a key was missing.
pub fn secret(row: &Row, column: &str) -> Result<Option<Secret>> {
    let value: Option<String> = row.get(column)?;
    Ok(value.filter(|text| !text.is_empty()).map(Secret::new))
}

pub fn list(row: &Row, column: &str) -> Result<Option<Vec<String>>> {
    let value: Option<String> = row.get(column)?;
    let text = value.as_deref().unwrap_or("null");
    serde_json::from_str(text).map_err(|error| unreadable(row, column, error))
}

pub fn parsed<T: FromStr<Err: Error + Send + Sync + 'static>>(
    row: &Row,
    column: &str,
) -> Result<T> {
    let value: String = row.get(column)?;
    value
        .parse()
        .map_err(|error| unreadable(row, column, error))
}

pub fn unreadable(
    row: &Row,
    column: &str,
    error: impl Error + Send + Sync + 'static,
) -> rusqlite::Error {
    let index = row.as_ref().column_index(column).unwrap_or_default();
    rusqlite::Error::FromSqlConversionFailure(index, Type::Text, Box::new(error))
}

pub fn as_json(list: &[String]) -> String {
    serde_json::Value::from(list).to_string()
}

pub fn hooks(row: &Row) -> Result<Hooks> {
    Ok(Hooks {
        pre_up: row.get("pre_up")?,
        post_up: row.get("post_up")?,
        pre_down: row.get("pre_down")?,
        post_down: row.get("post_down")?,
    })
}

pub fn hook_columns(hooks: &Hooks) -> Columns<'_> {
    Columns::new()
        .set("pre_up", &hooks.pre_up)
        .set("post_up", &hooks.post_up)
        .set("pre_down", &hooks.pre_down)
        .set("post_down", &hooks.post_down)
}

pub fn obfuscation(row: &Row) -> Result<PeerObfuscation> {
    Ok(PeerObfuscation {
        junk_count: number(row, "j_c")?,
        junk_min_size: number(row, "j_min")?,
        junk_max_size: number(row, "j_max")?,
        signature_packets: [
            row.get("i1")?,
            row.get("i2")?,
            row.get("i3")?,
            row.get("i4")?,
            row.get("i5")?,
        ],
        content_padding_addition: row.get("content_padding_addition")?,
        rekey_after_time: row.get("rekey_after_time")?,
        rekey_timeout: row.get("rekey_timeout")?,
        reject_after_time: row.get("reject_after_time")?,
        keepalive_timeout: row.get("keepalive_timeout")?,
        max_handshake_attempts: row.get("max_handshake_attempts")?,
        disable_cookies: row.get("disable_cookies")?,
    })
}

pub fn obfuscation_columns(values: &PeerObfuscation) -> Columns<'_> {
    let [i1, i2, i3, i4, i5] = &values.signature_packets;
    Columns::new()
        .set("j_c", values.junk_count.map(Number::get))
        .set("j_min", values.junk_min_size.map(Number::get))
        .set("j_max", values.junk_max_size.map(Number::get))
        .set("i1", i1)
        .set("i2", i2)
        .set("i3", i3)
        .set("i4", i4)
        .set("i5", i5)
        .set("content_padding_addition", &values.content_padding_addition)
        .set("rekey_after_time", &values.rekey_after_time)
        .set("rekey_timeout", &values.rekey_timeout)
        .set("reject_after_time", &values.reject_after_time)
        .set("keepalive_timeout", &values.keepalive_timeout)
        .set("max_handshake_attempts", &values.max_handshake_attempts)
        .set("disable_cookies", values.disable_cookies)
}
