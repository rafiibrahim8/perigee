use std::collections::HashSet;

use crate::{
    address::{Address, AddressError, Subnet},
    model::{Client, ClientId},
};

/// The addresses of a client that has to move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Move {
    pub client: ClientId,
    pub ipv4: Address,
    pub ipv6: Address,
}

/// Finds a place for every client in the new subnets. Clients that already fit
/// keep their address, and the first of two clients with the same one wins.
pub fn renumber(
    clients: &[Client],
    ipv4_subnet: Subnet,
    ipv6_subnet: Subnet,
) -> Result<Vec<Move>, AddressError> {
    let ipv4 = places(clients, ipv4_subnet, |client| &client.ipv4_address)?;
    let ipv6 = places(clients, ipv6_subnet, |client| &client.ipv6_address)?;
    let moves = clients.iter().zip(ipv4.into_iter().zip(ipv6));
    Ok(moves
        .filter(|(_, (ipv4, ipv6))| ipv4.is_new || ipv6.is_new)
        .map(|(client, (ipv4, ipv6))| Move {
            client: client.id,
            ipv4: ipv4.address,
            ipv6: ipv6.address,
        })
        .collect())
}

struct Place {
    address: Address,
    is_new: bool,
}

fn places(
    clients: &[Client],
    subnet: Subnet,
    current: fn(&Client) -> &String,
) -> Result<Vec<Place>, AddressError> {
    let mut used = HashSet::new();
    let kept: Vec<Option<Address>> = clients
        .iter()
        .map(|client| {
            let address: Address = current(client).parse().ok()?;
            (subnet.can_assign(address) && used.insert(address)).then_some(address)
        })
        .collect();
    kept.into_iter()
        .map(|kept| {
            if let Some(address) = kept {
                return Ok(Place {
                    address,
                    is_new: false,
                });
            }
            let address = subnet.next_free(&used)?;
            used.insert(address);
            Ok(Place {
                address,
                is_new: true,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::{Hooks, PeerObfuscation},
        number::Number,
        permission::UserId,
    };

    fn client(id: i64, ipv4: &str, ipv6: &str) -> Client {
        Client {
            id: ClientId(id),
            owner: UserId(1),
            name: String::new(),
            enabled: true,
            ipv4_address: ipv4.to_owned(),
            ipv6_address: ipv6.to_owned(),
            private_key: None,
            public_key: String::new(),
            pre_shared_key: None,
            expires_at: None,
            allowed_ips: None,
            dns: None,
            server_allowed_ips: Vec::new(),
            firewall_ips: None,
            server_endpoint: None,
            persistent_keepalive: Number::from(0_u32),
            mtu: None,
            obfuscation: PeerObfuscation::default(),
            hooks: Hooks::default(),
        }
    }

    fn moves(clients: &[Client], ipv4: &str, ipv6: &str) -> Vec<(i64, String, String)> {
        let moves = renumber(clients, ipv4.parse().unwrap(), ipv6.parse().unwrap()).unwrap();
        let moves = moves.into_iter();
        moves
            .map(|to| (to.client.0, to.ipv4.to_string(), to.ipv6.to_string()))
            .collect()
    }

    fn moved(id: i64, ipv4: &str, ipv6: &str) -> (i64, String, String) {
        (id, ipv4.to_owned(), ipv6.to_owned())
    }

    #[test]
    fn clients_that_fit_stay_where_they_are() {
        let clients = [
            client(1, "10.8.0.2", "fd00::2"),
            client(2, "10.8.0.3", "fd00::3"),
        ];
        assert_eq!(moves(&clients, "10.8.0.0/16", "fd00::/64"), []);
    }

    #[test]
    fn a_moved_client_never_takes_the_address_of_one_that_stays() {
        let clients = [
            client(1, "10.8.0.2", "fd00::2"),
            client(2, "10.9.0.2", "fd00::3"),
        ];
        assert_eq!(
            moves(&clients, "10.9.0.0/24", "fd00::/64"),
            [moved(1, "10.9.0.3", "fd00::2")]
        );
    }

    #[test]
    fn reserved_repeated_and_unreadable_addresses_are_replaced() {
        let clients = [
            client(1, "10.8.0.1", "fd00::2"),
            client(2, "10.8.0.2", "fd00:0::2"),
            client(3, "nonsense", "fd00::4"),
        ];
        assert_eq!(
            moves(&clients, "10.8.0.0/24", "fd00::/64"),
            [
                moved(1, "10.8.0.3", "fd00::2"),
                moved(2, "10.8.0.2", "fd00::3"),
                moved(3, "10.8.0.4", "fd00::4"),
            ]
        );
    }

    #[test]
    fn too_many_clients_are_refused() {
        let clients = [
            client(1, "10.8.0.2", "fd00::2"),
            client(2, "10.8.0.3", "fd00::3"),
        ];
        let subnets = ("10.9.0.0/30".parse(), "fd00::/64".parse());
        let result = renumber(&clients, subnets.0.unwrap(), subnets.1.unwrap());
        assert_eq!(result, Err(AddressError::PoolExhausted));
    }
}
