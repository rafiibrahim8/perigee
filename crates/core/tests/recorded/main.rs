//! Replays answers recorded from the original wg-easy.
//! Run `tests/comparison/record.sh` to record them again.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a failing test should stop loudly"
)]

mod addresses;
mod configurations;
mod forms;
mod original;

use std::{fs, path::Path};

use serde::de::DeserializeOwned;

fn recording<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/comparison/recorded")
        .join(name)
        .with_extension("json");
    let text =
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}
