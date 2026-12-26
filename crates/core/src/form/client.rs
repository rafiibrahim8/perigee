use std::collections::HashSet;

use serde_json::Value;

use super::{Fields, Form, Valid, obfuscation, problem::Problem, rule, settings::hooks};
use crate::{
    address::{Address, Family},
    model::{Client, ClientId, ClientLimits, Hooks, PeerObfuscation},
    permission::{Action, UserId},
};

const NAME: &str = "validation.client.name";
const LARGEST_SELECTION: u32 = 100;
const LARGEST_PAGE: u32 = 100;
const DEFAULT_PAGE: u32 = 25;

form! {
    pub struct ClientCreate {
        name: String = required("name", rule::filled_line(NAME)),
        expires_at: Option<String> = required("expiresAt", rule::nullable(rule::expiry)),
        ..public_key: Option<String> = chosen_public_key,
    }
}

/// Only devices that made their own keys send one.
fn chosen_public_key(fields: &mut Fields) -> Valid<Option<String>> {
    fields
        .optional("publicKey", rule::public_key_or_blank)
        .map(Option::flatten)
}

form! {
    pub struct ClientUpdate {
        name: String = required("name", rule::filled_line(NAME)),
        enabled: bool = required("enabled", rule::switch),
        expires_at: Option<String> = required("expiresAt", rule::nullable(rule::expiry)),
        ipv4_address: Address = required(
            "ipv4Address",
            rule::address(Family::V4, "validation.client.address4")
        ),
        ipv6_address: Address = required(
            "ipv6Address",
            rule::address(Family::V6, "validation.client.address6")
        ),
        allowed_ips: Option<Vec<String>> = required("allowedIps", rule::nullable(rule::allowed_ips)),
        server_allowed_ips: Vec<String> = required(
            "serverAllowedIps",
            rule::list(rule::address_or_subnet)
        ),
        firewall_ips: Option<Vec<String>> = required(
            "firewallIps",
            rule::nullable(rule::list(rule::firewall_target))
        ),
        mtu: Option<u32> = required("mtu", rule::nullable(rule::mtu)),
        persistent_keepalive: u32 = required("persistentKeepalive", rule::keepalive),
        server_endpoint: Option<String> = required("serverEndpoint", rule::nullable(rule::endpoint)),
        dns: Option<Vec<String>> = required("dns", rule::nullable(rule::dns)),
        ..hooks: Hooks = hooks,
        ..obfuscation: PeerObfuscation = obfuscation::peer,
    }
}

impl ClientUpdate {
    /// Every permission that saving this update over the current client takes.
    pub fn required_actions(&self, current: &Client) -> Vec<Action> {
        let mut actions = vec![Action::UpdateClient {
            owner: current.owner,
        }];
        if self.limits() != current.limits() {
            actions.push(Action::ChangeClientLimits);
        }
        if self.server_allowed_ips != current.server_allowed_ips
            || self.server_endpoint != current.server_endpoint
        {
            actions.push(Action::ChangeServerRoutes);
        }
        actions
    }

    fn limits(&self) -> ClientLimits<'_> {
        ClientLimits {
            enabled: self.enabled,
            expires_at: self.expires_at.as_deref(),
            firewall_ips: self.firewall_ips.as_deref().unwrap_or_default(),
            allowed_ips: self.allowed_ips.as_deref(),
            addresses: [Some(self.ipv4_address), Some(self.ipv6_address)],
        }
    }
}

form! {
    /// Names the key it replaces, so a stale page cannot undo a newer change.
    pub struct ClientPublicKeyChange {
        current: String = required("currentPublicKey", rule::saved_key),
        new: String = required("publicKey", rule::public_key),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum KeyModeChange {
    Managed { current: String },
    Device(ClientPublicKeyChange),
}

impl Form for KeyModeChange {
    fn read(fields: &mut Fields) -> Valid<Self> {
        let is_managed = rule::choice(&[("managed", true), ("device", false)]);
        if fields.required("mode", is_managed)? {
            let current = fields.required("currentPublicKey", rule::saved_key)?;
            Some(Self::Managed { current })
        } else {
            ClientPublicKeyChange::read(fields).map(Self::Device)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkAction {
    Enable,
    Disable,
    Delete,
}

impl BulkAction {
    /// The permission it takes for a client of this owner.
    pub fn required_action(self, owner: UserId) -> Action {
        match self {
            Self::Enable | Self::Disable => Action::ChangeClientLimits,
            Self::Delete => Action::DeleteClient { owner },
        }
    }
}

form! {
    pub struct ClientBulk {
        action: BulkAction = required("action", rule::choice(&[
            ("enable", BulkAction::Enable),
            ("disable", BulkAction::Disable),
            ("delete", BulkAction::Delete),
        ])),
        clients: HashSet<ClientId> = required("clientIds", selected_clients),
    }
}

form! {
    /// The client that an address names.
    pub struct ClientChoice {
        client: ClientId = required("clientId", number_in_address),
    }
}

fn number_in_address(value: &Value) -> Result<ClientId, Problem> {
    let number = value.as_str().and_then(|text| text.parse().ok());
    number.map(ClientId).ok_or(Problem::Required)
}

fn selected_clients(value: &Value) -> Result<HashSet<ClientId>, Problem> {
    let entries = value.as_array().ok_or(Problem::Required)?;
    let count = u32::try_from(entries.len()).unwrap_or(u32::MAX);
    rule::whole_number(None, 1..=LARGEST_SELECTION)(&count.into())?;
    let id = rule::whole_number(None, 1..=u32::MAX);
    entries
        .iter()
        .map(|entry| id(entry).map(|id| ClientId(id.into())))
        .collect()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SortDirection {
    #[default]
    Ascending,
    Descending,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SortField {
    #[default]
    Name,
    CreatedAt,
    Ipv4Address,
    ExpiresAt,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StatusFilter {
    #[default]
    All,
    Enabled,
    Disabled,
    Online,
    Offline,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ExpiryFilter {
    #[default]
    All,
    Permanent,
    Expiring,
    Expired,
}

form! {
    pub struct ClientQuery {
        filter: Option<String> = optional("filter", rule::free_text),
        direction: Option<SortDirection> = optional("sort", rule::choice(&[
            ("asc", SortDirection::Ascending),
            ("desc", SortDirection::Descending),
        ])),
        sort_by: Option<SortField> = optional("sortBy", rule::choice(&[
            ("name", SortField::Name),
            ("createdAt", SortField::CreatedAt),
            ("ipv4Address", SortField::Ipv4Address),
            ("expiresAt", SortField::ExpiresAt),
        ])),
        status: Option<StatusFilter> = optional("status", rule::choice(&[
            ("all", StatusFilter::All),
            ("enabled", StatusFilter::Enabled),
            ("disabled", StatusFilter::Disabled),
            ("online", StatusFilter::Online),
            ("offline", StatusFilter::Offline),
        ])),
        expiry: Option<ExpiryFilter> = optional("expiry", rule::choice(&[
            ("all", ExpiryFilter::All),
            ("permanent", ExpiryFilter::Permanent),
            ("expiring", ExpiryFilter::Expiring),
            ("expired", ExpiryFilter::Expired),
        ])),
        ..page: u32 = page,
        ..page_size: u32 = page_size,
    }
}

fn page(fields: &mut Fields) -> Valid<u32> {
    let page = fields.optional("page", rule::number_in_query(1..=u32::MAX))?;
    Some(page.unwrap_or(1))
}

fn page_size(fields: &mut Fields) -> Valid<u32> {
    let size = fields.optional("pageSize", rule::number_in_query(1..=LARGEST_PAGE))?;
    Some(size.unwrap_or(DEFAULT_PAGE))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::number::Number;

    const OWNER: UserId = UserId(2);

    fn current() -> Client {
        Client {
            id: ClientId(1),
            owner: OWNER,
            name: "Laptop".to_owned(),
            enabled: true,
            ipv4_address: "10.8.0.2".to_owned(),
            ipv6_address: "fd00::2".to_owned(),
            private_key: None,
            public_key: String::new(),
            pre_shared_key: None,
            expires_at: Some("2027-01-01".to_owned()),
            allowed_ips: Some(vec!["10.0.0.0/8".to_owned()]),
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

    fn actions_after(changes: &Value, current: &Client) -> Vec<Action> {
        let mut body = json!({
            "name": "Laptop", "enabled": true, "expiresAt": "2027-01-01",
            "ipv4Address": "10.8.0.2", "ipv6Address": "fd00::2",
            "preUp": "", "postUp": "", "preDown": "", "postDown": "",
            "allowedIps": ["10.0.0.0/8"], "serverAllowedIps": [], "firewallIps": null,
            "mtu": null, "persistentKeepalive": 0, "serverEndpoint": null, "dns": null,
            "jC": null, "jMin": null, "jMax": null,
            "i1": null, "i2": null, "i3": null, "i4": null, "i5": null,
            "contentPaddingAddition": null, "rekeyAfterTime": null, "rekeyTimeout": null,
            "rejectAfterTime": null, "keepaliveTimeout": null, "maxHandshakeAttempts": null,
            "disableCookies": null,
        });
        let changes = changes.as_object().unwrap().clone();
        body.as_object_mut().unwrap().extend(changes);
        ClientUpdate::parse(&body)
            .unwrap()
            .required_actions(current)
    }

    const UPDATE: Action = Action::UpdateClient { owner: OWNER };

    #[test]
    fn owners_may_change_what_does_not_lift_a_limit() {
        let changes = json!({
            "name": "Phone", "dns": ["9.9.9.9"], "mtu": 1300, "ipv6Address": "FD00:0::2",
        });
        assert_eq!(actions_after(&changes, &current()), [UPDATE]);
    }

    #[test]
    fn lifting_a_limit_takes_an_administrator() {
        for changes in [
            json!({ "enabled": false }),
            json!({ "expiresAt": null }),
            json!({ "firewallIps": ["0.0.0.0/0"] }),
            json!({ "allowedIps": ["0.0.0.0/0"] }),
            json!({ "allowedIps": null }),
            json!({ "ipv4Address": "10.8.0.9" }),
            json!({ "ipv6Address": "fd00::9" }),
            json!({ "firewallIps": [], "allowedIps": ["0.0.0.0/0"] }),
        ] {
            let actions = actions_after(&changes, &current());
            assert_eq!(actions, [UPDATE, Action::ChangeClientLimits], "{changes}");
        }
    }

    #[test]
    fn owners_cannot_switch_a_disabled_client_back_on() {
        let current = Client {
            enabled: false,
            ..current()
        };
        let actions = actions_after(&json!({ "enabled": true }), &current);
        assert_eq!(actions, [UPDATE, Action::ChangeClientLimits]);
        assert_eq!(
            actions_after(&json!({ "enabled": false }), &current),
            [UPDATE]
        );
    }

    #[test]
    fn owners_cannot_prepare_a_wider_list_for_when_the_rules_are_cleared() {
        for rules in [json!([]), json!(["10.0.0.1"])] {
            let current = Client {
                firewall_ips: Some(serde_json::from_value(rules.clone()).unwrap()),
                ..current()
            };
            let changes = json!({ "firewallIps": rules, "allowedIps": ["0.0.0.0/0"] });
            let actions = actions_after(&changes, &current);
            assert_eq!(actions, [UPDATE, Action::ChangeClientLimits]);
        }
    }

    #[test]
    fn copying_the_allowed_ips_into_firewall_rules_takes_an_administrator() {
        let changes = json!({ "firewallIps": ["10.0.0.0/8"] });
        let actions = actions_after(&changes, &current());
        assert_eq!(actions, [UPDATE, Action::ChangeClientLimits]);
    }

    #[test]
    fn no_rules_and_an_empty_list_are_the_same() {
        let changes = json!({ "firewallIps": [] });
        assert_eq!(actions_after(&changes, &current()), [UPDATE]);
    }

    #[test]
    fn switching_many_clients_takes_the_same_permission_as_switching_one() {
        let limits = Action::ChangeClientLimits;
        let delete = Action::DeleteClient { owner: OWNER };
        for (action, expected) in [
            (BulkAction::Enable, limits),
            (BulkAction::Disable, limits),
            (BulkAction::Delete, delete),
        ] {
            assert_eq!(action.required_action(OWNER), expected);
        }
    }

    #[test]
    fn server_routes_take_an_administrator() {
        for changes in [
            json!({ "serverAllowedIps": ["192.168.0.0/16"] }),
            json!({ "serverEndpoint": "device.example.test:51820" }),
        ] {
            let actions = actions_after(&changes, &current());
            assert_eq!(actions, [UPDATE, Action::ChangeServerRoutes]);
        }
    }
}
