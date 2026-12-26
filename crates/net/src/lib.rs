//! What the panel needs from the tunnel. Everything that touches the network
//! of this computer happens behind [`Tunnel`], so the panel can be tested
//! without changing any.

mod config_file;
mod default_routes;
mod driver;
mod firewall;
mod hook;
mod ip;
mod iptables;
mod journal;
mod kernel;
mod link;
mod linux;
mod mtu;
mod peer_addresses;
mod program;
mod routes;
mod routing_rules;
mod simulated;
mod wireguard;

use std::{collections::HashSet, net::IpAddr};

use jiff::{SignedDuration, Timestamp};
use perigee_core::{
    address::Subnet,
    model::{Client, Hooks, Interface},
};
use thiserror::Error;

pub use kernel::{has_module_for_amneziawg, supports};
pub use linux::LinuxTunnel;
pub use simulated::SimulatedTunnel;

/// A device renews its keys every few minutes for as long as it is connected.
const LONGEST_QUIET_CONNECTION: SignedDuration = SignedDuration::from_mins(10);

/// Who carries the traffic of the tunnel. This is a decision, so nobody gets the
/// other one without knowing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Carrier {
    #[default]
    Kernel,
    /// `wireguard-go` or `amneziawg-go`, which work with every kernel.
    Program,
}

pub trait Tunnel: Send + Sync {
    /// The devices that the running tunnel currently accepts. None if it is
    /// down.
    fn peers(&self) -> Result<Vec<PeerStatus>, TunnelError>;

    /// Only devices with these keys may connect from now on, whatever a change
    /// that has already begun says.
    fn allow_only(&self, public_keys: HashSet<String>);

    /// Ends the connections of all others at once, even during a change that
    /// takes long.
    fn disconnect_others(&self) -> Result<(), TunnelError>;

    /// Makes the tunnel match what is saved.
    fn apply(&self, saved: &SavedState, scope: Scope) -> Result<(), TunnelError>;

    /// Finds devices by their host names. That can take long, so it happens
    /// beside all changes and has to be repeated regularly.
    fn look_up_endpoints(&self) -> Result<(), TunnelError>;

    /// The public keys of devices whose host name nobody could find lately.
    fn unknown_hosts(&self) -> HashSet<String>;

    /// Looks for damage that something else did to the running tunnel. Found
    /// damage counts as unfinished.
    fn inspect(&self);

    /// Counts as unfinished from now on, so that it is tried again.
    fn postpone(&self, scope: Scope);

    /// Ends start hooks and lookups, because the tunnel is about to stop.
    fn hurry(&self);

    fn stop(&self) -> Result<(), TunnelError>;

    /// Absent while the tunnel is down.
    fn running_settings(&self) -> Option<RestartSettings>;

    /// The largest change that is not complete and has to be tried again.
    fn unfinished(&self) -> Option<Scope>;

    /// Whether this computer has the programs that filter client traffic.
    fn can_filter_clients(&self) -> bool;

    /// How other computers may reach this one, apart from the tunnel itself.
    fn local_addresses(&self) -> Vec<LocalAddress>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct SavedState {
    pub interface: Interface,
    pub hooks: Hooks,
    pub clients: Vec<Client>,
    /// What clients may reach if nothing else is saved for them.
    pub default_allowed_ips: Vec<String>,
}

/// From the smallest to the largest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scope {
    /// Devices stay connected. [`RestartSettings`] keep their running values.
    Changes,
    Restart,
}

/// Settings that disconnect every device, so they wait for a restart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestartSettings {
    pub port: u16,
    pub device: String,
    pub ipv4_subnet: Subnet,
    pub ipv6_subnet: Subnet,
}

impl RestartSettings {
    pub fn applied_to(self, interface: Interface) -> Interface {
        Interface {
            port: self.port,
            device: self.device,
            ipv4_subnet: self.ipv4_subnet,
            ipv6_subnet: self.ipv6_subnet,
            ..interface
        }
    }
}

impl From<&Interface> for RestartSettings {
    fn from(interface: &Interface) -> Self {
        Self {
            port: interface.port,
            device: interface.device.clone(),
            ipv4_subnet: interface.ipv4_subnet,
            ipv6_subnet: interface.ipv6_subnet,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerStatus {
    pub public_key: String,
    pub endpoint: Option<String>,
    pub latest_handshake: Option<Timestamp>,
    pub received_bytes: u64,
    pub sent_bytes: u64,
}

impl PeerStatus {
    pub fn is_connected(&self, now: Timestamp) -> bool {
        self.latest_handshake
            .is_some_and(|moment| now.duration_since(moment) < LONGEST_QUIET_CONNECTION)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalAddress {
    pub device: String,
    pub address: IpAddr,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TunnelError {
    /// Trying again does not help until someone corrects the cause.
    #[error("the tunnel needs attention: {0}")]
    NeedsAttention(String),
    /// Something else has an interface with the name of the tunnel.
    #[error("the name of the tunnel is taken: {0}")]
    NameTaken(String),
    /// Something else already leads there. Everything else works.
    #[error("a route is taken: {0}")]
    RouteTaken(String),
    /// The tunnel cannot get all traffic, because something else decides that.
    #[error("the default route is taken: {0}")]
    DefaultRouteTaken(String),
    #[error("the tunnel failed: {0}")]
    Failed(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_counts_as_connected_for_ten_minutes() {
        let handshake: Timestamp = "2026-12-24T10:00:00Z".parse().unwrap();
        let peer = PeerStatus {
            public_key: String::new(),
            endpoint: None,
            latest_handshake: Some(handshake),
            received_bytes: 0,
            sent_bytes: 0,
        };
        let limit = SignedDuration::from_mins(10);
        let moment = SignedDuration::from_millis(1);
        assert!(peer.is_connected(handshake + limit - moment));
        assert!(!peer.is_connected(handshake + limit));
        let never = PeerStatus {
            latest_handshake: None,
            ..peer
        };
        assert!(!never.is_connected(handshake));
    }
}
