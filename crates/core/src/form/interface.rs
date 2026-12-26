use serde_json::Value;

use super::{Fields, Issue, obfuscation, parse_with, problem::Problem, rule};
use crate::{
    address::{Family, Subnet},
    model::{PeerObfuscation, SharedObfuscation},
};

const SMALLEST_IPV6_MTU: u32 = 1280;

form! {
    pub struct InterfaceUpdate {
        device: String = required("device", rule::device),
        port: u16 = required("port", rule::port),
        mtu: Option<u32> = required("mtu", rule::nullable(rule::mtu)),
        routing_table: String = required("routingTable", rule::routing_table),
        enabled: bool = required("enabled", rule::switch),
        firewall_enabled: bool = required("firewallEnabled", rule::switch),
        ..shared_obfuscation: SharedObfuscation = obfuscation::shared,
        ..obfuscation: PeerObfuscation = obfuscation::peer,
    }
}

impl InterfaceUpdate {
    /// IPv6 does not work over links with a smaller MTU than it guarantees.
    pub fn parse_with_ipv6(body: &Value) -> Result<Self, Vec<Issue>> {
        parse_with(body, |fields: &mut Fields| {
            let update = <Self as super::Form>::read(fields)?;
            if update.mtu.is_some_and(|mtu| mtu < SMALLEST_IPV6_MTU) {
                fields.report("mtu", Problem::Explained("validation.ipv6Mtu"));
            }
            Some(update)
        })
    }
}

form! {
    pub struct SubnetUpdate {
        ipv4: Subnet = required("ipv4Cidr", rule::subnet(Family::V4)),
        ipv6: Subnet = required("ipv6Cidr", rule::subnet(Family::V6)),
    }
}
