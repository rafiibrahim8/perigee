//! Which routing table Linux uses for which traffic.

use std::collections::BTreeMap;

use perigee_core::address::Family;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::{
    TunnelError,
    ip::{ask_ip, ip},
    routes::{MAIN_TABLE, OUR_PROTOCOL, flag},
};

const DEFAULT_TABLE: u32 = 253;
const LOCAL_TABLE: u32 = 255;
const EVERY_BIT: u32 = u32::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OurRule {
    /// The main table still decides, except about its default route.
    IgnoreMainDefault { priority: u32 },
    /// Everything that is not marked uses this table.
    Redirect {
        priority: u32,
        mark: u32,
        table: u32,
    },
}

impl OurRule {
    fn priority(self) -> u32 {
        match self {
            Self::IgnoreMainDefault { priority } | Self::Redirect { priority, .. } => priority,
        }
    }

    pub fn add(self, family: Family) -> Result<(), TunnelError> {
        self.change(family, "add")
    }

    /// Leaves it alone if someone replaced it.
    pub fn remove(self, family: Family) -> Result<(), TunnelError> {
        let rules = read_rules(family)?.into_iter();
        let similar = rules.filter(|rule| {
            let protocol = rule.attributes.get("protocol").map(text);
            rule.priority == self.priority() && protocol.as_deref() == Some(OUR_PROTOCOL)
        });
        let similar: Vec<_> = similar.collect();
        if !similar.iter().any(|rule| rule.is(self)) {
            return Ok(());
        }
        if similar.len() > 1 {
            // Linux could remove the wrong one.
            return Err(TunnelError::Failed(format!(
                "Several {family} routing rules have the priority {}.",
                self.priority()
            )));
        }
        self.change(family, "delete")
    }

    fn change(self, family: Family, action: &str) -> Result<(), TunnelError> {
        let priority = self.priority().to_string();
        let beginning = [flag(family), "rule", action, "priority", &priority];
        let end = ["protocol", OUR_PROTOCOL];
        let command = match self {
            Self::IgnoreMainDefault { .. } => {
                let selection = ["table", "main", "suppress_prefixlength", "0"];
                ip(&[&beginning[..], &selection, &end].concat())
            }
            Self::Redirect { mark, table, .. } => {
                let (mark, table) = (mark.to_string(), table.to_string());
                let selection = ["not", "fwmark", &mark, "table", &table];
                ip(&[&beginning[..], &selection, &end].concat())
            }
        };
        Ok(command?)
    }

    /// How `ip` describes it.
    fn attributes(self) -> BTreeMap<&'static str, String> {
        let common = [
            ("src", "all".to_owned()),
            ("protocol", OUR_PROTOCOL.to_owned()),
        ];
        let own = match self {
            Self::IgnoreMainDefault { .. } => vec![
                ("table", MAIN_TABLE.to_string()),
                ("suppress_prefixlen", "0".to_owned()),
            ],
            Self::Redirect { mark, table, .. } => vec![
                ("table", table.to_string()),
                ("fwmark", format!("{mark:#x}")),
                ("not", Value::Null.to_string()),
            ],
        };
        common.into_iter().chain(own).collect()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct KernelRule {
    priority: u32,
    #[serde(flatten)]
    attributes: Map<String, Value>,
}

impl KernelRule {
    pub fn is(&self, ours: OurRule) -> bool {
        let attributes = self.attributes.iter();
        let attributes = attributes.map(|(name, value)| match name.as_str() {
            "table" => (name.as_str(), self.table().unwrap_or(0).to_string()),
            name => (name, text(value)),
        });
        self.priority == ours.priority()
            && attributes.collect::<BTreeMap<_, _>>() == ours.attributes()
    }

    /// Absent if the rule does something else than to choose a table.
    pub fn table(&self) -> Option<u32> {
        match text(self.attributes.get("table")?).as_str() {
            "main" => Some(MAIN_TABLE),
            "default" => Some(DEFAULT_TABLE),
            "local" => Some(LOCAL_TABLE),
            number => number.parse().ok(),
        }
    }

    /// Sends everything to the main table, as every Linux does.
    fn is_main(&self) -> bool {
        let mut names = self.attributes.keys();
        self.table() == Some(MAIN_TABLE)
            && self.attributes.get("src").map(text).as_deref() == Some("all")
            && names.all(|name| ["table", "src", "protocol"].contains(&name.as_str()))
    }

    fn mark(&self) -> Option<MarkRule> {
        let value = read_number(self.attributes.get("fwmark")?)?;
        let mask = self.attributes.get("fwmask");
        Some(MarkRule {
            value,
            mask: mask.map_or(Some(EVERY_BIT), read_number)?,
            is_inverted: self.attributes.contains_key("not"),
        })
    }
}

pub fn read_rules(family: Family) -> Result<Vec<KernelRule>, TunnelError> {
    ask_ip(&[flag(family), "-N", "-details", "rule", "show"])
}

/// The first of two free places directly before the main table. Any earlier
/// place could overrule what someone decided about this computer.
pub fn free_priority(rules: &[KernelRule]) -> Option<u32> {
    let main = rules.iter().find(|rule| rule.is_main())?;
    let first = main.priority.checked_sub(2).filter(|first| *first > 0)?;
    let is_taken = |rule: &KernelRule| [first, first + 1].contains(&rule.priority);
    (!rules.iter().any(is_taken)).then_some(first)
}

/// A mark that no other rule reacts to, similar to the preferred one.
pub fn free_mark(preferred: u32, rules: &[KernelRule]) -> Option<u32> {
    let marks: Vec<_> = rules.iter().filter_map(KernelRule::mark).collect();
    let (inverted, others): (Vec<_>, Vec<_>) = marks.into_iter().partition(|rule| rule.is_inverted);
    let mut candidate = Candidate {
        mark: preferred,
        fixed: 0,
    };
    // These react to every mark except their own.
    for rule in inverted {
        if (candidate.mark ^ rule.value) & candidate.fixed & rule.mask != 0 {
            return None;
        }
        candidate.mark = (candidate.mark & !rule.mask) | (rule.value & rule.mask);
        candidate.fixed |= rule.mask;
    }
    // Without any bit, packets are not marked at all.
    let unmarked = MarkRule {
        value: 0,
        mask: EVERY_BIT,
        is_inverted: false,
    };
    let avoided: Vec<_> = [unmarked].into_iter().chain(others).collect();
    candidate.avoid(&avoided)
}

#[derive(Debug, Clone, Copy)]
struct MarkRule {
    value: u32,
    mask: u32,
    is_inverted: bool,
}

#[derive(Debug, Clone, Copy)]
struct Candidate {
    mark: u32,
    /// These bits must stay as they are.
    fixed: u32,
}

impl Candidate {
    /// Changes one bit after the other until no rule matches.
    fn avoid(self, rules: &[MarkRule]) -> Option<u32> {
        let matches = |rule: &&MarkRule| (self.mark ^ rule.value) & rule.mask == 0;
        let Some(rule) = rules.iter().find(matches) else {
            return Some(self.mark);
        };
        let adjustable = rule.mask & !self.fixed;
        if adjustable == 0 {
            return None;
        }
        let bit = 1 << adjustable.trailing_zeros();
        let fixed = self.fixed | bit;
        let changed = Self {
            mark: self.mark ^ bit,
            fixed,
        };
        let unchanged = Self { fixed, ..self };
        changed.avoid(rules).or_else(|| unchanged.avoid(rules))
    }
}

/// Some versions of `ip` write numbers as text.
fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn read_number(value: &Value) -> Option<u32> {
    let text = text(value);
    match text.strip_prefix("0x") {
        Some(digits) => u32::from_str_radix(digits, 16).ok(),
        None => text.parse().ok(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn rules(rules: Value) -> Vec<KernelRule> {
        serde_json::from_value(rules).unwrap()
    }

    fn main_rule() -> Value {
        json!({"priority": 32766, "src": "all", "table": "254", "protocol": "2"})
    }

    #[test]
    fn a_changed_rule_is_not_ours() {
        let ours = OurRule::Redirect {
            priority: 32765,
            mark: 51820,
            table: 51821,
        };
        let listed = json!({"priority": 32765, "not": null, "src": "all", "fwmark": "0xca6c",
            "table": "51821", "protocol": "242"});
        let is_ours = |rule: &Value| rules(json!([rule])).iter().all(|rule| rule.is(ours));
        assert!(is_ours(&listed));
        for (name, value) in [
            ("priority", json!(32764)),
            ("src", json!("10.0.0.0")),
            ("fwmark", json!("0xca6d")),
            ("fwmask", json!("0xff")),
            ("table", json!("254")),
            ("protocol", json!("4")),
            ("iif", json!("eth0")),
        ] {
            let mut changed = listed.clone();
            changed[name] = value;
            assert!(!is_ours(&changed), "{name}");
        }
        let mut without = listed;
        without.as_object_mut().unwrap().remove("not");
        assert!(!is_ours(&without));

        let ignoring = OurRule::IgnoreMainDefault { priority: 32764 };
        let listed = json!([{"priority": 32764, "src": "all", "table": "main",
            "suppress_prefixlen": 0, "protocol": "242"}]);
        assert!(rules(listed).iter().all(|rule| rule.is(ignoring)));
    }

    #[test]
    fn both_places_before_the_main_table_must_be_free() {
        let other = |priority: u32| json!({"priority": priority, "src": "all", "table": "600"});
        let free = |others: Vec<Value>| {
            let all = others.into_iter().chain([main_rule()]).collect();
            free_priority(&rules(all))
        };
        assert_eq!(free(vec![other(32763)]), Some(32764));
        assert_eq!(free(vec![other(32764)]), None);
        assert_eq!(free(vec![other(32765)]), None);
        assert_eq!(free_priority(&rules(json!([other(5)]))), None);
        let limited = json!([{"priority": 9, "src": "10.0.0.0", "table": "254"}, main_rule()]);
        assert_eq!(free_priority(&rules(limited)), Some(32764));
        let first = json!([{"priority": 2, "src": "all", "table": "254"}]);
        assert_eq!(free_priority(&rules(first)), None);
    }

    #[test]
    fn a_free_mark_is_not_touched_by_other_rules() {
        let mark =
            |value: &str, mask: &str| json!({"priority": 80, "fwmark": value, "fwmask": mask});
        let inverted = |value: &str| json!({"priority": 79, "not": null, "fwmark": value});
        let free = |others: Value| free_mark(51820, &rules(others));
        assert_eq!(free(json!([main_rule()])), Some(51820));
        assert_eq!(
            free(json!([{"priority": 80, "fwmark": "0xca6c"}])),
            Some(51821)
        );

        let found = free(json!([mark("0x6c", "0xff"), mark("0", "0x80000000")])).unwrap();
        assert!(found & 0xff != 0x6c && found >= 0x8000_0000, "{found:#x}");
        assert_eq!(free(json!([inverted("0x80001234")])), Some(0x8000_1234));
        assert_eq!(free(json!([inverted("0x5"), inverted("0x6")])), None);
        assert_eq!(free(json!([inverted("0x5"), mark("0x5", "0xf")])), None);
        assert_eq!(free(json!([mark("0", "1"), mark("1", "1")])), None);
    }
}
