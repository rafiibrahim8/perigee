use std::collections::{HashMap, HashSet};

use axum::http::StatusCode;
use perigee_core::{
    address::{Address, Subnet},
    expiry::has_expired,
    form::{
        BulkAction, ClientBulk, ClientCreate, ClientPublicKeyChange, ClientQuery, ClientUpdate,
        KeyModeChange, StatusFilter,
    },
    model::{Client, ClientId, Interface},
    permission::{Action, UserId},
    secret::Secret,
};
use perigee_net::PeerStatus;
use perigee_store::{ClientPage, NewClient, OneTimeLink, SavedClient, Tables};

use super::{changes::Outcome, session::SignedIn};
use crate::{
    failure::{Failure, explain, refuse},
    http::call::Call,
    security::keys::{KeyPair, generate_pre_shared_key},
};

/// Clients belong to the first administrator, as in wg-easy, until they can be
/// given to others.
pub const FIRST_USER: UserId = UserId(1);

const EXPIRED: &str = "Client is expired. Please update the expiration date first.";
const SOME_EXPIRED: &str =
    "Some selected clients are expired. Update their expiration dates before enabling them.";
const SOME_MISSING: &str = "Some selected clients no longer exist. Refresh and try again.";
const NO_ROOM_BEFORE_RESTART: &str =
    "The current network is full. Restart the VPN to use the larger one.";
const STALE_KEYS: &str = "The client keys have changed. Refresh and try again.";

/// A page of clients, with everything else that is known about them.
#[derive(Debug)]
pub struct Overview {
    pub page: ClientPage,
    pub links: Vec<OneTimeLink>,
    pub peers: Vec<PeerStatus>,
}

pub fn list(call: &Call, me: &SignedIn, query: &ClientQuery) -> Result<Overview, Failure> {
    let peers = call.panel.tunnel.peers()?;
    let needs_status = matches!(
        query.status,
        Some(StatusFilter::Online | StatusFilter::Offline)
    );
    let online: Vec<_> = peers
        .iter()
        .filter(|peer| needs_status && peer.is_connected(call.now))
        .map(|peer| peer.public_key.clone())
        .collect();
    let owner = (!me.is_administrator()).then_some(me.user().id);
    let (page, links) = call.panel.read(|tables| {
        let page = tables.clients().page(query, owner, &online, call.now)?;
        Ok::<_, Failure>((page, tables.one_time_links().all()?))
    })?;
    Ok(Overview { page, links, peers })
}

/// All clients that this person may see, each with its connection.
pub fn overview(
    call: &Call,
    me: &SignedIn,
) -> Result<Vec<(SavedClient, Option<PeerStatus>)>, Failure> {
    let clients = call.panel.read(|tables| tables.clients().all_by_name())?;
    let peers = call.panel.tunnel.peers()?.into_iter();
    let mut peers: HashMap<_, _> = peers.map(|peer| (peer.public_key.clone(), peer)).collect();
    let mine = |saved: &SavedClient| me.actor().may(view(saved.client.owner));
    let clients = clients.into_iter().filter(mine);
    Ok(clients
        .map(|saved| {
            let status = peers.remove(&saved.client.public_key);
            (saved, status)
        })
        .collect())
}

pub fn read(
    call: &Call,
    me: &SignedIn,
    id: ClientId,
) -> Result<(SavedClient, Option<PeerStatus>), Failure> {
    let client = call.panel.read(|tables| permitted(tables, me, id, view))?;
    let mut peers = call.panel.tunnel.peers()?.into_iter();
    let status = peers.find(|peer| peer.public_key == client.client.public_key);
    Ok((client, status))
}

pub fn create(call: &Call, me: &SignedIn, form: &ClientCreate) -> Result<ClientId, Failure> {
    me.ensure_may(Action::CreateClient)?;
    ensure_not_expired(call, form.expires_at.as_deref())?;
    let new_keys = KeyPair::generate()?;
    let new_pre_shared_key = generate_pre_shared_key()?;
    call.panel.commit(|tables| {
        let saved = tables.interfaces().get()?;
        let running = call.panel.running_interface(saved.clone());
        let (private_key, public_key) = match &form.public_key {
            None => (Some(&new_keys.private), &new_keys.public),
            Some(public_key) => {
                ensure_key_is_free(tables, &running, public_key, None)?;
                (None, public_key)
            }
        };
        let clients = tables.clients().all()?;
        // A new client must also fit after a pending change of the subnets.
        for subnet in [saved.ipv4_subnet, saved.ipv6_subnet] {
            subnet.ensure_room_for(clients.len() + 1)?;
        }
        let full = |_| explain(StatusCode::UNPROCESSABLE_ENTITY, NO_ROOM_BEFORE_RESTART);
        let used = |address: fn(&Client) -> &String| -> HashSet<Address> {
            let clients = clients.iter();
            clients
                .filter_map(|saved| address(&saved.client).parse().ok())
                .collect()
        };
        let ipv4 = used(|client| &client.ipv4_address);
        let ipv6 = used(|client| &client.ipv6_address);
        let defaults = tables.interfaces().defaults()?;
        let pre_shared_key = defaults
            .generate_pre_shared_key
            .then_some(&new_pre_shared_key);
        let client = NewClient {
            owner: FIRST_USER,
            name: &form.name,
            ipv4_address: running.ipv4_subnet.next_free(&ipv4).map_err(full)?,
            ipv6_address: running.ipv6_subnet.next_free(&ipv6).map_err(full)?,
            private_key,
            public_key,
            pre_shared_key,
            expires_at: form.expires_at.as_deref(),
            enabled: true,
        };
        let id = tables.clients().insert(&client, &defaults)?;
        Ok(Outcome::Changed(id))
    })
}

pub fn update(
    call: &Call,
    me: &SignedIn,
    id: ClientId,
    update: &ClientUpdate,
) -> Result<(), Failure> {
    call.panel.commit(|tables| {
        let current = permitted(tables, me, id, change)?.client;
        for action in update.required_actions(&current) {
            me.ensure_may(action)?;
        }
        if update.enabled {
            ensure_not_expired(call, update.expires_at.as_deref())?;
        }
        let interface = call.panel.running_interface(tables.interfaces().get()?);
        let others = tables.clients().all()?.into_iter();
        let others: Vec<_> = others
            .map(|saved| saved.client)
            .filter(|client| client.id != id)
            .collect();
        let ipv4 = (update.ipv4_address, interface.ipv4_subnet);
        let ipv6 = (update.ipv6_address, interface.ipv6_subnet);
        ensure_address_is_free(ipv4, &others, |client| &client.ipv4_address)?;
        ensure_address_is_free(ipv6, &others, |client| &client.ipv6_address)?;
        tables.clients().update(id, update)?;
        Ok(Outcome::Changed(()))
    })
}

pub fn enable(call: &Call, me: &SignedIn, id: ClientId) -> Result<(), Failure> {
    change_one(call, me, id, BulkAction::Enable)
}

pub fn disable(call: &Call, me: &SignedIn, id: ClientId) -> Result<(), Failure> {
    change_one(call, me, id, BulkAction::Disable)
}

pub fn delete(call: &Call, me: &SignedIn, id: ClientId) -> Result<(), Failure> {
    change_one(call, me, id, BulkAction::Delete)
}

fn change_one(call: &Call, me: &SignedIn, id: ClientId, action: BulkAction) -> Result<(), Failure> {
    call.panel.commit(|tables| {
        let client = permitted(tables, me, id, |owner| action.required_action(owner))?;
        if action == BulkAction::Enable {
            ensure_not_expired(call, client.client.expires_at.as_deref())?;
        }
        apply_to(tables, &HashSet::from([id]), action)?;
        Ok(Outcome::Changed(()))
    })
}

/// Changes all of these clients, or none if something is wrong with one.
pub fn change_several(call: &Call, me: &SignedIn, form: &ClientBulk) -> Result<usize, Failure> {
    call.panel.commit(|tables| {
        let clients = tables.clients().with_ids(&form.clients)?;
        for saved in &clients {
            me.ensure_may(form.action.required_action(saved.client.owner))?;
        }
        if clients.len() != form.clients.len() {
            // Others must not find out which clients exist.
            me.ensure_may(Action::Administer)?;
            return Err(explain(StatusCode::NOT_FOUND, SOME_MISSING));
        }
        let is_expired =
            |saved: &SavedClient| has_expired(saved.client.expires_at.as_deref(), call.now);
        if form.action == BulkAction::Enable && clients.iter().any(is_expired) {
            return Err(explain(StatusCode::UNPROCESSABLE_ENTITY, SOME_EXPIRED));
        }
        apply_to(tables, &form.clients, form.action)?;
        Ok(Outcome::Changed(clients.len()))
    })
}

fn apply_to(tables: &Tables, ids: &HashSet<ClientId>, action: BulkAction) -> Result<(), Failure> {
    let clients = tables.clients();
    match action {
        BulkAction::Enable => clients.update_enabled(ids, true)?,
        BulkAction::Disable => clients.update_enabled(ids, false)?,
        BulkAction::Delete => clients.delete(ids)?,
    };
    Ok(())
}

/// Replaces keys that the panel made. Keys of a device only the device can
/// replace.
pub fn rotate_keys(call: &Call, me: &SignedIn, id: ClientId) -> Result<(), Failure> {
    let keys = KeyPair::generate()?;
    call.panel.commit(|tables| {
        let client = permitted(tables, me, id, change)?.client;
        if client.private_key.is_none() {
            let advice = "Generate a key pair on the device and replace its public key.";
            return Err(explain(StatusCode::CONFLICT, advice));
        }
        let clients = tables.clients();
        clients.update_keys(id, Some(&keys.private), &keys.public)?;
        Ok(Outcome::Changed(()))
    })
}

pub fn replace_public_key(
    call: &Call,
    me: &SignedIn,
    id: ClientId,
    form: &ClientPublicKeyChange,
) -> Result<(), Failure> {
    call.panel.commit(|tables| {
        let client = permitted(tables, me, id, change)?.client;
        if client.private_key.is_some() {
            let advice = "Use Rotate Key Pair for this client.";
            return Err(explain(StatusCode::CONFLICT, advice));
        }
        if client.public_key == form.new {
            return Ok(Outcome::Unchanged(()));
        }
        if client.public_key != form.current {
            return Err(explain(StatusCode::CONFLICT, STALE_KEYS));
        }
        ensure_key_is_free(tables, &tables.interfaces().get()?, &form.new, None)?;
        tables.clients().update_keys(id, None, &form.new)?;
        Ok(Outcome::Changed(()))
    })
}

/// Decides whether the panel or the device keeps the private key.
pub fn change_key_mode(
    call: &Call,
    me: &SignedIn,
    id: ClientId,
    form: &KeyModeChange,
) -> Result<(), Failure> {
    let new_keys = KeyPair::generate()?;
    call.panel.commit(|tables| {
        let client = permitted(tables, me, id, change)?.client;
        let is_managed = client.private_key.is_some();
        let (is_done, expected_key) = match form {
            KeyModeChange::Managed { current } => (is_managed, current),
            KeyModeChange::Device(keys) => {
                let is_done = !is_managed && client.public_key == keys.new;
                (is_done, &keys.current)
            }
        };
        if is_done {
            return Ok(Outcome::Unchanged(()));
        }
        let wants_managed = matches!(form, KeyModeChange::Managed { .. });
        if is_managed == wants_managed || client.public_key != *expected_key {
            return Err(explain(StatusCode::CONFLICT, STALE_KEYS));
        }
        match form {
            KeyModeChange::Managed { .. } => {
                let clients = tables.clients();
                clients.update_keys(id, Some(&new_keys.private), &new_keys.public)?;
            }
            KeyModeChange::Device(keys) => {
                let interface = tables.interfaces().get()?;
                ensure_key_is_free(tables, &interface, &keys.new, Some(id))?;
                tables.clients().update_keys(id, None, &keys.new)?;
            }
        }
        // It would hand out a file that no longer works.
        tables.one_time_links().delete(id)?;
        Ok(Outcome::Changed(()))
    })
}

pub fn create_pre_shared_key(call: &Call, me: &SignedIn, id: ClientId) -> Result<(), Failure> {
    let key = generate_pre_shared_key()?;
    set_pre_shared_key(call, me, id, Some(&key))
}

pub fn remove_pre_shared_key(call: &Call, me: &SignedIn, id: ClientId) -> Result<(), Failure> {
    set_pre_shared_key(call, me, id, None)
}

fn set_pre_shared_key(
    call: &Call,
    me: &SignedIn,
    id: ClientId,
    key: Option<&Secret>,
) -> Result<(), Failure> {
    call.panel.commit(|tables| {
        permitted(tables, me, id, change)?;
        tables.clients().update_pre_shared_key(id, key)?;
        Ok(Outcome::Changed(()))
    })
}

pub fn view(owner: UserId) -> Action {
    Action::ViewClient { owner }
}

pub fn change(owner: UserId) -> Action {
    Action::UpdateClient { owner }
}

/// Finds a client on which this person may do something. Others do not learn
/// whether it exists.
pub fn permitted(
    tables: &Tables,
    me: &SignedIn,
    id: ClientId,
    action: impl FnOnce(UserId) -> Action,
) -> Result<SavedClient, Failure> {
    let client = tables.clients().get(id)?;
    let action = client
        .as_ref()
        .map_or(Action::Administer, |saved| action(saved.client.owner));
    me.ensure_may(action)?;
    client.ok_or_else(|| refuse(StatusCode::NOT_FOUND, "Client not found"))
}

fn ensure_not_expired(call: &Call, expires_at: Option<&str>) -> Result<(), Failure> {
    if has_expired(expires_at, call.now) {
        Err(refuse(StatusCode::UNPROCESSABLE_ENTITY, EXPIRED))
    } else {
        Ok(())
    }
}

/// The tunnel tells devices apart by their public key.
fn ensure_key_is_free(
    tables: &Tables,
    interface: &Interface,
    public_key: &str,
    except: Option<ClientId>,
) -> Result<(), Failure> {
    if interface.public_key == public_key {
        let reason = "The interface already uses this public key.";
        return Err(explain(StatusCode::UNPROCESSABLE_ENTITY, reason));
    }
    if tables.clients().is_public_key_taken(public_key, except)? {
        let reason = "Another client already uses this public key.";
        return Err(explain(StatusCode::CONFLICT, reason));
    }
    Ok(())
}

fn ensure_address_is_free(
    (address, subnet): (Address, Subnet),
    others: &[Client],
    address_of: fn(&Client) -> &String,
) -> Result<(), Failure> {
    let family = subnet.family();
    if !subnet.contains(address) {
        return Err(refuse(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("{family} address is not within the CIDR range"),
        ));
    }
    if !subnet.can_assign(address) {
        return Err(refuse(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("{family} address is reserved"),
        ));
    }
    let is_taken = |client: &Client| address_of(client).parse() == Ok(address);
    if others.iter().any(is_taken) {
        return Err(refuse(
            StatusCode::CONFLICT,
            format!("{family} address is already in use"),
        ));
    }
    Ok(())
}
