//! Uses the panel like a browser would, with a simulated tunnel, a fake
//! internet and a clock that the tests move.

#![allow(
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a test fails by stopping"
)]

mod access;
mod clients;
mod connections;
mod interface;
mod login;
mod oauth;
mod requests;
mod server;
mod setup;
mod world;
