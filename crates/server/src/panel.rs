use std::{
    collections::HashSet,
    net::IpAddr,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

use axum::http::StatusCode;
use jiff::{SignedDuration, Timestamp};
use perigee_net::Tunnel;
use perigee_store::{Store, StoreError, Tables};
use tokio::sync::Notify;

use crate::{
    failure::{Failure, refuse},
    http::connections::Places,
    outside::{
        cache::{Cache, Documents},
        names::{Names, PublicAddresses},
        web::Web,
    },
    security::{
        gate::Gate, log::EffortlessFailures, network::is_local, once::Once, password::Passwords,
        seal::Seal, throttle::Throttle, waiting::Waiting,
    },
    service::{
        login::UnfinishedLogin,
        oauth_attempt::TIME_TO_RETURN,
        system::{PAUSE_AFTER_FAILURE, Release},
    },
    settings::Settings,
};

const TIME_TO_FINISH: SignedDuration = SignedDuration::from_mins(5);
/// Strangers can pretend to be a proxy, and must not fill the log.
const MOST_PROXY_WARNINGS: usize = 10;

pub type Clock = Box<dyn Fn() -> Timestamp + Send + Sync>;

/// What the panel needs from its surroundings. Tests replace all of it.
pub struct Surroundings {
    pub store: Store,
    pub tunnel: Arc<dyn Tunnel>,
    pub web: Box<dyn Web>,
    pub names: Box<dyn Names>,
    pub clock: Clock,
}

/// Everything that requests share.
pub struct Panel {
    pub settings: Settings,
    pub tunnel: Arc<dyn Tunnel>,
    pub web: Box<dyn Web>,
    pub names: Box<dyn Names>,
    pub passwords: Passwords,
    pub throttle: Throttle,
    pub effortless_failures: EffortlessFailures,
    pub unfinished_logins: Waiting<UnfinishedLogin>,
    pub returned_oauth_attempts: Once,
    pub seal: Seal,
    pub provider_documents: Documents,
    /// Providers can be slow, and strangers can make us ask them.
    pub oauth_returns: Gate,
    /// Visitors whose request has not arrived completely. Behind a proxy, this
    /// is the only way to tell their connections apart.
    pub uploads: Places,
    unknown_proxies: Mutex<HashSet<IpAddr>>,
    pub latest_release: Cache<Release>,
    pub public_addresses: Cache<PublicAddresses>,
    store: Mutex<Store>,
    /// Locked for as long as the tunnel takes to follow a change.
    changes: Mutex<()>,
    /// Tells that there may be new host names to look up.
    pub(crate) has_followed: Notify,
    /// Tells that someone uses the panel, and may want to know of a new version.
    pub(crate) wants_release: Notify,
    is_stopping: AtomicBool,
    /// Clients have moved into the saved subnets, but the tunnel has not yet.
    pub(crate) is_restarting: AtomicBool,
    /// What an administrator can do about the last change that failed.
    advice: Mutex<Option<String>>,
    clock: Clock,
}

impl Panel {
    pub fn new(settings: Settings, surroundings: Surroundings) -> Result<Self, Failure> {
        Ok(Self {
            settings,
            tunnel: surroundings.tunnel,
            web: surroundings.web,
            names: surroundings.names,
            passwords: Passwords::default(),
            throttle: Throttle::default(),
            effortless_failures: EffortlessFailures::default(),
            unfinished_logins: Waiting::new(TIME_TO_FINISH),
            returned_oauth_attempts: Once::new(TIME_TO_RETURN),
            seal: Seal::new()?,
            provider_documents: Documents::default(),
            oauth_returns: Gate::default(),
            uploads: Places::default(),
            unknown_proxies: Mutex::default(),
            latest_release: Cache::new(PAUSE_AFTER_FAILURE),
            public_addresses: Cache::new(PAUSE_AFTER_FAILURE),
            store: Mutex::new(surroundings.store),
            changes: Mutex::default(),
            has_followed: Notify::new(),
            wants_release: Notify::new(),
            is_stopping: AtomicBool::new(false),
            is_restarting: AtomicBool::new(false),
            advice: Mutex::default(),
            clock: surroundings.clock,
        })
    }

    pub fn now(&self) -> Timestamp {
        (self.clock)()
    }

    pub fn read<T, E: From<StoreError>>(
        &self,
        operation: impl FnOnce(&Tables) -> Result<T, E>,
    ) -> Result<T, E> {
        self.store().read(operation)
    }

    /// Saves something that does not concern the tunnel.
    pub fn save<T, E: From<StoreError>>(
        &self,
        operation: impl FnOnce(&Tables) -> Result<T, E>,
    ) -> Result<T, E> {
        self.store().change(operation)
    }

    /// Lets changes of the tunnel happen one after the other. Absent when it is
    /// too late for another one.
    pub(crate) fn wait_for_other_changes(&self) -> Option<MutexGuard<'_, ()>> {
        let turn = self.changes();
        self.ensure_working().is_ok().then_some(turn)
    }

    pub(crate) fn ensure_working(&self) -> Result<(), Failure> {
        if self.is_stopping.load(Ordering::Relaxed) {
            let reason = "The panel is shutting down";
            return Err(refuse(StatusCode::SERVICE_UNAVAILABLE, reason));
        }
        Ok(())
    }

    /// Lets a change that is going on end soon, and begins no other.
    pub fn prepare_to_stop(&self) {
        self.is_stopping.store(true, Ordering::Relaxed);
        self.tunnel.hurry();
    }

    /// Stops the tunnel for good, after a change that is still going on.
    pub fn stop(&self) -> Result<(), Failure> {
        self.prepare_to_stop();
        let _turn = self.changes();
        Ok(self.tunnel.stop()?)
    }

    /// Behind an unknown proxy all visitors look the same, so one who guesses
    /// passwords slows down everyone.
    pub(crate) fn warn_about_proxy(&self, proxy: IpAddr) {
        let known = self.unknown_proxies.lock();
        let mut known = known.unwrap_or_else(PoisonError::into_inner);
        let is_worth_it = is_local(proxy) || known.len() < MOST_PROXY_WARNINGS;
        if is_worth_it && known.insert(proxy) {
            eprintln!(
                "Ignoring X-Forwarded-For from {proxy}. If this is your reverse proxy, \
                 add it to TRUSTED_PROXIES so that visitors can be told apart."
            );
        }
    }

    pub(crate) fn advice(&self) -> Option<String> {
        self.locked_advice().clone()
    }

    pub(crate) fn remember_advice(&self, advice: Option<String>) {
        *self.locked_advice() = advice;
    }

    fn locked_advice(&self) -> MutexGuard<'_, Option<String>> {
        self.advice.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn changes(&self) -> MutexGuard<'_, ()> {
        self.changes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A failed operation leaves the store usable, because it undoes its
    /// transaction.
    fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
