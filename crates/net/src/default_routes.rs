//! Sends everything through the tunnel if a device wishes so, except the
//! packets of the tunnel itself.

use std::{collections::HashSet, fmt::Write, fs, net::IpAddr};

use perigee_core::{
    address::{Family, Subnet},
    interface_name::InterfaceName,
    model::Client,
    routing_table::RoutingTable,
};
use serde::{Deserialize, Serialize};

use crate::{
    TunnelError,
    ip::{addresses_of, ip, is_unsupported},
    iptables,
    link::Link,
    peer_addresses::{families, sites},
    routes::{KernelRoute, MAIN_TABLE, OUR_PROTOCOL, Way, flag, metric_of_ours, read_routes},
    routing_rules::{KernelRule, OurRule, free_mark, free_priority, read_rules},
};

const PREFERRED_ID: u32 = 51820;
/// Zero means none, and the others have a meaning in every Linux.
const RESERVED_TABLES: [u32; 4] = [0, 253, 254, 255];
const FIREWALL_TABLES: [&str; 2] = ["mangle", "raw"];
/// Makes Linux respect marks when it checks where a packet may come from.
const RESPECT_MARKS: &str = "/proc/sys/net/ipv4/conf/all/src_valid_mark";

/// What the devices wish for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wish {
    families: Vec<Family>,
    table: RoutingTable,
}

impl Wish {
    fn nothing() -> Self {
        Self {
            families: Vec::new(),
            table: RoutingTable::Off,
        }
    }

    pub fn of(clients: &[Client], table: RoutingTable, ipv6: bool) -> Self {
        let wants_all = |family: &Family| {
            let mut sites = clients.iter().flat_map(|client| sites(client, *family));
            sites.any(Subnet::is_default_route)
        };
        let families: Vec<_> = families(ipv6).filter(wants_all).collect();
        match table {
            RoutingTable::Off => Self::nothing(),
            _ if families.is_empty() => Self::nothing(),
            RoutingTable::Id(0) => Self {
                families,
                table: RoutingTable::Id(MAIN_TABLE),
            },
            table => Self { families, table },
        }
    }
}

/// How traffic gets to a table of its own. Written down before it is used, so
/// that it can be undone after a crash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Detour {
    /// On the packets of the tunnel itself, which must not enter it again.
    mark: u32,
    table: u32,
    ipv4_priority: Option<u32>,
    ipv6_priority: Option<u32>,
}

impl Detour {
    pub fn mark(&self) -> u32 {
        self.mark
    }

    /// In the order in which they are made. Only the last one moves traffic.
    fn rules(&self, family: Family) -> Vec<OurRule> {
        let priority = match family {
            Family::V4 => self.ipv4_priority,
            Family::V6 => self.ipv6_priority,
        };
        let pair = priority.map(|priority| {
            [
                OurRule::IgnoreMainDefault { priority },
                OurRule::Redirect {
                    priority: priority + 1,
                    mark: self.mark,
                    table: self.table,
                },
            ]
        });
        pair.into_iter().flatten().collect()
    }
}

/// The default routes of one interface. The routes themselves disappear
/// together with it, but not what leads to them.
#[derive(Debug)]
pub struct DefaultRoutes {
    interface: InterfaceName,
    /// Marks our rules in the firewall. No other interface has this number.
    tag: String,
    wish: Wish,
    detour: Option<Detour>,
}

impl DefaultRoutes {
    pub fn none(link: &Link) -> Self {
        Self::left_behind(link, None)
    }

    pub fn left_behind(link: &Link, detour: Option<Detour>) -> Self {
        Self {
            interface: link.name().clone(),
            tag: format!("perigee-{}", link.index()),
            wish: Wish::nothing(),
            detour,
        }
    }

    pub fn wish(&self) -> &Wish {
        &self.wish
    }

    pub fn detour(&self) -> Option<&Detour> {
        self.detour.as_ref()
    }

    /// Whether others leave room for a new wish once this one is undone.
    pub fn can_change_to(&self, wish: &Wish) -> Result<(), TunnelError> {
        for family in &wish.families {
            match wish.table {
                RoutingTable::Id(table) => self.ensure_room_in(*family, table)?,
                _ => drop(self.free_priority(*family)?),
            }
        }
        Ok(())
    }

    /// Decides everything in advance. An administrator may have chosen a mark
    /// already.
    pub fn plan(
        &mut self,
        wish: Wish,
        chosen_mark: Option<u32>,
        ipv6: bool,
    ) -> Result<(), TunnelError> {
        if let (RoutingTable::Auto, Some(first)) = (wish.table, wish.families.first()) {
            let priority = |family| {
                let is_wanted = wish.families.contains(&family);
                is_wanted.then(|| self.free_priority(family)).transpose()
            };
            let (ipv4_priority, ipv6_priority) = (priority(Family::V4)?, priority(Family::V6)?);
            let rules = [read_rules(Family::V4)?, read_ipv6_rules(ipv6)?].concat();
            let table = free_table(chosen_mark.unwrap_or(PREFERRED_ID), &rules, ipv6)?;
            let mark = chosen_mark.or_else(|| free_mark(table, &rules));
            let mark = mark.ok_or_else(|| {
                let reason = "No firewall mark is available for automatic routing.";
                self.conflict(*first, "auto", reason)
            })?;
            self.detour = Some(Detour {
                mark,
                table,
                ipv4_priority,
                ipv6_priority,
            });
        }
        self.wish = wish;
        Ok(())
    }

    /// If this fails half way, [`Self::remove`] cleans up.
    pub fn install(&self, port: u16) -> Result<(), TunnelError> {
        for family in &self.wish.families {
            match (&self.detour, self.wish.table) {
                (Some(detour), _) => {
                    self.add_route(*family, detour.table)?;
                    self.guard(*family, detour.mark, port)?;
                    let mut rules = detour.rules(*family).into_iter();
                    rules.try_for_each(|rule| rule.add(*family))?;
                }
                (None, RoutingTable::Id(table)) => self.add_route(*family, table)?,
                (None, _) => {}
            }
        }
        Ok(())
    }

    pub fn remove(&mut self) -> Result<(), TunnelError> {
        let Some(detour) = &self.detour else {
            return Ok(());
        };
        for family in [Family::V4, Family::V6] {
            let rules = detour.rules(family);
            if rules.is_empty() {
                continue;
            }
            // In reverse, so that traffic returns before anything else changes.
            let mut rules = rules.into_iter().rev();
            rules.try_for_each(|rule| rule.remove(family))?;
            for table in FIREWALL_TABLES {
                self.remove_guards(family, table)?;
            }
        }
        self.detour = None;
        Ok(())
    }

    fn free_priority(&self, family: Family) -> Result<u32, TunnelError> {
        let ours = self.detour.as_ref().map(|detour| detour.rules(family));
        let ours = ours.unwrap_or_default();
        let is_foreign = |rule: &KernelRule| !ours.iter().any(|ours| rule.is(*ours));
        let rules: Vec<_> = read_rules(family)?.into_iter().filter(is_foreign).collect();
        free_priority(&rules).ok_or_else(|| {
            let reason = "No available routing rule priorities between host policy and the main \
                          table.";
            self.conflict(family, "auto", reason)
        })
    }

    fn ensure_room_in(&self, family: Family, table: u32) -> Result<(), TunnelError> {
        let mut routes = read_default_routes(family, table)?;
        routes.retain(|route| !route.leads_directly_to(&self.interface));
        match Way::of(&routes, &self.interface) {
            Way::Elsewhere { metric } if metric <= metric_of_ours(family) => {
                let reason = "An existing route conflicts with this default.";
                Err(self.conflict(family, &table.to_string(), reason))
            }
            _ => Ok(()),
        }
    }

    fn add_route(&self, family: Family, table: u32) -> Result<(), TunnelError> {
        self.ensure_room_in(family, table)?;
        let routes = read_default_routes(family, table)?;
        if Way::of(&routes, &self.interface) == Way::Tunnel {
            return Ok(());
        }
        let (table, metric) = (table.to_string(), metric_of_ours(family).to_string());
        let destination = ["default", "dev", self.interface.as_str(), "table", &table];
        let details = ["protocol", OUR_PROTOCOL, "metric", &metric];
        ip(&[&[flag(family), "route", "add"], &destination[..], &details].concat())?;
        Ok(())
    }

    /// The answers of the tunnel have to leave the way they came, and nobody
    /// outside may pretend to be inside.
    fn guard(&self, family: Family, mark: u32, port: u16) -> Result<(), TunnelError> {
        let comment = format!("-m comment --comment {}", self.tag);
        let outside = format!("! -i {}", self.interface);
        let mut marks = String::new();
        if family == Family::V4 {
            respect_marks()?;
            // Before the rule below, which is for devices that are known already.
            let _ = writeln!(
                marks,
                "-I PREROUTING {outside} -p udp -m udp --dport {port} -m addrtype --dst-type \
                 LOCAL -m mark --mark 0 {comment} -j MARK --set-mark {mark}"
            );
        }
        let _ = writeln!(
            marks,
            "-I PREROUTING -p udp {comment} -j CONNMARK --restore-mark\n-I POSTROUTING -p udp -m \
             mark --mark {mark} {comment} -j CONNMARK --save-mark"
        );
        iptables::replace(family, "mangle", &marks)?;
        let own = addresses_of(&self.interface)?.into_iter();
        let own = own.filter(|address| match address {
            IpAddr::V4(_) => family == Family::V4,
            IpAddr::V6(_) => family == Family::V6,
        });
        let refusals = own.map(|address| {
            format!(
                "-I PREROUTING {outside} -d {address} -m addrtype ! --src-type LOCAL {comment} \
                 -j DROP\n"
            )
        });
        iptables::replace(family, "raw", &refusals.collect::<String>())?;
        Ok(())
    }

    fn remove_guards(&self, family: Family, table: &str) -> Result<(), TunnelError> {
        let tag = format!(" --comment {} ", self.tag);
        let current = iptables::read(family, table)?.into_iter();
        let ours = current.filter(|rule| rule.starts_with("-A ") && rule.contains(&tag));
        let removals = ours.map(|rule| rule.replacen("-A", "-D", 1) + "\n");
        let removals: String = removals.collect();
        if !removals.is_empty() {
            iptables::replace(family, table, &removals)?;
        }
        Ok(())
    }

    fn conflict(&self, family: Family, table: &str, reason: &str) -> TunnelError {
        let everything = match family {
            Family::V4 => "0.0.0.0/0",
            Family::V6 => "::/0",
        };
        TunnelError::DefaultRouteTaken(format!(
            "Could not start {} with {everything} in table {table}. {reason} Maintenance will \
             retry.",
            self.interface
        ))
    }
}

/// Our packets may leave through IPv6 even if the devices do not use it.
fn read_ipv6_rules(ipv6: bool) -> Result<Vec<KernelRule>, TunnelError> {
    match read_rules(Family::V6) {
        Err(TunnelError::Failed(reason)) if !ipv6 && is_unsupported(&reason) => Ok(Vec::new()),
        rules => rules,
    }
}

fn free_table(preferred: u32, rules: &[KernelRule], ipv6: bool) -> Result<u32, TunnelError> {
    let used = rules.iter().filter_map(KernelRule::table);
    let used: HashSet<_> = used.chain(RESERVED_TABLES).collect();
    let mut table = preferred;
    loop {
        if !used.contains(&table) && is_empty(table, ipv6)? {
            return Ok(table);
        }
        table = table.checked_add(1).unwrap_or(1);
    }
}

fn is_empty(table: u32, ipv6: bool) -> Result<bool, TunnelError> {
    for family in families(ipv6) {
        if !read_routes(family, &["table", &table.to_string()])?.is_empty() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The network device through which this computer reaches the internet.
pub fn way_out() -> Result<Option<String>, TunnelError> {
    let routes = read_default_routes(Family::V4, MAIN_TABLE)?;
    let best = routes.iter().min_by_key(|route| route.metric());
    Ok(best.and_then(KernelRoute::device).map(str::to_owned))
}

fn read_default_routes(family: Family, table: u32) -> Result<Vec<KernelRoute>, TunnelError> {
    let selection = ["table", &table.to_string(), "exact", "default"];
    let routes = read_routes(family, &selection)?.into_iter();
    let is_default = |route: &KernelRoute| route.is_default() && !route.is_limited();
    Ok(routes.filter(is_default).collect())
}

fn respect_marks() -> Result<(), TunnelError> {
    let is_on = fs::read_to_string(RESPECT_MARKS).is_ok_and(|setting| setting.trim() == "1");
    if is_on {
        return Ok(());
    }
    fs::write(RESPECT_MARKS, "1").map_err(|error| {
        TunnelError::Failed(format!(
            "Could not set net.ipv4.conf.all.src_valid_mark to 1, which a default route needs: \
             {error}"
        ))
    })
}
