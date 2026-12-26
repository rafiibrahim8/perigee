use std::{
    collections::HashSet,
    fmt,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    str::FromStr,
};

use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum AddressError {
    #[error("not an IP address")]
    InvalidAddress,
    #[error("not a subnet")]
    InvalidSubnet,
    #[error("Maximum number of clients reached")]
    PoolExhausted,
    #[error("Maximum number of clients reached for {subnet}. Choose a larger {family} subnet.")]
    SubnetTooSmall { subnet: String, family: Family },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Family {
    V4,
    V6,
}

impl Family {
    pub const fn bits(self) -> u8 {
        match self {
            Self::V4 => 32,
            Self::V6 => 128,
        }
    }

    const fn highest(self) -> u128 {
        match self {
            Self::V4 => u32::MAX as u128,
            Self::V6 => u128::MAX,
        }
    }
}

impl fmt::Display for Family {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::V4 => "IPv4",
            Self::V6 => "IPv6",
        })
    }
}

/// Addresses compare by value, so every spelling of an IPv6 address is equal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Address {
    family: Family,
    number: u128,
}

impl Address {
    pub const fn family(self) -> Family {
        self.family
    }

    fn successor(self) -> Option<Self> {
        (self.number < self.family.highest()).then(|| Self {
            number: self.number + 1,
            ..self
        })
    }

    fn to_ip(self) -> IpAddr {
        match self.family {
            Family::V4 => {
                let [.., a, b, c, d] = self.number.to_be_bytes();
                Ipv4Addr::new(a, b, c, d).into()
            }
            Family::V6 => Ipv6Addr::from_bits(self.number).into(),
        }
    }
}

impl From<IpAddr> for Address {
    fn from(ip: IpAddr) -> Self {
        match ip {
            IpAddr::V4(ip) => Self {
                family: Family::V4,
                number: ip.to_bits().into(),
            },
            IpAddr::V6(ip) => Self {
                family: Family::V6,
                number: ip.to_bits(),
            },
        }
    }
}

impl FromStr for Address {
    type Err = AddressError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.parse::<IpAddr>()
            .map(Self::from)
            .map_err(|_| AddressError::InvalidAddress)
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.to_ip() {
            IpAddr::V4(ip) => ip.fmt(f),
            IpAddr::V6(ip) => f.write_str(&compressed_hexadecimal(&ip)),
        }
    }
}

/// The standard library prints IPv4-mapped addresses with dots, but saved
/// configurations use hexadecimal groups throughout.
fn compressed_hexadecimal(ip: &Ipv6Addr) -> String {
    let groups = ip.segments().map(|group| format!("{group:x}"));
    let Some(zeros) = longest_zero_run(&ip.segments()) else {
        return groups.join(":");
    };
    let before: Vec<_> = groups.iter().take(zeros.start).cloned().collect();
    let after: Vec<_> = groups.iter().skip(zeros.end).cloned().collect();
    format!("{}::{}", before.join(":"), after.join(":"))
}

fn longest_zero_run(segments: &[u16; 8]) -> Option<std::ops::Range<usize>> {
    let mut longest = 0..0;
    let mut start = 0;
    for (index, segment) in segments.iter().enumerate() {
        if *segment != 0 {
            start = index + 1;
        } else if index + 1 - start > longest.len() {
            longest = start..index + 1;
        }
    }
    (longest.len() > 1).then_some(longest)
}

/// A subnet that remembers the host address it was written with, because that
/// address is the gateway.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Subnet {
    address: Address,
    prefix: u8,
}

impl Subnet {
    pub const fn family(self) -> Family {
        self.address.family
    }

    pub const fn prefix(self) -> u8 {
        self.prefix
    }

    pub const fn is_default_route(self) -> bool {
        self.prefix == 0
    }

    #[must_use]
    pub fn network(self) -> Self {
        Self {
            address: self.first(),
            ..self
        }
    }

    /// The larger network around this one.
    #[must_use]
    pub fn widened(self, prefix: u8) -> Self {
        let prefix = prefix.min(self.prefix);
        Self { prefix, ..self }.network()
    }

    pub fn contains(self, address: Address) -> bool {
        address.family == self.family() && (self.first()..=self.last()).contains(&address)
    }

    pub fn includes(self, other: Self) -> bool {
        self.contains(other.first()) && self.contains(other.last())
    }

    /// Subnets written with their network address use the first host instead.
    pub fn gateway(self) -> Address {
        if self.address == self.first() {
            self.address.successor().unwrap_or(self.address)
        } else {
            self.address
        }
    }

    pub fn can_assign(self, address: Address) -> bool {
        self.contains(address)
            && address != self.first()
            && address != self.last()
            && address != self.gateway()
    }

    pub fn next_free(self, used: &HashSet<Address>) -> Result<Address, AddressError> {
        std::iter::successors(self.first().successor(), |address| address.successor())
            .take_while(|address| *address < self.last())
            .find(|address| *address != self.gateway() && !used.contains(address))
            .ok_or(AddressError::PoolExhausted)
    }

    pub fn ensure_room_for(self, clients: usize) -> Result<(), AddressError> {
        if clients as u128 > self.assignable_count() {
            return Err(AddressError::SubnetTooSmall {
                subnet: self.to_string(),
                family: self.family(),
            });
        }
        Ok(())
    }

    /// Counts from the second address, because `::/0` holds one address more
    /// than a `u128` can express and the first one is always reserved.
    fn assignable_count(self) -> u128 {
        let after_first = self.last().number - self.first().number;
        let reserved: HashSet<_> = [self.last(), self.gateway()]
            .into_iter()
            .filter(|address| *address != self.first() && self.contains(*address))
            .collect();
        after_first.saturating_sub(reserved.len() as u128)
    }

    fn first(self) -> Address {
        Address {
            number: self.address.number & !self.host_mask(),
            ..self.address
        }
    }

    fn last(self) -> Address {
        Address {
            number: self.address.number | self.host_mask(),
            ..self.address
        }
    }

    fn host_mask(self) -> u128 {
        self.family()
            .highest()
            .checked_shr(self.prefix.into())
            .unwrap_or(0)
    }
}

impl FromStr for Subnet {
    type Err = AddressError;

    /// A bare address is a subnet that holds only itself.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (address, prefix) = match text.split_once('/') {
            Some((address, prefix)) => (address, Some(prefix)),
            None => (text, None),
        };
        let address: Address = address.parse().map_err(|_| AddressError::InvalidSubnet)?;
        let prefix = match prefix {
            Some(prefix) => {
                parse_prefix(prefix, address.family).ok_or(AddressError::InvalidSubnet)?
            }
            None => address.family.bits(),
        };
        Ok(Self { address, prefix })
    }
}

fn parse_prefix(text: &str, family: Family) -> Option<u8> {
    let has_leading_zero = text.len() > 1 && text.starts_with('0');
    let only_digits = text.bytes().all(|byte| byte.is_ascii_digit());
    if has_leading_zero || !only_digits {
        return None;
    }
    text.parse().ok().filter(|prefix| *prefix <= family.bits())
}

impl fmt::Display for Subnet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.address, self.prefix)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn any_subnet() -> impl Strategy<Value = Subnet> {
        (any::<IpAddr>(), any::<u8>()).prop_map(|(ip, seed)| {
            let address = Address::from(ip);
            let prefix = seed % (address.family().bits() + 1);
            Subnet { address, prefix }
        })
    }

    proptest! {
        #[test]
        fn written_addresses_read_back_unchanged(ip: IpAddr) {
            let address = Address::from(ip);
            prop_assert_eq!(address.to_string().parse(), Ok(address));
        }

        #[test]
        fn written_subnets_read_back_unchanged(subnet in any_subnet()) {
            prop_assert_eq!(subnet.to_string().parse(), Ok(subnet));
        }

        #[test]
        fn assigned_addresses_are_assignable_and_never_reused(subnet in any_subnet()) {
            let mut used = HashSet::new();
            while let Ok(address) = subnet.next_free(&used) {
                prop_assert!(subnet.can_assign(address));
                prop_assert!(used.insert(address));
                if used.len() == 5 {
                    break;
                }
            }
            prop_assert!(subnet.ensure_room_for(used.len()).is_ok());
            if used.len() < 5 {
                prop_assert!(subnet.ensure_room_for(used.len() + 1).is_err());
            }
        }

        #[test]
        fn arbitrary_text_never_panics(text: String) {
            let _ = text.parse::<Address>();
            let _ = text.parse::<Subnet>();
        }
    }

    #[test]
    fn the_whole_ipv6_space_has_room() {
        let everything: Subnet = "::/0".parse().unwrap();
        assert!(everything.ensure_room_for(usize::MAX).is_ok());
    }
}
