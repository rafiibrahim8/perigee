use std::collections::{HashMap, HashSet};

use perigee_core::{
    address::{Family, Subnet},
    model::Client,
};

use crate::peer_addresses::{own_address, sites};

/// Compares who sends from which addresses now with who will after a change.
/// Until the tunnel knows about the change, the rules of the new owner would
/// apply to the old one.
pub struct Ownership {
    running: HashMap<Subnet, String>,
    moving: HashSet<Subnet>,
}

impl Ownership {
    pub fn new(running: HashMap<Subnet, String>, clients: &[Client]) -> Self {
        let mut wanted: HashMap<Subnet, HashSet<&str>> = HashMap::new();
        for client in clients {
            for subnet in [Family::V4, Family::V6].into_iter().flat_map(|family| {
                own_address(client, family)
                    .into_iter()
                    .chain(sites(client, family))
            }) {
                wanted.entry(subnet).or_default().insert(&client.public_key);
            }
        }
        let will_stay = |subnet: &Subnet| match (running.get(subnet), wanted.get(subnet)) {
            (Some(now), Some(later)) => later.len() == 1 && later.contains(now.as_str()),
            _ => false,
        };
        let moving = running.keys().chain(wanted.keys()).copied();
        let moving = moving.filter(|subnet| !will_stay(subnet)).collect();
        Self { running, moving }
    }

    /// Whether everything in this subnet comes from the client, before and after
    /// the change.
    pub fn is_settled(&self, client: &Client, subnet: Subnet) -> bool {
        self.running.get(&subnet) == Some(&client.public_key)
            && !self.moving.iter().any(|moving| subnet.includes(*moving))
    }
}
