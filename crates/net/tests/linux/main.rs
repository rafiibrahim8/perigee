//! Changes real interfaces, so `tests/network/kernel` runs these tests in a
//! container without any network.
#![allow(clippy::unwrap_used, clippy::panic)]

mod default_routes;
mod devices;
mod drivers;
mod failures;
mod firewall;
mod lifecycle;
mod recovery;
mod routes;
mod world;
