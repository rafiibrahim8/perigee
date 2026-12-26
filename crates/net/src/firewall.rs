//! Limits what devices may reach through the tunnel. All rules of an address
//! family are replaced at once, so there is never a moment with only some.

mod ownership;
mod rules;

use std::fmt::Write;

use perigee_core::{
    address::{Family, Subnet},
    interface_name::InterfaceName,
    model::Client,
};

pub use self::{ownership::Ownership, rules::Permissions};
use crate::{TunnelError, iptables, peer_addresses::families, program::ProgramError};

/// Traffic to other computers, and to this one.
const ENTRANCES: [&str; 2] = ["FORWARD", "INPUT"];
/// Something else may change the firewall at the same moment.
const ATTEMPTS: usize = 3;
const TABLE: &str = "filter";
/// Needs the same abilities of the kernel as the real rules.
const TRIAL_RULES: [&str; 2] = [
    "-p tcp -m tcp --dport 1 -m comment --comment \"trial\" -j ACCEPT",
    "-m conntrack --ctstate ESTABLISHED --ctdir REPLY -j ACCEPT",
];

/// The rules for one interface.
#[derive(Debug)]
pub struct Firewall {
    filters: Vec<Filter>,
}

impl Firewall {
    pub fn new(interface: &InterfaceName, ipv6: bool) -> Self {
        let filters = families(ipv6).map(|family| Filter {
            family,
            interface: interface.clone(),
            chain: format!("WG_CLIENTS_{interface}"),
            installed: None,
        });
        Self {
            filters: filters.collect(),
        }
    }

    /// Rules that a killed panel may have left.
    pub fn left_behind(interface: &InterfaceName, ipv6: bool) -> Self {
        let mut firewall = Self::new(interface, ipv6);
        for filter in &mut firewall.filters {
            filter.installed = Some(Installed::default());
        }
        firewall
    }

    /// Whether this computer has everything that the rules need.
    pub fn is_possible(ipv6: bool) -> bool {
        families(ipv6).all(|family| match try_out(family) {
            Ok(()) => true,
            Err(problem) => {
                eprintln!("Cannot filter {family} traffic: {problem}");
                false
            }
        })
    }

    pub fn install(
        &mut self,
        permissions: Permissions,
        settled: &dyn Fn(&Client, Subnet) -> bool,
    ) -> Result<(), TunnelError> {
        for filter in &mut self.filters {
            filter.install(permissions.rules(filter.family, settled))?;
        }
        Ok(())
    }

    /// Whether the rules are as they were installed, and nothing gets past them.
    pub fn is_intact(&self) -> Result<bool, TunnelError> {
        for filter in &self.filters {
            if !filter.is_intact(&filter.read()?) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether our rules are the same as when they were installed, even if
    /// something gets past them.
    pub fn is_unchanged(&self) -> Result<bool, TunnelError> {
        for filter in &self.filters {
            if !filter.is_unchanged(&filter.read()?) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether the rules are there, and nothing gets past them.
    pub fn is_closed(&self) -> Result<bool, TunnelError> {
        let is_installed = |filter: &Filter| filter.installed.is_some();
        Ok(self.filters.iter().all(is_installed) && self.is_intact()?)
    }

    /// Whether nobody knows which rules are there.
    pub fn is_uncertain(&self) -> bool {
        let is_uncertain = |installed: &Installed| installed.listed.is_empty();
        let mut installed = self
            .filters
            .iter()
            .filter_map(|filter| filter.installed.as_ref());
        installed.any(is_uncertain)
    }

    pub fn remove(&mut self) -> Result<(), TunnelError> {
        self.filters.iter_mut().try_for_each(Filter::remove)
    }
}

/// The rules for one interface and address family.
#[derive(Debug)]
struct Filter {
    family: Family,
    interface: InterfaceName,
    chain: String,
    installed: Option<Installed>,
}

#[derive(Debug, Default)]
struct Installed {
    wanted: Vec<String>,
    /// The same rules in the words of `iptables`.
    listed: Vec<String>,
}

impl Filter {
    fn install(&mut self, wanted: Vec<String>) -> Result<(), TunnelError> {
        for attempt in 1.. {
            let current = self.read()?;
            let is_known = |installed: &Installed| installed.wanted == wanted;
            if self.installed.as_ref().is_some_and(is_known) && self.is_intact(&current) {
                return Ok(());
            }
            let changes = self.installation(&current, &wanted);
            match iptables::replace(self.family, TABLE, &changes) {
                Ok(()) => break,
                Err(problem @ ProgramError::TookTooLong { .. }) => {
                    // Nobody knows how far it got.
                    self.installed.get_or_insert_default();
                    return Err(problem.into());
                }
                Err(problem) if attempt == ATTEMPTS => return Err(problem.into()),
                Err(_) => {}
            }
        }
        self.installed = Some(Installed::default());
        let listed = self.own_rules(&self.read()?);
        // The refusal at the end is not among the wanted ones.
        if listed.len() != wanted.len() + 1 {
            let problem = "Something else changed the firewall at the same time.";
            return Err(TunnelError::Failed(problem.to_owned()));
        }
        self.installed = Some(Installed { wanted, listed });
        Ok(())
    }

    fn remove(&mut self) -> Result<(), TunnelError> {
        if self.installed.is_none() {
            return Ok(());
        }
        for attempt in 1.. {
            let changes = self.removal(&self.read()?);
            match iptables::replace(self.family, TABLE, &changes) {
                Ok(()) => break,
                Err(problem) if attempt == ATTEMPTS => return Err(problem.into()),
                Err(_) => {}
            }
        }
        self.installed = None;
        Ok(())
    }

    fn is_intact(&self, current: &[String]) -> bool {
        if self.installed.is_none() {
            return true;
        }
        let is_first = |entrance: &str| {
            let start = format!("-A {entrance} ");
            let mut rules = current.iter().filter(|rule| rule.starts_with(&start));
            let first = rules.find(|rule| !self.lets_nobody_past(rule));
            first == Some(&self.jump(entrance))
        };
        ENTRANCES.into_iter().all(is_first) && self.is_unchanged(current)
    }

    fn is_unchanged(&self, current: &[String]) -> bool {
        let installed = self.installed.as_ref();
        installed.is_none_or(|installed| self.own_rules(current) == installed.listed)
    }

    /// Rules for other interfaces and refusals may come before ours.
    fn lets_nobody_past(&self, rule: &str) -> bool {
        let refuses = rule
            .rsplit_once(" -j ")
            .is_some_and(|(_, target)| matches!(target.split(' ').next(), Some("DROP" | "REJECT")));
        // Free text only begins after this.
        let plain = rule.split(" -m ").next().unwrap_or_default();
        let concerns_another = plain.split_once(" -i ").is_some_and(|(before, rest)| {
            let interface = rest.split(' ').next().unwrap_or_default();
            !before.ends_with('!')
                && !interface.ends_with('+')
                && interface != self.interface.as_str()
        });
        refuses || concerns_another
    }

    fn installation(&self, current: &[String], wanted: &[String]) -> String {
        let Self { chain, .. } = self;
        let mut text = format!(
            ":{chain} - [0:0]\n-F {chain}\n{}{}",
            self.without_jumps(current),
            self.without_wg_easy(current)
        );
        for rule in wanted {
            let _ = writeln!(text, "-A {chain} {rule}");
        }
        let _ = writeln!(text, "-A {chain} -j DROP");
        for entrance in ENTRANCES {
            let _ = writeln!(text, "{}", self.jump(entrance).replacen("-A", "-I", 1));
        }
        text
    }

    fn removal(&self, current: &[String]) -> String {
        let mut text = self.without_jumps(current);
        let Self { chain, .. } = self;
        if current.contains(&format!("-N {chain}")) {
            let _ = writeln!(text, "-F {chain}\n-X {chain}");
        }
        text
    }

    fn without_jumps(&self, current: &[String]) -> String {
        without(&ENTRANCES.map(|entrance| self.jump(entrance)), current)
    }

    /// Without what wg-easy may have left behind for the same interface. Later,
    /// such rules belong to a tunnel that replaced ours.
    fn without_wg_easy(&self, current: &[String]) -> String {
        let name = &self.interface;
        let leftovers = ENTRANCES.map(|entrance| {
            [
                format!("-A {entrance} -i {name} -j WG_CLIENTS"),
                format!(
                    "-A {entrance} -i {name} -m comment --comment \"wg-easy rebuild {name}\" -j DROP"
                ),
            ]
        });
        without(&leftovers.concat(), current)
    }

    fn jump(&self, entrance: &str) -> String {
        format!("-A {entrance} -i {} -j {}", self.interface, self.chain)
    }

    fn own_rules(&self, current: &[String]) -> Vec<String> {
        let start = format!("-A {} ", self.chain);
        let own = current.iter().filter(|rule| rule.starts_with(&start));
        own.cloned().collect()
    }

    fn read(&self) -> Result<Vec<String>, TunnelError> {
        iptables::read(self.family, TABLE)
    }
}

/// The changes that remove these rules as often as they are there.
fn without(unwanted: &[String], current: &[String]) -> String {
    let present = current.iter().filter(|rule| unwanted.contains(rule));
    present
        .map(|rule| rule.replacen("-A", "-D", 1) + "\n")
        .collect()
}

/// In a chain that no traffic ever enters.
fn try_out(family: Family) -> Result<(), ProgramError> {
    let chain = format!("WG_TRIAL_{}", std::process::id());
    let rules = TRIAL_RULES.map(|rule| format!("-A {chain} {rule}\n"));
    let trial = format!(":{chain} - [0:0]\n{}", rules.concat());
    let result = iptables::replace(family, TABLE, &trial);
    let cleaned = iptables::replace(family, TABLE, &format!("-F {chain}\n-X {chain}\n"));
    result.and(cleaned)
}

#[cfg(test)]
mod tests;
