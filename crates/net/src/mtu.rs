//! Finds out how large the packets of the tunnel can be.

use std::collections::HashMap;

use serde::Deserialize;

use crate::{TunnelError, ip::ask_ip, wireguard::Report};

/// Below this, Linux removes the IPv6 addresses of an interface.
pub const SMALLEST_IPV6_MTU: u32 = 1280;
const USUAL_MTU: u32 = 1500;
/// Around every packet: an IPv6 header, a UDP header and those of the tunnel.
const TUNNEL_HEADERS: u32 = 80;

#[derive(Deserialize)]
struct Device {
    #[serde(rename = "ifname")]
    name: String,
    mtu: u32,
}

#[derive(Deserialize)]
struct Route {
    #[serde(rename = "dev")]
    device: Option<String>,
    #[serde(default)]
    metrics: Vec<Metrics>,
}

#[derive(Deserialize)]
struct Metrics {
    mtu: Option<u32>,
}

/// The largest size that fits every known way to a device, or else the way to
/// the internet.
pub fn detect(tunnel: &str, report: &Report) -> Result<u32, TunnelError> {
    let ways = Ways::look_up(tunnel)?;
    let endpoints = report
        .peers
        .iter()
        .filter_map(|peer| peer.endpoint.as_deref());
    let to_devices = endpoints.filter_map(|endpoint| {
        // A device that cannot be reached says nothing about the others.
        let routes = ask_ip(&route_to(endpoint, report)?).ok()?;
        ways.mtu(routes.first()?)
    });
    let outer = match to_devices.min() {
        Some(mtu) => mtu,
        None => ways.to_internet()?.unwrap_or(USUAL_MTU),
    };
    Ok(outer.saturating_sub(TUNNEL_HEADERS))
}

/// Asks for the way of the tunnel's own packets, which can differ from others.
fn route_to<'a>(endpoint: &'a str, report: &'a Report) -> Option<Vec<&'a str>> {
    let (host, port) = endpoint.rsplit_once(':')?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let (host, device) = match host.split_once('%') {
        Some((host, device)) => (host, Some(device)),
        None => (host, None),
    };
    let mut question = vec!["route", "get", host];
    question.extend(device.into_iter().flat_map(|device| ["oif", device]));
    if report.firewall_mark != "off" {
        question.extend(["mark", &report.firewall_mark]);
    }
    question.extend(["ipproto", "udp", "sport", &report.port, "dport", port]);
    Some(question)
}

struct Ways<'a> {
    tunnel: &'a str,
    devices: HashMap<String, u32>,
}

impl<'a> Ways<'a> {
    fn look_up(tunnel: &'a str) -> Result<Self, TunnelError> {
        let devices = ask_ip::<Device>(&["link", "show"])?.into_iter();
        Ok(Self {
            tunnel,
            devices: devices.map(|device| (device.name, device.mtu)).collect(),
        })
    }

    fn to_internet(&self) -> Result<Option<u32>, TunnelError> {
        for family in ["-4", "-6"] {
            let routes = ask_ip::<Route>(&[family, "route", "show", "default"])?;
            let mtu = routes.iter().find_map(|route| self.mtu(route));
            if mtu.is_some() {
                return Ok(mtu);
            }
        }
        Ok(None)
    }

    fn mtu(&self, route: &Route) -> Option<u32> {
        let device = route.device.as_deref()?;
        if device == self.tunnel {
            return None;
        }
        let own = route.metrics.iter().find_map(|metrics| metrics.mtu);
        own.or_else(|| self.devices.get(device).copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(firewall_mark: &str) -> Report {
        Report {
            port: "51820".to_owned(),
            firewall_mark: firewall_mark.to_owned(),
            peers: Vec::new(),
            owners: std::collections::HashMap::new(),
        }
    }

    #[test]
    fn asks_for_the_way_of_the_tunnels_own_packets() {
        let question = |endpoint, mark| route_to(endpoint, &report(mark)).unwrap().join(" ");
        assert_eq!(
            question("192.0.2.1:4000", "off"),
            "route get 192.0.2.1 ipproto udp sport 51820 dport 4000"
        );
        assert_eq!(
            question("[fe80::1%eth0]:4000", "0xca6c"),
            "route get fe80::1 oif eth0 mark 0xca6c ipproto udp sport 51820 dport 4000"
        );
    }

    #[test]
    fn a_route_can_be_narrower_than_its_device_but_never_the_tunnel_itself() {
        let devices = [("eth0", 1500), ("wg0", 1420)];
        let ways = Ways {
            tunnel: "wg0",
            devices: devices.map(|(name, mtu)| (name.to_owned(), mtu)).into(),
        };
        let mtu = |route| ways.mtu(&serde_json::from_str(route).unwrap());
        assert_eq!(mtu(r#"{"dev":"eth0"}"#), Some(1500));
        assert_eq!(
            mtu(r#"{"dev":"eth0","metrics":[{"mtu":1400}]}"#),
            Some(1400)
        );
        assert_eq!(mtu(r#"{"dev":"wg0"}"#), None);
        assert_eq!(mtu(r#"{"type":"blackhole"}"#), None);
    }
}
