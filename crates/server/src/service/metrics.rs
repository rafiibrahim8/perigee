//! Numbers for monitoring programs.

use std::fmt::{Display, Write};

use axum::http::{StatusCode, header};
use jiff::Timestamp;
use perigee_core::{model::Client, secret::Secret};
use perigee_net::PeerStatus;

use crate::{
    failure::{Failure, refuse},
    http::call::Call,
    security::{
        log::{self, Attempt},
        password::Applicant,
        throttle::Target,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Json,
    Prometheus,
}

#[derive(Debug)]
pub struct Metrics {
    pub interface: String,
    pub clients: Vec<(Client, Option<PeerStatus>)>,
    pub taken_at: Timestamp,
}

pub fn ensure_allowed(call: &Call, format: Format) -> Result<(), Failure> {
    let settings = call.panel.read(|tables| tables.general().metrics())?;
    if let Some(hash) = &settings.password_hash {
        ensure_password(call, hash)?;
    }
    let is_enabled = match format {
        Format::Json => settings.json,
        Format::Prometheus => settings.prometheus,
    };
    if is_enabled {
        Ok(())
    } else {
        Err(refuse(StatusCode::BAD_REQUEST, "Metrics not enabled"))
    }
}

fn ensure_password(call: &Call, hash: &Secret) -> Result<(), Failure> {
    let refused = |title| Err(refuse(StatusCode::UNAUTHORIZED, title));
    let Some(authorization) = call.header(header::AUTHORIZATION) else {
        return refused("Unauthorized");
    };
    let password = authorization.strip_prefix("Bearer ");
    let Some(password) = password.filter(|password| !password.is_empty()) else {
        return refused("Bearer Auth required");
    };
    let panel = call.panel;
    let turn = panel
        .passwords
        .take_turn(Applicant::stranger(call.visitor))?;
    let visitor = [call.visitor_as_subject(Target::Metrics)];
    panel.throttle.check(&visitor, panel.now())?;
    if turn.is_correct(&Secret::new(password), Some(hash)) {
        return Ok(());
    }
    panel.throttle.failed(&visitor, panel.now());
    log::report_failure(call, Attempt::Metrics, None);
    refused("Incorrect token")
}

pub fn read(call: &Call) -> Result<Metrics, Failure> {
    let (interface, clients) = call.panel.read(|tables| {
        let clients = tables.clients().all_by_name()?;
        Ok::<_, Failure>((tables.interfaces().get()?, clients))
    })?;
    let peers = call.panel.tunnel.peers()?;
    let with_status = |client: Client| {
        let mut peers = peers.iter();
        let status = peers.find(|peer| peer.public_key == client.public_key);
        (client, status.cloned())
    };
    Ok(Metrics {
        interface: interface.name.to_string(),
        clients: clients
            .into_iter()
            .map(|saved| with_status(saved.client))
            .collect(),
        taken_at: call.now,
    })
}

impl Metrics {
    pub fn enabled(&self) -> usize {
        self.count(|client, _| client.enabled)
    }

    pub fn connected(&self) -> usize {
        self.count(|_, status| status.is_some_and(|status| status.is_connected(self.taken_at)))
    }

    fn count(&self, matches: impl Fn(&Client, Option<&PeerStatus>) -> bool) -> usize {
        let clients = self.clients.iter();
        clients
            .filter(|(client, status)| matches(client, status.as_ref()))
            .count()
    }

    pub fn for_prometheus(&self) -> String {
        let interface = [("interface", self.interface.as_str())];
        let mut page = Page::default();
        for (name, count) in [
            ("wireguard_configured_peers", self.clients.len()),
            ("wireguard_enabled_peers", self.enabled()),
            ("wireguard_connected_peers", self.connected()),
        ] {
            page.section(name, "", "gauge", [(&interface[..], count)]);
        }
        self.traffic(
            &mut page,
            "wireguard_sent_bytes",
            "Bytes sent to the peer",
            |status| status.sent_bytes,
        );
        self.traffic(
            &mut page,
            "wireguard_received_bytes",
            "Bytes received from the peer",
            |status| status.received_bytes,
        );
        self.handshakes(&mut page);
        self.endpoints(&mut page);
        page.text
    }

    fn traffic(&self, page: &mut Page, name: &str, help: &str, bytes: fn(&PeerStatus) -> u64) {
        let values = self
            .clients
            .iter()
            .map(|(client, status)| (self.labels(client), status.as_ref().map_or(0, bytes)));
        page.section(name, help, "counter", values);
    }

    fn handshakes(&self, page: &mut Page) {
        let seconds = |status: Option<&PeerStatus>| {
            let handshake = status.and_then(|status| status.latest_handshake);
            handshake.map_or(0.0, |moment| {
                self.taken_at.duration_since(moment).as_secs_f64()
            })
        };
        let values = self
            .clients
            .iter()
            .map(|(client, status)| (self.labels(client), seconds(status.as_ref())));
        page.section(
            "wireguard_latest_handshake_seconds",
            "Seconds since the last handshake; 0 when no handshake is available",
            "gauge",
            values,
        );
    }

    fn endpoints(&self, page: &mut Page) {
        let values = self.clients.iter().filter_map(|(client, status)| {
            let endpoint = status.as_ref()?.endpoint.as_deref()?;
            let labels = [
                ("interface", self.interface.as_str()),
                ("name", client.name.as_str()),
                ("endpoint", endpoint),
            ];
            Some((labels, 1))
        });
        page.section(
            "wireguard_peer_endpoint_info",
            "Current endpoint (IP:port) of a connected peer",
            "gauge",
            values,
        );
    }

    fn labels<'a>(&'a self, client: &'a Client) -> [(&'a str, &'a str); 5] {
        [
            ("interface", &self.interface),
            ("enabled", if client.enabled { "true" } else { "false" }),
            ("ipv4Address", &client.ipv4_address),
            ("ipv6Address", &client.ipv6_address),
            ("name", &client.name),
        ]
    }
}

/// The text format of Prometheus, laid out like wg-easy's.
#[derive(Default)]
struct Page {
    text: String,
}

impl Page {
    fn section<'a, L: AsRef<[(&'a str, &'a str)]>>(
        &mut self,
        name: &str,
        help: &str,
        kind: &str,
        values: impl IntoIterator<Item = (L, impl Display)>,
    ) {
        if !self.text.is_empty() {
            self.line("");
        }
        self.line(format!("# HELP {name} {help}").trim_end());
        self.line(&format!("# TYPE {name} {kind}"));
        let mut is_empty = true;
        for (labels, value) in values {
            self.line(&format!(
                "{name}{{{}}} {value}",
                label_text(labels.as_ref())
            ));
            is_empty = false;
        }
        if is_empty {
            self.line("");
        }
    }

    fn line(&mut self, line: &str) {
        // Writing to a string cannot fail.
        let _ = writeln!(self.text, "{line}");
    }
}

fn label_text(labels: &[(&str, &str)]) -> String {
    let labels = labels.iter().map(|(name, value)| {
        let value = value
            .replace('\\', "\\\\")
            .replace('\n', "\\n")
            .replace('"', "\\\"");
        format!("{name}=\"{value}\"")
    });
    labels.collect::<Vec<_>>().join(",")
}
