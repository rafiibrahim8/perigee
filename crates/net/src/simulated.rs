use std::{
    collections::HashSet,
    sync::{Mutex, MutexGuard, PoisonError},
};

use crate::{LocalAddress, PeerStatus, RestartSettings, SavedState, Scope, Tunnel, TunnelError};

/// Remembers what a tunnel would do, but changes nothing on this computer.
#[derive(Default)]
pub struct SimulatedTunnel {
    turn: Mutex<()>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    running: Option<RestartSettings>,
    peers: Vec<PeerStatus>,
    applied: Vec<(SavedState, Scope)>,
    failure: Option<TunnelError>,
    unfinished: Option<Scope>,
    inspections: usize,
    lacks_filtering: bool,
    local_addresses: Vec<LocalAddress>,
    unknown_hosts: HashSet<String>,
}

impl SimulatedTunnel {
    /// Pretends that a device used the tunnel.
    pub fn report(&self, status: PeerStatus) {
        let mut state = self.state();
        state
            .peers
            .retain(|peer| peer.public_key != status.public_key);
        state.peers.push(status);
    }

    /// Lets every change fail from now on, or work again.
    pub fn fail_with(&self, failure: Option<TunnelError>) {
        self.state().failure = failure;
    }

    /// Lets every change wait, as a slow hook would, until this is dropped.
    pub fn hold_changes(&self) -> MutexGuard<'_, ()> {
        self.turn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn without_filtering(&self) {
        self.state().lacks_filtering = true;
    }

    pub fn set_local_addresses(&self, addresses: Vec<LocalAddress>) {
        self.state().local_addresses = addresses;
    }

    pub fn set_unknown_hosts(&self, public_keys: HashSet<String>) {
        self.state().unknown_hosts = public_keys;
    }

    /// Everything that was applied successfully, oldest first.
    pub fn applied(&self) -> Vec<(SavedState, Scope)> {
        self.state().applied.clone()
    }

    /// How often someone looked for damage.
    pub fn inspections(&self) -> usize {
        self.state().inspections
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Tunnel for SimulatedTunnel {
    fn peers(&self) -> Result<Vec<PeerStatus>, TunnelError> {
        Ok(self.state().peers.clone())
    }

    fn allow_only(&self, public_keys: HashSet<String>) {
        let mut state = self.state();
        state
            .peers
            .retain(|peer| public_keys.contains(&peer.public_key));
    }

    fn disconnect_others(&self) -> Result<(), TunnelError> {
        Ok(())
    }

    fn apply(&self, saved: &SavedState, scope: Scope) -> Result<(), TunnelError> {
        let _turn = self.hold_changes();
        let mut state = self.state();
        if let Some(failure) = state.failure.clone() {
            state.unfinished = state.unfinished.max(Some(scope));
            return Err(failure);
        }
        if scope == Scope::Restart || state.running.is_none() {
            state.running = Some(RestartSettings::from(&saved.interface));
        }
        let enabled = saved.clients.iter().filter(|client| client.enabled);
        state.peers = enabled
            .map(|client| {
                let known = state
                    .peers
                    .iter()
                    .find(|peer| peer.public_key == client.public_key);
                known.cloned().unwrap_or_else(|| PeerStatus {
                    public_key: client.public_key.clone(),
                    endpoint: None,
                    latest_handshake: None,
                    received_bytes: 0,
                    sent_bytes: 0,
                })
            })
            .collect();
        state.applied.push((saved.clone(), scope));
        state.unfinished = None;
        Ok(())
    }

    fn look_up_endpoints(&self) -> Result<(), TunnelError> {
        Ok(())
    }

    fn unknown_hosts(&self) -> HashSet<String> {
        self.state().unknown_hosts.clone()
    }

    fn inspect(&self) {
        self.state().inspections += 1;
    }

    fn postpone(&self, scope: Scope) {
        let mut state = self.state();
        state.unfinished = state.unfinished.max(Some(scope));
    }

    fn hurry(&self) {}

    fn stop(&self) -> Result<(), TunnelError> {
        let mut state = self.state();
        state.running = None;
        state.peers.clear();
        Ok(())
    }

    fn running_settings(&self) -> Option<RestartSettings> {
        self.state().running.clone()
    }

    fn unfinished(&self) -> Option<Scope> {
        self.state().unfinished
    }

    fn can_filter_clients(&self) -> bool {
        !self.state().lacks_filtering
    }

    fn local_addresses(&self) -> Vec<LocalAddress> {
        self.state().local_addresses.clone()
    }
}
