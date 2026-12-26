//! What answers contain, in the words of wg-easy's API. Secrets only appear
//! where someone needs them.

use jiff::{Timestamp, civil::DateTime};
use perigee_core::{
    config::Protocol,
    model::{Client, ClientDefaults, Hooks, Interface, PeerObfuscation, SharedObfuscation, User},
    number::Number,
    permission::Role,
    secret::Secret,
};
use perigee_net::PeerStatus;
use perigee_store::{
    MetricsSettings, OneTimeLink, SavedClient, SavedSecurityEvent, Session, SessionId, SetupStep,
    Times,
};
use serde_json::{Map, Value, json};

use crate::{
    service::{
        clients::Overview,
        metrics::Metrics,
        system::{Information, Suggestion, VERSION},
        tunnel::Condition,
    },
    settings::{Settings, provider_id},
};

pub fn information(information: &Information, settings: &Settings) -> Value {
    json!({
        "currentRelease": VERSION,
        "latestRelease": {
            "version": information.latest_release.version,
            "changelog": information.latest_release.changelog,
        },
        "updateAvailable": information.update_is_available,
        "insecure": settings.insecure,
        "isAwg": settings.protocol == Protocol::AmneziaWg,
        "firewallEnabled": information.firewall_is_enabled,
    })
}

pub fn tunnel(condition: &Condition) -> Value {
    let values = json!({ "name": condition.name, "isRunning": condition.is_running });
    let details = condition.details.as_ref().map_or(Value::Null, |details| {
        let clients = details.unknown_hosts.iter().map(|client| client.0);
        json!({
            "isComplete": details.is_complete,
            "advice": details.advice,
            "restartRequired": details.needs_restart,
            "unknownHosts": clients.collect::<Vec<_>>(),
        })
    });
    merged([values, details])
}

pub fn login_methods(settings: &Settings) -> Value {
    let oauth = &settings.oauth;
    let methods = json!({
        "oauthEnabled": !oauth.providers.is_empty(),
        "passwordDisabled": !settings.password_login,
        "autoLaunchProvider": oauth.auto_launch.map(provider_id),
    });
    if oauth.providers.is_empty() {
        return methods;
    }
    let providers = oauth.providers.iter().map(|provider| {
        let description = json!({ "enabled": true, "friendlyName": provider.name });
        (provider_id(provider.provider).to_owned(), description)
    });
    let providers: Map<_, _> = providers.collect();
    merged([methods, json!({ "providers": providers })])
}

pub fn setup_status(step: SetupStep) -> Value {
    let number = match step {
        SetupStep::Done => 0,
        SetupStep::CreateAdministrator => 1,
        SetupStep::ConfigureServer => 3,
    };
    json!({ "step": number, "done": step == SetupStep::Done })
}

pub fn user(user: &User) -> Value {
    let role = match user.role {
        Role::Admin => 1,
        Role::Client => 2,
    };
    json!({
        "id": user.id.0,
        "role": role,
        "username": user.username,
        "name": user.name,
        "email": user.email,
        "totpVerified": user.two_factor_enabled,
        "oauthProvider": user.oauth.as_ref().map(|account| provider_id(account.provider)),
        "hasPassword": user.password_hash.is_some(),
    })
}

pub fn sessions(sessions: &[Session], current: Option<SessionId>) -> Value {
    let sessions = sessions.iter().map(|session| {
        json!({
            "id": session.id.0,
            "isCurrent": Some(session.id) == current,
            "createdAt": moment(session.created_at),
            "lastUsedAt": moment(session.last_used_at),
            "expiresAt": session.expires_at.map(moment),
            "address": session.address,
            "browser": session.browser,
        })
    });
    sessions.collect()
}

pub fn security_events(events: &[SavedSecurityEvent]) -> Value {
    let events = events.iter().map(|SavedSecurityEvent { event, times }| {
        json!({
            "happenedAt": moment(event.happened_at),
            "type": event.kind,
            "isFailure": event.is_failure,
            "times": times,
            "detail": event.detail,
            "username": event.username,
            "address": event.address,
        })
    });
    events.collect()
}

pub fn client_list(overview: &Overview, interface: &str) -> Value {
    let clients: Value = overview
        .page
        .clients
        .iter()
        .map(|saved| {
            let id = saved.client.id;
            let link = overview.links.iter().find(|link| link.client == id);
            let entry = json!({
                "oneTimeLink": link.map(one_time_link),
                "createdAt": in_iso_format(&saved.created_at),
                "updatedAt": in_iso_format(&saved.updated_at),
            });
            let status = status_of(&saved.client, &overview.peers);
            merged([client(&saved.client, interface), entry, connection(status)])
        })
        .collect();
    json!({
        "clients": clients,
        "total": overview.page.total,
        "page": overview.page.page,
        "pageSize": overview.page.page_size,
    })
}

pub fn client_details(saved: &SavedClient, status: Option<&PeerStatus>, interface: &str) -> Value {
    let details = json!({
        "createdAt": saved.created_at,
        "updatedAt": saved.updated_at,
        "hasPreSharedKey": saved.client.pre_shared_key.is_some(),
        "endpoint": status.and_then(|status| status.endpoint.as_deref()),
    });
    merged([client(&saved.client, interface), details])
}

/// Just enough to draw, sort and filter all clients at once.
pub fn client_overview(clients: &[(SavedClient, Option<PeerStatus>)]) -> Value {
    let clients = clients.iter().map(|(saved, status)| {
        let client = &saved.client;
        let entry = json!({
            "id": client.id.0,
            "name": client.name,
            "enabled": client.enabled,
            "ipv4Address": client.ipv4_address,
            "ipv6Address": client.ipv6_address,
            "hasPrivateKey": client.private_key.is_some(),
            "expiresAt": client.expires_at,
            "createdAt": in_iso_format(&saved.created_at),
        });
        merged([entry, connection(status.as_ref())])
    });
    json!({ "clients": clients.collect::<Value>() })
}

fn client(client: &Client, interface: &str) -> Value {
    let client_values = json!({
        "id": client.id.0,
        "userId": client.owner.0,
        "interfaceId": interface,
        "name": client.name,
        "enabled": client.enabled,
        "ipv4Address": client.ipv4_address,
        "ipv6Address": client.ipv6_address,
        "publicKey": client.public_key,
        "hasPrivateKey": client.private_key.is_some(),
        "expiresAt": client.expires_at,
        "allowedIps": client.allowed_ips,
        "serverAllowedIps": client.server_allowed_ips,
        "firewallIps": client.firewall_ips,
        "persistentKeepalive": client.persistent_keepalive,
        "mtu": client.mtu,
        "dns": client.dns,
        "serverEndpoint": client.server_endpoint,
    });
    merged([
        client_values,
        hook_values(&client.hooks),
        obfuscation(&client.obfuscation),
    ])
}

fn one_time_link(link: &OneTimeLink) -> Value {
    json!({
        "id": link.client.0,
        "oneTimeLink": link.token.expose(),
        "expiresAt": link.expires_at,
        "createdAt": link.created_at,
        "updatedAt": link.updated_at,
    })
}

fn connection(status: Option<&PeerStatus>) -> Value {
    json!({
        "latestHandshakeAt": status.and_then(|status| status.latest_handshake).map(moment),
        "endpoint": status.and_then(|status| status.endpoint.as_deref()),
        "transferRx": status.map(|status| status.received_bytes),
        "transferTx": status.map(|status| status.sent_bytes),
    })
}

fn status_of<'a>(client: &Client, peers: &'a [PeerStatus]) -> Option<&'a PeerStatus> {
    let mut peers = peers.iter();
    peers.find(|peer| peer.public_key == client.public_key)
}

pub fn general(session_timeout: f64, metrics: &MetricsSettings) -> Value {
    json!({
        "sessionTimeout": Number::from(session_timeout),
        "metricsPrometheus": metrics.prometheus,
        "metricsJson": metrics.json,
        "metricsPassword": metrics.password_hash.as_ref().map(Secret::expose),
    })
}

pub fn interface(interface: &Interface, times: &Times, needs_restart: bool) -> Value {
    let values = json!({
        "name": interface.name.as_str(),
        "device": interface.device,
        "port": interface.port,
        "publicKey": interface.public_key,
        "ipv4Cidr": interface.ipv4_subnet.to_string(),
        "ipv6Cidr": interface.ipv6_subnet.to_string(),
        "mtu": interface.mtu,
        "routingTable": interface.routing_table,
        "enabled": interface.enabled,
        "firewallEnabled": interface.firewall_enabled,
        "restartRequired": needs_restart,
    });
    merged([
        values,
        shared_obfuscation(&interface.shared_obfuscation),
        obfuscation(&interface.obfuscation),
        time_values(times),
    ])
}

pub fn hooks(id: &str, hooks: &Hooks, times: &Times, are_locked: bool) -> Value {
    let values = json!({ "id": id, "locked": are_locked });
    merged([values, hook_values(hooks), time_values(times)])
}

pub fn defaults(id: &str, defaults: &ClientDefaults, times: &Times) -> Value {
    let [i1, i2, i3, i4, i5] = &defaults.obfuscation.signature_packets;
    let values = json!({
        "id": id,
        "host": defaults.host,
        "port": defaults.port,
        "defaultMtu": defaults.mtu,
        "defaultPersistentKeepalive": defaults.persistent_keepalive,
        "defaultGeneratePreSharedKey": defaults.generate_pre_shared_key,
        "defaultDns": defaults.dns,
        "defaultAllowedIps": defaults.allowed_ips,
        "defaultJC": defaults.obfuscation.junk_count,
        "defaultJMin": defaults.obfuscation.junk_min_size,
        "defaultJMax": defaults.obfuscation.junk_max_size,
        "defaultI1": i1,
        "defaultI2": i2,
        "defaultI3": i3,
        "defaultI4": i4,
        "defaultI5": i5,
    });
    merged([values, time_values(times)])
}

pub fn suggestions(suggestions: &[Suggestion]) -> Value {
    let suggestions = suggestions.iter();
    suggestions
        .map(|suggestion| json!({ "value": suggestion.value, "label": suggestion.label }))
        .collect()
}

pub fn metrics(metrics: &Metrics) -> Value {
    let clients = metrics.clients.iter().map(|(client, status)| {
        let entry = json!({
            "name": client.name,
            "enabled": client.enabled,
            "ipv4Address": client.ipv4_address,
            "ipv6Address": client.ipv6_address,
            "publicKey": client.public_key,
        });
        merged([entry, connection(status.as_ref())])
    });
    json!({
        "wireguard_configured_peers": metrics.clients.len(),
        "wireguard_enabled_peers": metrics.enabled(),
        "wireguard_connected_peers": metrics.connected(),
        "clients": clients.collect::<Value>(),
    })
}

fn hook_values(hooks: &Hooks) -> Value {
    json!({
        "preUp": hooks.pre_up,
        "postUp": hooks.post_up,
        "preDown": hooks.pre_down,
        "postDown": hooks.post_down,
    })
}

fn time_values(times: &Times) -> Value {
    json!({ "createdAt": times.created_at, "updatedAt": times.updated_at })
}

fn obfuscation(values: &PeerObfuscation) -> Value {
    let [i1, i2, i3, i4, i5] = &values.signature_packets;
    json!({
        "jC": values.junk_count,
        "jMin": values.junk_min_size,
        "jMax": values.junk_max_size,
        "i1": i1,
        "i2": i2,
        "i3": i3,
        "i4": i4,
        "i5": i5,
        "contentPaddingAddition": values.content_padding_addition,
        "rekeyAfterTime": values.rekey_after_time,
        "rekeyTimeout": values.rekey_timeout,
        "rejectAfterTime": values.reject_after_time,
        "keepaliveTimeout": values.keepalive_timeout,
        "maxHandshakeAttempts": values.max_handshake_attempts,
        "disableCookies": values.disable_cookies,
    })
}

fn shared_obfuscation(values: &SharedObfuscation) -> Value {
    let [s1, s2, s3, s4] = &values.padding_sizes;
    let [h1, h2, h3, h4] = &values.magic_headers;
    json!({
        "s1": s1,
        "s2": s2,
        "s3": s3,
        "s4": s4,
        "h1": h1,
        "h2": h2,
        "h3": h3,
        "h4": h4,
        "headerProtectionKey": values.header_protection_key.as_ref().map(Secret::expose),
        "randomTrailers": values.random_trailers,
    })
}

fn merged(parts: impl IntoIterator<Item = Value>) -> Value {
    let parts = parts.into_iter().filter_map(|part| match part {
        Value::Object(values) => Some(values),
        _ => None,
    });
    Value::Object(parts.flatten().collect())
}

fn moment(moment: Timestamp) -> String {
    format!("{moment:.3}")
}

/// Database times are in UTC, but do not say so.
fn in_iso_format(saved: &str) -> String {
    match saved.parse::<DateTime>() {
        Ok(moment) => format!("{moment:.3}Z"),
        Err(_) => saved.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_times_say_that_they_are_in_utc() {
        assert_eq!(
            in_iso_format("2026-12-24 17:41:11"),
            "2026-12-24T17:41:11.000Z"
        );
        assert_eq!(in_iso_format("unreadable"), "unreadable");
    }
}
