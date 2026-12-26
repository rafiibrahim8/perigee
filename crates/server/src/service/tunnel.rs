//! Whether the tunnel does what is saved.

use perigee_core::model::ClientId;

use super::session::SignedIn;
use crate::{failure::Failure, http::call::Call};

#[derive(Debug)]
pub struct Condition {
    pub name: String,
    pub is_running: bool,
    /// Only administrators can do something about these.
    pub details: Option<Details>,
}

#[derive(Debug)]
pub struct Details {
    /// Whether everything that was changed has reached the tunnel.
    pub is_complete: bool,
    pub advice: Option<String>,
    pub needs_restart: bool,
    /// Clients that wait for their host name to be found.
    pub unknown_hosts: Vec<ClientId>,
}

pub fn condition(call: &Call, me: &SignedIn) -> Result<Condition, Failure> {
    let panel = call.panel;
    let interface = panel.read(|tables| tables.interfaces().get())?;
    let details = if me.is_administrator() {
        let advice = panel.advice();
        Some(Details {
            is_complete: advice.is_none() && panel.tunnel.unfinished().is_none(),
            advice,
            needs_restart: panel.needs_restart(&interface),
            unknown_hosts: unknown_hosts(call)?,
        })
    } else {
        None
    };
    Ok(Condition {
        name: interface.name.as_str().to_owned(),
        is_running: panel.tunnel.running_settings().is_some(),
        details,
    })
}

fn unknown_hosts(call: &Call) -> Result<Vec<ClientId>, Failure> {
    let unknown = call.panel.tunnel.unknown_hosts();
    if unknown.is_empty() {
        return Ok(Vec::new());
    }
    let clients = call.panel.read(|tables| tables.clients().all())?;
    let clients = clients.into_iter().map(|saved| saved.client);
    let waiting = clients.filter(|client| unknown.contains(&client.public_key));
    Ok(waiting.map(|client| client.id).collect())
}
