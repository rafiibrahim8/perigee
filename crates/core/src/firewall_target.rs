use std::str::FromStr;

use thiserror::Error;

use crate::{address::Subnet, endpoint::parse_port};

#[derive(Debug, Error, PartialEq, Eq)]
#[error("not a firewall target")]
pub struct InvalidFirewallTarget;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Tcp,
    Udp,
}

/// What a client may reach, such as `10.0.0.0/8`, `10.0.0.1:443` or
/// `[fd00::1]:53/udp`. Without a transport, a port covers TCP and UDP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirewallTarget {
    pub destination: Subnet,
    pub port: Option<u16>,
    pub transport: Option<Transport>,
}

impl FromStr for FirewallTarget {
    type Err = InvalidFirewallTarget;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (target, transport) = split_transport(text);
        if let Ok(destination) = without_brackets(target).parse() {
            let is_complete = transport.is_none();
            return is_complete
                .then_some(Self {
                    destination,
                    port: None,
                    transport,
                })
                .ok_or(InvalidFirewallTarget);
        }
        let (host, port) = target.rsplit_once(':').ok_or(InvalidFirewallTarget)?;
        let is_bare_ipv6 = host.contains(':') && !host.starts_with('[');
        if is_bare_ipv6 {
            return Err(InvalidFirewallTarget);
        }
        Ok(Self {
            destination: without_brackets(host)
                .parse()
                .map_err(|_| InvalidFirewallTarget)?,
            port: Some(parse_port(port).ok_or(InvalidFirewallTarget)?),
            transport,
        })
    }
}

fn split_transport(text: &str) -> (&str, Option<Transport>) {
    if let Some((target, name)) = text.rsplit_once('/') {
        if name.eq_ignore_ascii_case("tcp") {
            return (target, Some(Transport::Tcp));
        }
        if name.eq_ignore_ascii_case("udp") {
            return (target, Some(Transport::Udp));
        }
    }
    (text, None)
}

fn without_brackets(text: &str) -> &str {
    text.strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(
        destination: &str,
        port: Option<u16>,
        transport: Option<Transport>,
    ) -> FirewallTarget {
        FirewallTarget {
            destination: destination.parse().unwrap(),
            port,
            transport,
        }
    }

    #[test]
    fn reads_every_supported_form() {
        for (text, expected) in [
            ("10.0.0.0/8", target("10.0.0.0/8", None, None)),
            ("fd00::1", target("fd00::1", None, None)),
            ("[fd00::1]", target("fd00::1", None, None)),
            ("10.0.0.1:443", target("10.0.0.1", Some(443), None)),
            (
                "10.0.0.1:443/TCP",
                target("10.0.0.1", Some(443), Some(Transport::Tcp)),
            ),
            (
                "[fd00::/64]:53/udp",
                target("fd00::/64", Some(53), Some(Transport::Udp)),
            ),
        ] {
            assert_eq!(text.parse(), Ok(expected), "{text}");
        }
    }

    #[test]
    fn rejects_ambiguous_and_injected_text() {
        for text in [
            "",
            "10.0.0.1/tcp",
            "fd00::1:80/tcp",
            "::1]:80",
            "10.0.0.1:0",
            "10.0.0.1;id",
            "10.0.0.1:80 -j ACCEPT",
        ] {
            assert!(text.parse::<FirewallTarget>().is_err(), "{text}");
        }
    }
}
