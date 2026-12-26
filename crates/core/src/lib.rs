//! The rules of the VPN panel: addresses, keys, permissions and configuration
//! files. Nothing here touches the network, the disk or the clock.

pub mod address;
pub mod config;
pub mod endpoint;
pub mod expiry;
pub mod firewall_target;
pub mod form;
pub mod interface_name;
pub mod key;
pub mod legacy;
pub mod model;
pub mod number;
pub mod permission;
pub mod renumber;
pub mod routing_table;
pub mod secret;
