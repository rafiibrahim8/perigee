use std::net::{IpAddr, Ipv6Addr};

/// One internet connection owns at least a /64 of IPv6 addresses.
pub const ONE_LINE: u32 = 64;
/// The most that a single customer usually gets.
pub const ONE_CUSTOMER: u32 = 48;

/// The first bits of an IPv6 address. IPv4 addresses stay as they are.
pub fn network_of(address: IpAddr, ipv6_bits: u32) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(address) => {
            let others = u128::MAX.checked_shr(ipv6_bits).unwrap_or(0);
            IpAddr::V6(Ipv6Addr::from(u128::from(address) & !others))
        }
        address @ IpAddr::V4(_) => address,
    }
}

pub fn is_local(address: IpAddr) -> bool {
    match address.to_canonical() {
        IpAddr::V4(address) => {
            address.is_private() || address.is_loopback() || address.is_link_local()
        }
        IpAddr::V6(address) => {
            address.is_loopback() || address.is_unique_local() || address.is_unicast_link_local()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_share_a_network() {
        let network = |text: &str, bits| network_of(text.parse().unwrap(), bits).to_string();
        assert_eq!(network("2001:db8:1:2:3::4", ONE_LINE), "2001:db8:1:2::");
        assert_eq!(network("2001:db8:1:2:3::4", ONE_CUSTOMER), "2001:db8:1::");
        assert_eq!(network("::ffff:192.0.2.1", ONE_LINE), "192.0.2.1");
        assert_eq!(network("192.0.2.1", ONE_LINE), "192.0.2.1");
    }
}
