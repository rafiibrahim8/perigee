//! Changes that the tunnel has to follow.

use std::{collections::HashSet, sync::atomic::Ordering};

use jiff::Timestamp;
use perigee_core::{
    expiry::has_expired,
    model::{Client, ClientId, Interface},
    renumber::renumber,
};
use perigee_net::{RestartSettings, SavedState, Scope};
use perigee_store::Tables;

use crate::{
    failure::Failure,
    panel::Panel,
    security::{keys::KeyPair, token::random_bytes},
};

/// What wg-easy saves until the first start.
const NO_KEY_YET: &str = "---default---";
const NO_HEADER_YET: &str = "0";
/// The first four numbers are the message types of plain `WireGuard`.
const SMALLEST_MAGIC_HEADER: u32 = 5;
const LARGEST_MAGIC_HEADER: u32 = i32::MAX.unsigned_abs();

/// Whether a request changed anything that the tunnel has to know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome<T> {
    Changed(T),
    Unchanged(T),
}

impl Panel {
    /// Saves a change completely or not at all. Whoever loses access is cut off
    /// at once, and then the tunnel follows. If that fails, the change stays
    /// saved and [`Panel::maintain`] tries again. A restart that failed earlier
    /// is still a restart when it is repeated. While the panel stops, the next
    /// start applies what was saved.
    pub fn commit<T>(
        &self,
        change: impl FnOnce(&Tables) -> Result<Outcome<T>, Failure>,
    ) -> Result<T, Failure> {
        self.ensure_working()?;
        let (value, has_changed) = match self.save(change)? {
            Outcome::Changed(value) => (value, true),
            Outcome::Unchanged(value) => (value, false),
        };
        self.follow(has_changed)?;
        Ok(value)
    }

    fn follow(&self, has_changed: bool) -> Result<(), Failure> {
        if has_changed {
            self.try_to_end_access();
        }
        let Some(_turn) = self.wait_for_other_changes() else {
            return Ok(());
        };
        let unfinished = self.tunnel.unfinished();
        if has_changed || unfinished.is_some() {
            self.apply(unfinished.unwrap_or(Scope::Changes))?;
        }
        Ok(())
    }

    /// Saves a change and starts the tunnel again with everything saved.
    pub fn commit_and_restart(
        &self,
        change: impl FnOnce(&Tables) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        self.ensure_working()?;
        self.save(change)?;
        self.try_to_end_access();
        match self.wait_for_other_changes() {
            Some(_turn) => self.apply(Scope::Restart),
            None => Ok(()),
        }
    }

    /// Cuts off whoever may not connect any more, which includes clients that
    /// just expired. Does not wait for other changes, because a hook can take
    /// minutes.
    pub fn end_access(&self) -> Result<(), Failure> {
        let now = self.now();
        // The tunnel learns this before anyone can save something newer.
        self.read(|tables| {
            let clients = tables.clients().all()?.into_iter();
            let clients = clients.map(|saved| saved.client);
            let allowed = clients.filter(|client| has_access(client, now));
            let keys = allowed.map(|client| client.public_key).collect();
            self.tunnel.allow_only(keys);
            Ok::<_, Failure>(())
        })?;
        if let Err(problem) = self.tunnel.disconnect_others() {
            eprintln!("Could not end access at once: {problem}");
        }
        Ok(())
    }

    /// The tunnel follows in any case, and does the same more slowly.
    fn try_to_end_access(&self) {
        if let Err(problem) = self.end_access() {
            eprintln!("Could not end access at once: {problem}");
        }
    }

    fn apply(&self, scope: Scope) -> Result<(), Failure> {
        let now = self.now();
        let saved = match scope {
            Scope::Changes => self.read(|tables| saved_state(tables, now)),
            Scope::Restart => self.save(|tables| {
                create_missing_secrets(tables)?;
                move_clients_into_subnets(tables)?;
                self.is_restarting.store(true, Ordering::Relaxed);
                saved_state(tables, now)
            }),
        };
        if saved.is_err() {
            self.tunnel.postpone(scope);
        }
        let result = saved.and_then(|saved| Ok(self.tunnel.apply(&saved, scope)?));
        self.is_restarting.store(false, Ordering::Relaxed);
        self.has_followed.notify_one();
        self.remember_advice(match &result {
            Err(Failure::Refused(refusal)) => Some(refusal.message.to_string()),
            _ => None,
        });
        result
    }

    /// Tidies up what has expired, repairs damage, and repeats changes that
    /// failed. The tunnel is looked after even if nothing can be saved.
    pub fn maintain(&self) -> Result<(), Failure> {
        self.ensure_working()?;
        let now = self.now();
        let disabled = self.save(|tables| {
            tables.sessions().delete_ended(now)?;
            delete_expired_links(tables, now)?;
            disable_expired_clients(tables, now)
        });
        self.tunnel.inspect();
        let followed = self.follow(matches!(disabled, Ok(1..)));
        if let (Err(_), Err(problem)) = (&disabled, &followed) {
            // Only one of them can be returned.
            eprintln!("The tunnel needs attention: {problem}");
        }
        disabled.and(followed)
    }

    /// Whether saved settings wait for a restart, or only a restart can help.
    pub fn needs_restart(&self, saved: &Interface) -> bool {
        let running = self.tunnel.running_settings();
        running.is_none_or(|running| running != RestartSettings::from(saved))
    }

    /// The saved interface, except for what the tunnel does not use yet. Clients
    /// have already moved if a restart began, even if it did not succeed.
    pub fn running_interface(&self, saved: Interface) -> Interface {
        let is_restarting = self.is_restarting.load(Ordering::Relaxed);
        if is_restarting || self.tunnel.unfinished() == Some(Scope::Restart) {
            return saved;
        }
        match self.tunnel.running_settings() {
            None => saved,
            Some(running) => running.applied_to(saved),
        }
    }
}

fn delete_expired_links(tables: &Tables, now: Timestamp) -> Result<(), Failure> {
    for link in tables.one_time_links().all()? {
        if has_expired(Some(&link.expires_at), now) {
            tables.one_time_links().delete(link.client)?;
        }
    }
    Ok(())
}

/// Returns how many there were.
fn disable_expired_clients(tables: &Tables, now: Timestamp) -> Result<usize, Failure> {
    let expired = expired_clients(tables, now)?;
    if !expired.is_empty() {
        tables.clients().update_enabled(&expired, false)?;
    }
    Ok(expired.len())
}

/// A client may have expired while the panel was off.
fn saved_state(tables: &Tables, now: Timestamp) -> Result<SavedState, Failure> {
    let clients = tables.clients().all()?.into_iter();
    let clients = clients.map(|saved| Client {
        enabled: has_access(&saved.client, now),
        ..saved.client
    });
    Ok(SavedState {
        interface: tables.interfaces().get()?,
        hooks: tables.interfaces().hooks()?,
        clients: clients.collect(),
        default_allowed_ips: tables.interfaces().defaults()?.allowed_ips,
    })
}

fn has_access(client: &Client, now: Timestamp) -> bool {
    client.enabled && !has_expired(client.expires_at.as_deref(), now)
}

/// Clients that already fit keep their addresses.
pub fn move_clients_into_subnets(tables: &Tables) -> Result<(), Failure> {
    let interface = tables.interfaces().get()?;
    let clients = tables.clients().all()?.into_iter();
    let clients: Vec<_> = clients.map(|saved| saved.client).collect();
    for to in renumber(&clients, interface.ipv4_subnet, interface.ipv6_subnet)? {
        let clients = tables.clients();
        clients.update_addresses(to.client, to.ipv4, to.ipv6)?;
    }
    Ok(())
}

fn expired_clients(tables: &Tables, now: Timestamp) -> Result<HashSet<ClientId>, Failure> {
    let clients = tables.clients().all()?.into_iter();
    Ok(clients
        .map(|saved| saved.client)
        .filter(|client| client.enabled && !has_access(client, now))
        .map(|client| client.id)
        .collect())
}

fn create_missing_secrets(tables: &Tables) -> Result<(), Failure> {
    let interface = tables.interfaces().get()?;
    if interface.private_key.expose() == NO_KEY_YET && interface.public_key == NO_KEY_YET {
        let keys = KeyPair::generate()?;
        tables
            .interfaces()
            .update_keys(&keys.private, &keys.public)?;
    }
    let [first_header, ..] = &interface.shared_obfuscation.magic_headers;
    if first_header.as_deref() == Some(NO_HEADER_YET) {
        tables
            .interfaces()
            .update_magic_headers(&magic_headers()?)?;
    }
    Ok(())
}

/// Four different numbers, so that messages can be told apart.
fn magic_headers() -> Result<[String; 4], Failure> {
    loop {
        let mut headers = [0; 4];
        for header in &mut headers {
            *header = magic_header()?;
        }
        let different: HashSet<u32> = headers.into_iter().collect();
        if different.len() == headers.len() {
            return Ok(headers.map(|header| header.to_string()));
        }
    }
}

fn magic_header() -> Result<u32, Failure> {
    loop {
        let number = u32::from_le_bytes(*random_bytes()?) & LARGEST_MAGIC_HEADER;
        if number >= SMALLEST_MAGIC_HEADER {
            return Ok(number);
        }
    }
}
