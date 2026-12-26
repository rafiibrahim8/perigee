//! Finds out how the internet sees this computer.

use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket},
    time::Duration,
};

use super::dns::{self, Record};
use crate::security::token::random_bytes;

/// `OpenDNS` answers this name with the address of whoever asks.
const WHO_AM_I: &str = "myip.opendns.com";
const OPENDNS_IPV4: IpAddr = IpAddr::V4(Ipv4Addr::new(208, 67, 222, 222));
const OPENDNS_IPV6: IpAddr = IpAddr::V6(Ipv6Addr::new(0x2620, 0x119, 0x35, 0, 0, 0, 0, 0x35));
const DNS_PORT: u16 = 53;
const LONGEST_WAIT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PublicAddresses {
    pub ipv4: Option<Ipv4Addr>,
    pub ipv6: Option<Ipv6Addr>,
    pub names: Vec<String>,
}

pub trait Names: Send + Sync {
    fn public_addresses(&self) -> PublicAddresses;
}

pub struct OpenDns;

impl Names for OpenDns {
    fn public_addresses(&self) -> PublicAddresses {
        let ipv4 = ask(OPENDNS_IPV4, WHO_AM_I, dns::Kind::A)
            .into_iter()
            .find_map(|record| match record {
                Record::V4(address) => Some(address),
                _ => None,
            });
        let ipv6 = ask(OPENDNS_IPV6, WHO_AM_I, dns::Kind::Aaaa)
            .into_iter()
            .find_map(|record| match record {
                Record::V6(address) => Some(address),
                _ => None,
            });
        let addresses = [ipv4.map(IpAddr::V4), ipv6.map(IpAddr::V6)];
        let mut names = Vec::new();
        for address in addresses.into_iter().flatten() {
            let question = dns::reverse_name(address);
            for record in ask(OPENDNS_IPV4, &question, dns::Kind::Ptr) {
                if let Record::Name(name) = record
                    && !names.contains(&name)
                {
                    names.push(name);
                }
            }
        }
        PublicAddresses { ipv4, ipv6, names }
    }
}

/// These are only suggestions, so nothing found is not an error.
fn ask(server: IpAddr, name: &str, kind: dns::Kind) -> Vec<Record> {
    try_ask(server, name, kind).unwrap_or_default()
}

fn try_ask(server: IpAddr, name: &str, kind: dns::Kind) -> Option<Vec<Record>> {
    let id = u16::from_be_bytes(*random_bytes().ok()?);
    let question = dns::question(id, name, kind)?;
    let any_port = match server {
        IpAddr::V4(_) => SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)),
        IpAddr::V6(_) => SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)),
    };
    let socket = UdpSocket::bind(any_port).ok()?;
    socket.set_read_timeout(Some(LONGEST_WAIT)).ok()?;
    // Connected, the system drops answers from anyone else.
    socket.connect((server, DNS_PORT)).ok()?;
    socket.send(&question).ok()?;
    let mut answer = [0; 1500];
    let length = socket.recv(&mut answer).ok()?;
    dns::records(answer.get(..length)?, &question, kind)
}
