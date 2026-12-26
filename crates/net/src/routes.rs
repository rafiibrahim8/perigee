//! Tells this computer which addresses are behind the tunnel.

use std::collections::{HashMap, HashSet};

use perigee_core::{
    address::{Family, Subnet},
    interface_name::InterfaceName,
    model::Client,
    routing_table::RoutingTable,
};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::{
    TunnelError,
    ip::{ask_ip, ip},
    peer_addresses::{families, own_address, sites},
};

pub const MAIN_TABLE: u32 = 254;
/// Marks what the panel made, like wg-easy does.
pub const OUR_PROTOCOL: &str = "242";
const NO_SUCH_TABLE: &str = "FIB table does not exist";
/// What `ip` shows about a route that has nothing except what we gave it.
const OUR_ATTRIBUTES: [&str; 6] = ["table", "protocol", "scope", "flags", "type", "pref"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Route {
    destination: Subnet,
    table: u32,
}

/// The routes through one interface. They disappear together with it.
#[derive(Debug)]
pub struct Routes {
    interface: InterfaceName,
    /// Another program may have made one that looks the same, so looks alone
    /// prove nothing.
    owned: HashSet<Route>,
}

impl Routes {
    pub fn new(interface: InterfaceName) -> Self {
        Self {
            interface,
            owned: HashSet::new(),
        }
    }

    /// One route that is not possible does not keep the others from working.
    pub fn follow(
        &mut self,
        setting: RoutingTable,
        clients: &[Client],
        ipv6: bool,
    ) -> Result<(), TunnelError> {
        let wanted = wanted_routes(setting, clients, ipv6);
        let is_obsolete = |route: &&Route| !wanted.contains(route);
        let obsolete: Vec<_> = self.owned.iter().filter(is_obsolete).copied().collect();
        // Before the others, because they may hide that another one is needed.
        let withdrawn = obsolete.into_iter().map(|route| self.withdraw(route));
        let mut results: Vec<_> = withdrawn.collect();
        for family in families(ipv6) {
            let is_of_family = |route: &&Route| route.destination.family() == family;
            let routes: Vec<_> = wanted.iter().filter(is_of_family).collect();
            let Some(first) = routes.first() else {
                continue;
            };
            let mut known = KnownRoutes::read(family, &["table", &first.table.to_string()])?;
            let is_covered_enough = setting == RoutingTable::Auto;
            let installed = routes
                .into_iter()
                .map(|route| self.install(*route, is_covered_enough, &mut known));
            results.extend(installed);
        }
        results.into_iter().collect()
    }

    fn install(
        &mut self,
        route: Route,
        is_covered_enough: bool,
        known: &mut KnownRoutes,
    ) -> Result<(), TunnelError> {
        let Route { destination, table } = route;
        let (found, routes) = known.closest(destination);
        let is_exact = found == destination;
        let is_ours = |known: &KernelRoute| known.is_ours(&self.interface, destination.family());
        if !is_exact || !routes.iter().any(is_ours) {
            self.owned.remove(&route);
        }
        let way = Way::of(routes, &self.interface);
        if way == Way::Tunnel && (is_exact || is_covered_enough) {
            return Ok(());
        }
        let is_taken = |metric| metric <= metric_of_ours(destination.family());
        if is_exact && matches!(way, Way::Elsewhere { metric } if is_taken(metric)) {
            return Err(TunnelError::RouteTaken(format!(
                "Settings saved. Could not install {destination} on {} in table {table}. An \
                 existing route conflicts with this subnet. Maintenance will retry.",
                self.interface
            )));
        }
        self.change("add", route, &[])?;
        self.owned.insert(route);
        known.add_ours(destination, &self.interface);
        Ok(())
    }

    fn withdraw(&mut self, route: Route) -> Result<(), TunnelError> {
        let Route { destination, table } = route;
        let family = destination.family();
        let (table, exact) = (table.to_string(), destination.to_string());
        let known = KnownRoutes::read(family, &["table", &table, "exact", &exact])?;
        let is_ours = |known: &KernelRoute| known.is_ours(&self.interface, family);
        if known.closest(destination).1.iter().any(is_ours) {
            let metric = metric_of_ours(family).to_string();
            self.change("delete", route, &["metric", &metric])?;
        }
        self.owned.remove(&route);
        Ok(())
    }

    fn change(&self, action: &str, route: Route, details: &[&str]) -> Result<(), TunnelError> {
        let (destination, table) = (route.destination.to_string(), route.table.to_string());
        let command = [
            flag(route.destination.family()),
            "route",
            action,
            &destination,
            "dev",
            self.interface.as_str(),
            "table",
            &table,
            "protocol",
            OUR_PROTOCOL,
        ];
        Ok(ip(&[&command, details].concat())?)
    }
}

/// Large networks first, because they may cover small ones.
fn wanted_routes(setting: RoutingTable, clients: &[Client], ipv6: bool) -> Vec<Route> {
    let table = match setting {
        RoutingTable::Off => return Vec::new(),
        RoutingTable::Auto | RoutingTable::Id(0) => MAIN_TABLE,
        RoutingTable::Id(table) => table,
    };
    let destinations = clients.iter().flat_map(|client| {
        let of_family = |family| {
            own_address(client, family)
                .into_iter()
                .chain(sites(client, family))
        };
        families(ipv6).flat_map(of_family).collect::<Vec<_>>()
    });
    let destinations = destinations.filter(|destination| !destination.is_default_route());
    let mut destinations: Vec<_> = destinations.collect();
    let mut seen = HashSet::new();
    destinations.retain(|destination| seen.insert(*destination));
    destinations.sort_by_key(|destination| destination.prefix());
    let routes = destinations.into_iter();
    routes
        .map(|destination| Route { destination, table })
        .collect()
}

pub fn flag(family: Family) -> &'static str {
    match family {
        Family::V4 => "-4",
        Family::V6 => "-6",
    }
}

/// What Linux uses if nobody chooses one.
pub fn metric_of_ours(family: Family) -> u32 {
    match family {
        Family::V4 => 0,
        Family::V6 => 1024,
    }
}

/// Where traffic goes if several routes have the same destination.
#[derive(Debug, PartialEq, Eq)]
pub enum Way {
    Nowhere,
    Tunnel,
    Elsewhere { metric: u32 },
}

impl Way {
    /// Linux prefers the lowest metric.
    pub fn of(routes: &[KernelRoute], interface: &InterfaceName) -> Self {
        let Some(metric) = routes.iter().map(|route| route.metric).min() else {
            return Self::Nowhere;
        };
        let mut preferred = routes.iter().filter(|route| route.metric == metric);
        if preferred.all(|route| route.leads_directly_to(interface)) {
            Self::Tunnel
        } else {
            Self::Elsewhere { metric }
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct KernelRoute {
    #[serde(rename = "dst")]
    destination: String,
    #[serde(rename = "dev")]
    device: Option<String>,
    #[serde(default)]
    metric: u32,
    #[serde(flatten)]
    attributes: Map<String, Value>,
}

impl KernelRoute {
    pub fn is_default(&self) -> bool {
        self.destination == "default"
    }

    pub fn device(&self) -> Option<&str> {
        self.device.as_deref()
    }

    pub fn metric(&self) -> u32 {
        self.metric
    }

    /// Only for traffic from certain addresses.
    pub fn is_limited(&self) -> bool {
        self.attributes.contains_key("from")
    }

    pub fn leads_directly_to(&self, interface: &InterfaceName) -> bool {
        let is_indirect = ["gateway", "via", "nexthops"]
            .into_iter()
            .any(|name| self.attributes.contains_key(name));
        let kind = self.attribute("type");
        self.device.as_deref() == Some(interface.as_str())
            && !is_indirect
            && matches!(kind.as_deref(), None | Some("1" | "unicast"))
    }

    /// Whether nobody replaced or changed it since we made it.
    fn is_ours(&self, interface: &InterfaceName, family: Family) -> bool {
        let scope = match family {
            Family::V4 => "253",
            Family::V6 => "0",
        };
        let has_flags = match self.attributes.get("flags") {
            Some(Value::Array(flags)) => !flags.is_empty(),
            other => other.is_some(),
        };
        let mut names = self.attributes.keys();
        let preference = self.attribute("pref");
        self.leads_directly_to(interface)
            && self.metric == metric_of_ours(family)
            && self.attribute("protocol").as_deref() == Some(OUR_PROTOCOL)
            && self.attribute("scope").as_deref() == Some(scope)
            && matches!(preference.as_deref(), None | Some("medium"))
            && !has_flags
            && names.all(|name| OUR_ATTRIBUTES.contains(&name.as_str()))
    }

    /// Some versions of `ip` write numbers as text.
    fn attribute(&self, name: &str) -> Option<String> {
        match self.attributes.get(name)? {
            Value::String(text) => Some(text.clone()),
            other => Some(other.to_string()),
        }
    }
}

/// Asks with `ip route show`. A table does not exist until its first route.
pub fn read_routes(family: Family, selection: &[&str]) -> Result<Vec<KernelRoute>, TunnelError> {
    let command = [flag(family), "-N", "-details", "route", "show"];
    match ask_ip(&[&command, selection].concat()) {
        Err(TunnelError::Failed(reason)) if reason.contains(NO_SUCH_TABLE) => Ok(Vec::new()),
        answer => answer,
    }
}

/// Finds routes quickly, however many there are.
#[derive(Debug, Default)]
struct KnownRoutes(HashMap<Subnet, Vec<KernelRoute>>);

impl KnownRoutes {
    fn read(family: Family, selection: &[&str]) -> Result<Self, TunnelError> {
        Ok(Self::from(read_routes(family, selection)?))
    }

    /// The smallest network with a route that includes the destination.
    fn closest(&self, destination: Subnet) -> (Subnet, &[KernelRoute]) {
        let larger = (1..=destination.prefix()).rev();
        let mut larger = larger.map(|prefix| destination.widened(prefix));
        let found = larger.find_map(|network| Some((network, self.0.get(&network)?.as_slice())));
        found.unwrap_or((destination, &[]))
    }

    fn add_ours(&mut self, destination: Subnet, interface: &InterfaceName) {
        let route = KernelRoute {
            destination: destination.to_string(),
            device: Some(interface.to_string()),
            metric: metric_of_ours(destination.family()),
            attributes: Map::new(),
        };
        self.0.entry(destination).or_default().push(route);
    }
}

impl From<Vec<KernelRoute>> for KnownRoutes {
    fn from(routes: Vec<KernelRoute>) -> Self {
        let mut known = Self::default();
        for route in routes {
            let destination = route.destination.parse::<Subnet>();
            if let Ok(destination) = destination
                && !route.is_limited()
            {
                known.0.entry(destination).or_default().push(route);
            }
        }
        known
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn wg0() -> InterfaceName {
        "wg0".parse().unwrap()
    }

    fn route(value: Value) -> KernelRoute {
        serde_json::from_value(value).unwrap()
    }

    fn ours() -> Value {
        json!({"type": "1", "dst": "192.168.7.0/24", "dev": "wg0", "protocol": "242",
            "scope": "253", "flags": []})
    }

    #[test]
    fn a_changed_route_is_not_ours() {
        assert!(route(ours()).is_ours(&wg0(), Family::V4));
        for (name, value) in [
            ("dev", json!("eth0")),
            ("protocol", json!("4")),
            ("metric", json!(5)),
            ("scope", json!("0")),
            ("type", json!("7")),
            ("flags", json!(["onlink"])),
            ("prefsrc", json!("10.8.0.1")),
            ("gateway", json!("10.8.0.9")),
            ("metrics", json!([{"mtu": 1400}])),
        ] {
            let mut changed = ours();
            changed[name] = value;
            assert!(!route(changed).is_ours(&wg0(), Family::V4), "{name}");
        }
        let ipv6 = json!({"type": "1", "dst": "fd77::/64", "dev": "wg0", "protocol": "242",
            "scope": "0", "metric": 1024, "flags": [], "pref": "medium"});
        assert!(route(ipv6.clone()).is_ours(&wg0(), Family::V6));
        let mut changed = ipv6;
        changed["pref"] = json!("high");
        assert!(!route(changed).is_ours(&wg0(), Family::V6));
    }

    #[test]
    fn the_lowest_metric_decides_the_way() {
        let to = |device: &str, metric: u32| {
            route(json!({"dst": "10.0.0.0/8", "dev": device, "metric": metric}))
        };
        let way = |routes: &[KernelRoute]| Way::of(routes, &wg0());
        assert_eq!(way(&[]), Way::Nowhere);
        assert_eq!(way(&[to("eth0", 9), to("wg0", 5)]), Way::Tunnel);
        assert_eq!(
            way(&[to("eth0", 5), to("wg0", 9)]),
            Way::Elsewhere { metric: 5 }
        );
        assert_eq!(
            way(&[to("eth0", 5), to("wg0", 5)]),
            Way::Elsewhere { metric: 5 }
        );
    }

    #[test]
    fn the_closest_network_is_found() {
        let known = |destination: &str| route(json!({"dst": destination, "dev": "wg0"}));
        let limited = route(json!({"dst": "10.1.2.0/24", "from": "10.9.0.0/16", "dev": "eth0"}));
        let known = KnownRoutes::from(vec![
            known("default"),
            known("10.0.0.0/8"),
            known("10.1.0.0/16"),
            known("10.1.2.3"),
            limited,
        ]);
        let closest = |destination: &str| {
            let (found, routes) = known.closest(destination.parse().unwrap());
            (found.to_string(), routes.len())
        };
        assert_eq!(closest("10.1.2.0/24"), ("10.1.0.0/16".to_owned(), 1));
        assert_eq!(closest("10.1.2.3/32"), ("10.1.2.3/32".to_owned(), 1));
        assert_eq!(closest("10.0.0.0/8"), ("10.0.0.0/8".to_owned(), 1));
        assert_eq!(closest("11.0.0.0/8"), ("11.0.0.0/8".to_owned(), 0));
    }
}
