//! The real tunnel of this computer.

use std::{
    collections::{HashMap, HashSet},
    mem::{replace, take},
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread::{ScopedJoinHandle, scope},
};

use perigee_core::{
    address::Subnet,
    config::{ConfigOptions, server_config, tunnel_addresses},
    interface_name::{InterfaceName, is_device_name},
    model::{Client, Interface},
    number::Number,
    routing_table::RoutingTable,
};

use crate::{
    Carrier, LocalAddress, PeerStatus, RestartSettings, SavedState, Scope, Tunnel, TunnelError,
    config_file,
    default_routes::{DefaultRoutes, Wish, way_out},
    driver::Driver,
    firewall::{Firewall, Ownership, Permissions},
    hook::{Hook, PreparedHooks},
    ip::local_addresses,
    journal::{Entry, Journal, TunnelEntry},
    link::Link,
    mtu::{SMALLEST_IPV6_MTU, detect},
    routes::Routes,
    wireguard::WireGuard,
};

const MOST_LOOKUPS_AT_ONCE: usize = 16;
const POSSIBLE_MTUS: std::ops::RangeInclusive<i64> = 1024..=9000;

pub struct LinuxTunnel {
    options: ConfigOptions,
    carrier: Carrier,
    directory: PathBuf,
    wireguard: WireGuard,
    /// Locked for as long as a change takes, which includes hooks.
    work: Mutex<Work>,
    /// Locked only for a moment, so nobody has to wait for a change to look at
    /// the tunnel or to end the access of a device.
    view: Mutex<View>,
    /// The host names that were looked up last, by public key. Locked while
    /// looking up others.
    known_names: Mutex<HashMap<String, String>>,
    is_stopping: AtomicBool,
}

struct Work {
    journal: Journal,
    has_looked_back: bool,
    running: Option<Running>,
    /// Has begun, and is not settled until the tunnel is up or the hook failed.
    hook: Option<String>,
    /// Why only an explicit restart helps. A hook may have done half its work,
    /// so repeating it by itself could do harm.
    attention: Option<String>,
}

struct Running {
    link: Link,
    /// Absent if the kernel does the work.
    driver: Option<Driver>,
    firewall: Firewall,
    routes: Routes,
    default_routes: DefaultRoutes,
    /// Whether it may have firewall rules.
    is_filtered: bool,
    has_ipv6: bool,
    mtu: Option<Number>,
    /// Empty until the tunnel has started completely, and again once they ran.
    pre_down: Hook,
    post_down: Hook,
    /// Its hooks have undone what the tunnel needs, so it cannot be used again.
    is_going_down: bool,
}

impl Work {
    fn new(directory: &Path) -> Self {
        Self {
            journal: Journal::new(directory),
            has_looked_back: false,
            running: None,
            hook: None,
            attention: None,
        }
    }

    fn running(&mut self) -> Result<&mut Running, TunnelError> {
        let is_down = || TunnelError::Failed("The tunnel is down.".to_owned());
        self.running.as_mut().ok_or_else(is_down)
    }

    /// Whether nothing gets past the firewall, also because there is no tunnel.
    fn is_closed(&self) -> bool {
        let running = self.running.as_ref();
        running.is_none_or(|running| matches!(running.firewall.is_closed(), Ok(true)))
    }

    /// Has to happen before whatever it would be needed for.
    fn note(&mut self) -> Result<(), TunnelError> {
        let tunnel = self.running.as_ref().map(|running| TunnelEntry {
            interface: running.link.name().to_string(),
            index: running.link.index(),
            is_filtered: running.is_filtered,
            has_ipv6: running.has_ipv6,
            is_going_down: running.is_going_down,
            detour: running.default_routes.detour().cloned(),
            pre_down: running.pre_down.clone(),
            post_down: running.post_down.clone(),
        });
        self.journal.write(&Entry {
            tunnel,
            hook: self.hook.clone(),
            attention: self.attention.clone(),
        })
    }

    /// For when it is more important to go on.
    fn try_to_note(&mut self) {
        if let Err(problem) = self.note() {
            eprintln!("{problem}");
        }
    }
}

#[derive(Default)]
struct View {
    link: Option<Link>,
    driver: Option<Driver>,
    settings: Option<RestartSettings>,
    unfinished: Option<Scope>,
    /// Became necessary beside a change, which may not include it.
    postponed: Option<Scope>,
    /// Absent until someone decides. Newer than what a change was told.
    allowed: Option<HashSet<String>>,
    /// Devices whose address has to be looked up.
    named: Vec<Client>,
    /// Those of them that nobody could find lately.
    unknown: Vec<Client>,
}

impl LinuxTunnel {
    pub fn new(options: ConfigOptions, carrier: Carrier, directory: impl Into<PathBuf>) -> Self {
        let directory = directory.into();
        Self {
            options,
            carrier,
            wireguard: options.protocol.into(),
            work: Mutex::new(Work::new(&directory)),
            directory,
            view: Mutex::new(View {
                unfinished: Some(Scope::Restart),
                ..View::default()
            }),
            known_names: Mutex::default(),
            is_stopping: AtomicBool::new(false),
        }
    }

    /// Finds out what a killed panel left behind, so that the next step can take
    /// it down. Returns whether an administrator has to look at it first.
    fn look_back(&self, work: &mut Work) -> bool {
        if replace(&mut work.has_looked_back, true) {
            return false;
        }
        match work.journal.read() {
            Ok(entry) => {
                let is_unfinished = entry.tunnel.is_some() || entry.hook.is_some();
                let is_new_network = is_unfinished
                    && !work.journal.is_same_network()
                    && entry.tunnel.as_ref().is_none_or(is_gone);
                if is_new_network {
                    eprintln!(
                        "The last tunnel may have been in another network, so its hooks do not \
                         run here."
                    );
                }
                let tunnel = if is_new_network {
                    entry.tunnel.map(TunnelEntry::without_hooks)
                } else {
                    entry.tunnel
                };
                work.running = tunnel.and_then(adopt);
                let hook = entry.hook.filter(|_| !is_new_network);
                let interrupted = hook.map(|hook| {
                    format!(
                        "The panel ended while {hook} ran or before the tunnel was up. Check the \
                         effects of the hook, then restart the VPN interface from the admin panel."
                    )
                });
                work.attention = entry.attention.or(interrupted);
            }
            Err(problem) => {
                work.attention = Some(format!(
                    "{problem}. An earlier tunnel may still run with its old devices. Check that, \
                     then restart the VPN interface from the admin panel."
                ));
            }
        }
        self.view().link = work.running.as_ref().map(|running| running.link.clone());
        work.attention.is_some()
    }

    fn restart(&self, work: &mut Work, saved: &SavedState) -> Result<(), TunnelError> {
        if work.journal.is_unread() {
            // Someone may have repaired it.
            work.has_looked_back = false;
            let needs_attention = self.look_back(work);
            if needs_attention && !work.journal.is_unread() {
                return self.follow(work, saved);
            }
        }
        work.attention = None;
        work.hook = None;
        self.try_to_revoke(&saved.clients);
        self.take_down(work)?;
        ensure_possible(&saved.interface)?;
        self.bring_up(work, saved)
    }

    fn follow(&self, work: &mut Work, saved: &SavedState) -> Result<(), TunnelError> {
        if let Some(advice) = work.attention.clone() {
            self.try_to_revoke(&saved.clients);
            self.take_down(work)?;
            self.write_config(saved)?;
            return Err(TunnelError::NeedsAttention(advice));
        }
        let Some(running) = &mut work.running else {
            return self.restart(work, saved);
        };
        let has_ended = |driver: &Driver| !driver.is_running();
        if !running.link.is_in_place()? || running.driver.as_ref().is_some_and(has_ended) {
            let name = running.link.name().clone();
            self.take_down(work)?;
            return Err(TunnelError::Failed(format!(
                "Interface {name} was removed or renamed, or its driver ended. It will be made \
                 again."
            )));
        }
        if let Err(problem) = ensure_possible(&saved.interface) {
            self.take_down(work)?;
            return Err(problem);
        }
        let result = self.change(work, saved);
        if result.is_err() && saved.interface.firewall_enabled && !work.is_closed() {
            // Rather no tunnel than one that lets everything through.
            self.take_down(work)?;
        }
        result
    }

    fn change(&self, work: &mut Work, saved: &SavedState) -> Result<(), TunnelError> {
        self.revoke(&saved.clients)?;
        let running = work.running()?;
        let wish = self.wish(saved);
        let is_new_wish = wish != *running.default_routes.wish();
        let conflict = if is_new_wish {
            match running.default_routes.can_change_to(&wish) {
                Ok(()) => return self.rebuild(work, saved),
                // The tunnel goes on as it is until there is room.
                Err(conflict) => Some(conflict),
            }
        } else {
            None
        };
        if saved.interface.firewall_enabled && !running.is_filtered {
            running.is_filtered = true;
            work.note()?;
        }
        self.update(work.running()?, saved)?;
        if let Some(conflict) = conflict {
            return Err(conflict);
        }
        self.route(work.running()?, saved)
    }

    /// Makes the same tunnel again, because its way to the default route is
    /// part of it.
    fn rebuild(&self, work: &mut Work, saved: &SavedState) -> Result<(), TunnelError> {
        let interface = self.as_it_runs(&saved.interface);
        self.take_down(work)?;
        let saved = SavedState {
            interface,
            ..saved.clone()
        };
        self.bring_up(work, &saved)
    }

    fn update(&self, running: &mut Running, saved: &SavedState) -> Result<(), TunnelError> {
        let interface = self.as_it_runs(&saved.interface);
        self.filter_settled(running, saved)?;
        self.sync(&interface, &saved.clients)?;
        self.filter(running, saved)?;
        if running.mtu != interface.mtu {
            self.set_mtu(&running.link, interface.mtu)?;
            running.mtu = interface.mtu;
        }
        self.write_config(saved)
    }

    fn route(&self, running: &mut Running, saved: &SavedState) -> Result<(), TunnelError> {
        let clients = self.allowed_among(&saved.clients);
        let table = routing_table(saved);
        running.routes.follow(table, &clients, self.options.ipv6)
    }

    fn wish(&self, saved: &SavedState) -> Wish {
        let clients = self.allowed_among(&saved.clients);
        Wish::of(&clients, routing_table(saved), self.options.ipv6)
    }

    /// Only if a device wishes so.
    fn take_all_traffic(&self, work: &mut Work, saved: &SavedState) -> Result<(), TunnelError> {
        let Running {
            link,
            default_routes,
            ..
        } = work.running()?;
        let name = link.name().clone();
        let chosen_mark = self.wireguard.report(&name)?.mark();
        default_routes.plan(self.wish(saved), chosen_mark, self.options.ipv6)?;
        work.note()?;
        let default_routes = &work.running()?.default_routes;
        if let (Some(detour), None) = (default_routes.detour(), chosen_mark) {
            self.wireguard.set_firewall_mark(&name, detour.mark())?;
        }
        default_routes.install(saved.interface.port)
    }

    /// Makes the firewall match what is saved.
    fn filter(&self, running: &mut Running, saved: &SavedState) -> Result<(), TunnelError> {
        if !saved.interface.firewall_enabled {
            return running.firewall.remove();
        }
        self.install_rules(running, saved, |_| Ok(|_: &Client, _| true))
    }

    /// Permits only those whose addresses stay as they are, because the tunnel
    /// does not know the new owners of others yet.
    fn filter_settled(&self, running: &mut Running, saved: &SavedState) -> Result<(), TunnelError> {
        if !saved.interface.firewall_enabled {
            return Ok(());
        }
        let name = running.link.name().clone();
        self.install_rules(running, saved, |clients| {
            let ownership = Ownership::new(self.wireguard.report(&name)?.owners, clients);
            Ok(move |client: &Client, subnet| ownership.is_settled(client, subnet))
        })
    }

    fn install_rules<Settled: Fn(&Client, Subnet) -> bool>(
        &self,
        running: &mut Running,
        saved: &SavedState,
        settled_among: impl FnOnce(&[Client]) -> Result<Settled, TunnelError>,
    ) -> Result<(), TunnelError> {
        let clients = self.allowed_among(&saved.clients);
        let settled = settled_among(&clients)?;
        let permissions = Permissions {
            interface: &self.as_it_runs(&saved.interface),
            clients: &clients,
            default_allowed_ips: &saved.default_allowed_ips,
        };
        running.firewall.install(permissions, &settled)
    }

    fn bring_up(&self, work: &mut Work, saved: &SavedState) -> Result<(), TunnelError> {
        let interface = self.as_it_runs(&saved.interface);
        let link = Link::plan(&interface.name)?;
        work.journal.set_unread_aside()?;
        let default_routes = DefaultRoutes::none(&link);
        work.running = Some(Running {
            link,
            driver: None,
            firewall: Firewall::new(&interface.name, self.options.ipv6),
            routes: Routes::new(interface.name.clone()),
            default_routes,
            is_filtered: interface.firewall_enabled,
            has_ipv6: self.options.ipv6,
            mtu: interface.mtu,
            pre_down: Hook::default(),
            post_down: Hook::default(),
            is_going_down: false,
        });
        let config = self.config_path(&interface.name);
        let hooks = PreparedHooks::new(&saved.hooks, &interface, self.options, &config);
        warn_about_other_way_out(&interface.device);
        if let Err(problem) = self.configure(work, saved, &hooks) {
            return self.give_up(work, problem);
        }
        let has_start_hooks = !hooks.pre_up.is_empty() || !hooks.post_up.is_empty();
        let running = work.running()?;
        running.pre_down = hooks.pre_down;
        running.post_down = hooks.post_down;
        self.view().settings = Some(RestartSettings::from(&interface));
        work.hook = None;
        work.try_to_note();
        // PostUp may have changed the firewall.
        if let Err(problem) = self.filter(work.running()?, saved) {
            let problem = if has_start_hooks {
                must_not_repeat("PostUp", &problem)
            } else {
                problem
            };
            if let TunnelError::NeedsAttention(advice) = &problem {
                work.attention = Some(advice.clone());
            }
            self.take_down(work)?;
            return Err(problem);
        }
        // Reported at last, because the tunnel works without some routes.
        self.route(work.running()?, saved)
    }

    fn configure(
        &self,
        work: &mut Work,
        saved: &SavedState,
        hooks: &PreparedHooks,
    ) -> Result<(), TunnelError> {
        self.write_config(saved)?;
        work.note()?;
        let running = work.running()?;
        let kind = self.wireguard.link_kind;
        match self.carrier {
            Carrier::Kernel => running.link.create(kind)?,
            Carrier::Program => {
                running.link.create_for_driver()?;
                running.driver = Some(Driver::start(kind, running.link.name())?);
            }
        }
        let mut view = self.view();
        view.link = Some(running.link.clone());
        view.driver.clone_from(&running.driver);
        drop(view);
        self.filter(running, saved)?;
        self.run_start_hook(work, "PreUp", &hooks.pre_up)?;
        let connected = self
            .connect(work.running()?, saved)
            .and_then(|()| self.take_all_traffic(work, saved));
        connected.map_err(|problem| match problem {
            TunnelError::Failed(_) | TunnelError::DefaultRouteTaken(_)
                if !hooks.pre_up.is_empty() =>
            {
                must_not_repeat("PreUp", &problem)
            }
            other => other,
        })?;
        if !hooks.post_up.is_empty() {
            // The hook may need the routes, or make way for them.
            if let Err(problem) = self.route(work.running()?, saved) {
                eprintln!("Before PostUp: {problem}");
            }
        }
        self.run_start_hook(work, "PostUp", &hooks.post_up)
    }

    fn connect(&self, running: &mut Running, saved: &SavedState) -> Result<(), TunnelError> {
        let interface = self.as_it_runs(&saved.interface);
        // PreUp may have changed the firewall.
        self.filter(running, saved)?;
        let link = &running.link;
        self.sync(&interface, &saved.clients)?;
        for address in tunnel_addresses(&interface, self.options.ipv6) {
            link.add_address(&address)?;
        }
        self.set_mtu(link, interface.mtu)?;
        link.turn_on()
    }

    fn run_start_hook(&self, work: &mut Work, name: &str, hook: &Hook) -> Result<(), TunnelError> {
        if hook.is_empty() {
            return Ok(());
        }
        if self.is_stopping.load(Ordering::Relaxed) {
            return Err(TunnelError::Failed("The panel is stopping.".to_owned()));
        }
        work.hook = Some(name.to_owned());
        work.note()?;
        run_hook(name, hook, &self.is_stopping)?;
        if work.running()?.link.is_in_place()? {
            return Ok(());
        }
        Err(TunnelError::NeedsAttention(format!(
            "{name} removed or renamed the VPN interface. Correct the hook, then restart the \
             VPN interface from the admin panel."
        )))
    }

    /// Removes a tunnel that did not start completely, so its other hooks do
    /// not run.
    fn give_up(&self, work: &mut Work, problem: TunnelError) -> Result<(), TunnelError> {
        // A hook that ended because the panel stops did not fail. It only
        // matters if the next start finds the same network.
        let is_stopping = self.is_stopping.load(Ordering::Relaxed);
        if let TunnelError::NeedsAttention(advice) = &problem
            && !is_stopping
        {
            work.attention = Some(advice.clone());
        }
        if let Err(another) = self.take_down(work) {
            eprintln!("Could not remove the unfinished tunnel: {another}");
        }
        Err(problem)
    }

    /// Goes on after a failing hook, because the tunnel must not outlive it.
    /// Every hook runs at most once.
    fn take_down(&self, work: &mut Work) -> Result<(), TunnelError> {
        let Some(running) = &mut work.running else {
            return Ok(());
        };
        running.is_going_down = true;
        let is_in_place = running.link.is_in_place()?;
        let pre_down = take(&mut running.pre_down);
        let pre_down = if is_in_place {
            run_stop_hook(work, "PreDown", &pre_down)
        } else {
            Ok(())
        };
        work.try_to_note();
        let running = work.running()?;
        let traffic_is_back = running.default_routes.remove();
        // Whatever else fails, no device may stay connected.
        running.link.delete()?;
        if let Some(driver) = running.driver.take() {
            driver.wait_for_end();
        }
        traffic_is_back?;
        // Not earlier, because traffic would pass without them.
        let is_name_free = running.link.is_name_free()?;
        if is_name_free || running.firewall.is_unchanged()? {
            running.firewall.remove()?;
        } else if running.firewall.is_uncertain() {
            return Err(TunnelError::NameTaken(format!(
                "Something else made an interface {} before the firewall rules of the old one \
                 were gone. Rename or remove it.",
                running.link.name()
            )));
        }
        let post_down = take(&mut running.post_down);
        // Otherwise the hook could change what belongs to someone else.
        let post_down = if is_name_free {
            run_stop_hook(work, "PostDown", &post_down)
        } else {
            Ok(())
        };
        work.running = None;
        work.try_to_note();
        let mut view = self.view();
        view.link = None;
        view.driver = None;
        view.settings = None;
        pre_down.and(post_down)
    }

    /// Before anything else, because a change can fail for other reasons.
    fn revoke(&self, clients: &[Client]) -> Result<(), TunnelError> {
        let clients = self.allowed_among(clients);
        let keys = clients.into_iter().map(|client| client.public_key);
        self.disconnect_all_except(&keys.collect())
    }

    /// For when the tunnel goes away in any case.
    fn try_to_revoke(&self, clients: &[Client]) {
        if let Err(problem) = self.revoke(clients) {
            eprintln!("Could not end the access of single devices: {problem}");
        }
    }

    fn disconnect_all_except(&self, public_keys: &HashSet<String>) -> Result<(), TunnelError> {
        let Some(name) = self.name_in_place()? else {
            return Ok(());
        };
        let peers = self.wireguard.report(&name)?.peers.into_iter();
        let others = peers.map(|peer| peer.public_key);
        let others: Vec<_> = others.filter(|key| !public_keys.contains(key)).collect();
        self.wireguard.remove_peers(&name, &others)
    }

    fn allowed_among(&self, clients: &[Client]) -> Vec<Client> {
        let view = self.view();
        let is_allowed = |client: &&Client| {
            let allowed = view.allowed.as_ref();
            client.enabled && allowed.is_none_or(|keys| keys.contains(&client.public_key))
        };
        clients.iter().filter(is_allowed).cloned().collect()
    }

    /// Devices with a host name wait for [`Tunnel::look_up_endpoints`], because
    /// an unknown name would fail or delay the change for all others.
    fn sync(&self, interface: &Interface, clients: &[Client]) -> Result<(), TunnelError> {
        let clients = self.allowed_among(clients);
        let (named, others): (Vec<_>, Vec<_>) = clients.into_iter().partition(needs_lookup);
        let without_names = named.iter().map(|client| Client {
            server_endpoint: None,
            ..client.clone()
        });
        let clients: Vec<_> = others.into_iter().chain(without_names).collect();
        // First, so that a lookup that is going on can tell that it is outdated.
        self.view().named = named;
        self.wireguard.sync(interface, &clients, self.options)?;
        // Someone may have lost access since the first line.
        self.disconnect_others()
    }

    /// The devices that were found. The log tells about the others.
    fn look_up_all<'a>(&self, name: &InterfaceName, clients: &[&'a Client]) -> Vec<&'a Client> {
        let groups = clients.chunks(MOST_LOOKUPS_AT_ONCE);
        let found = groups.flat_map(|group| {
            scope(|scope| {
                let lookups = group
                    .iter()
                    .map(|client| scope.spawn(move || self.look_up(name, client)));
                let lookups: Vec<_> = lookups.collect();
                let results = lookups.into_iter().map(ScopedJoinHandle::join);
                let found = group.iter().zip(results);
                let found = found.filter(|(_, result)| matches!(result, Ok(true)));
                found.map(|(client, _)| *client).collect::<Vec<_>>()
            })
        });
        found.collect()
    }

    fn look_up(&self, name: &InterfaceName, client: &Client) -> bool {
        let endpoint = client.server_endpoint.as_deref().unwrap_or_default();
        let key = &client.public_key;
        let result = self
            .wireguard
            .set_endpoint(name, key, endpoint, &self.is_stopping);
        if let Err(problem) = &result {
            let number = client.id.0;
            eprintln!("Client {number} has no endpoint for now: {problem}");
        }
        result.is_ok()
    }

    /// The way to a device that was just found may only fit smaller packets.
    fn measure_again(&self) -> Result<(), TunnelError> {
        match &self.work().running {
            Some(running) if running.mtu.is_none() && running.link.is_in_place()? => {
                self.set_mtu(&running.link, None)
            }
            _ => Ok(()),
        }
    }

    fn set_mtu(&self, link: &Link, mtu: Option<Number>) -> Result<(), TunnelError> {
        let chosen = mtu.and_then(Number::as_integer);
        let mtu = match chosen.and_then(|mtu| u32::try_from(mtu).ok()) {
            Some(mtu) => mtu,
            None => detect(link.name().as_str(), &self.wireguard.report(link.name())?)?
                .max(self.smallest_mtu()),
        };
        link.set_mtu(mtu)
    }

    fn smallest_mtu(&self) -> u32 {
        if self.options.ipv6 {
            SMALLEST_IPV6_MTU
        } else {
            0
        }
    }

    fn write_config(&self, saved: &SavedState) -> Result<(), TunnelError> {
        let interface = self.as_it_runs(&saved.interface);
        let config = server_config(&interface, &saved.hooks, &saved.clients, self.options);
        let path = self.config_path(&interface.name);
        config_file::write(&path, &config).map_err(|error| {
            TunnelError::Failed(format!("Could not write {}: {error}", path.display()))
        })
    }

    fn config_path(&self, name: &InterfaceName) -> PathBuf {
        self.directory.join(format!("{name}.conf"))
    }

    /// Some saved settings wait for the next restart. Older releases accepted
    /// packet sizes that are too small for IPv6.
    fn as_it_runs(&self, saved: &Interface) -> Interface {
        let smallest = Number::from(self.smallest_mtu());
        let mut interface = saved.clone();
        interface.mtu = saved
            .mtu
            .map(|mtu| if mtu < smallest { smallest } else { mtu });
        match self.running_settings() {
            None => interface,
            Some(running) => running.applied_to(interface),
        }
    }

    /// Absent if there is no tunnel, or something removed or renamed it.
    fn name_in_place(&self) -> Result<Option<InterfaceName>, TunnelError> {
        let link = self.view().link.clone();
        match link {
            Some(link) if link.is_in_place()? => Ok(Some(link.name().clone())),
            _ => Ok(None),
        }
    }

    fn work(&self) -> MutexGuard<'_, Work> {
        self.work.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn view(&self) -> MutexGuard<'_, View> {
        self.view.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Tunnel for LinuxTunnel {
    fn peers(&self) -> Result<Vec<PeerStatus>, TunnelError> {
        match self.name_in_place()? {
            None => Ok(Vec::new()),
            Some(name) => Ok(self.wireguard.report(&name)?.peers),
        }
    }

    fn allow_only(&self, public_keys: HashSet<String>) {
        self.view().allowed = Some(public_keys);
    }

    fn disconnect_others(&self) -> Result<(), TunnelError> {
        let Some(allowed) = self.view().allowed.clone() else {
            return Ok(());
        };
        let result = self.disconnect_all_except(&allowed);
        if self.view().allowed.as_ref() != Some(&allowed) {
            // Someone who just got access may have lost it again.
            self.postpone(Scope::Changes);
        }
        result
    }

    fn apply(&self, saved: &SavedState, scope: Scope) -> Result<(), TunnelError> {
        let mut work = self.work();
        let mut view = self.view();
        view.unfinished = Some(scope);
        view.postponed = None;
        drop(view);
        let needs_attention = self.look_back(&mut work);
        let result = if needs_attention || scope == Scope::Changes {
            self.follow(&mut work, saved)
        } else {
            self.restart(&mut work, saved)
        };
        let result = result.and(work.note());
        self.view().unfinished = match result {
            Ok(()) => None,
            Err(_) => what_is_left(&work),
        };
        result
    }

    fn look_up_endpoints(&self) -> Result<(), TunnelError> {
        let known = self.known_names.lock();
        let mut known = known.unwrap_or_else(PoisonError::into_inner);
        let Some(name) = self.name_in_place()? else {
            return Ok(());
        };
        let named = self.view().named.clone();
        let named = self.allowed_among(&named);
        let peers = self.wireguard.report(&name)?.peers.into_iter();
        let reachable = peers.filter(|peer| peer.endpoint.is_some());
        let reachable: HashSet<_> = reachable.map(|peer| peer.public_key).collect();
        let is_missing = |client: &&Client| {
            let key = &client.public_key;
            !reachable.contains(key) || known.get(key) != client.server_endpoint.as_ref()
        };
        let missing: Vec<_> = named.iter().filter(is_missing).collect();
        let found = self.look_up_all(&name, &missing);
        let unknown = missing.iter().filter(|client| !found.contains(client));
        self.view().unknown = unknown.copied().cloned().collect();
        for client in &found {
            let endpoint = client.server_endpoint.clone().unwrap_or_default();
            known.insert(client.public_key.clone(), endpoint);
        }
        known.retain(|key, _| named.iter().any(|client| client.public_key == *key));
        let wanted = self.view().named.clone();
        if found.iter().any(|client| !wanted.contains(client)) {
            // It may have replaced a newer endpoint.
            self.postpone(Scope::Changes);
        }
        // Setting the endpoint of someone who just lost access brings them back.
        self.disconnect_others()?;
        if found.is_empty() {
            return Ok(());
        }
        self.measure_again()
    }

    fn unknown_hosts(&self) -> HashSet<String> {
        let view = self.view();
        let still_named = view.unknown.iter();
        let still_named = still_named.filter(|client| view.named.contains(client));
        still_named
            .map(|client| client.public_key.clone())
            .collect()
    }

    fn inspect(&self) {
        let work = self.work();
        let Some(running) = &work.running else {
            return;
        };
        let is_intact = running.firewall.is_intact().unwrap_or_else(|problem| {
            eprintln!("Could not check the firewall: {problem}");
            false
        });
        if !is_intact {
            self.postpone(Scope::Changes);
        }
    }

    fn postpone(&self, scope: Scope) {
        let mut view = self.view();
        view.postponed = view.postponed.max(Some(scope));
    }

    fn hurry(&self) {
        self.is_stopping.store(true, Ordering::Relaxed);
    }

    fn stop(&self) -> Result<(), TunnelError> {
        let mut work = self.work();
        self.look_back(&mut work);
        let result = self.take_down(&mut work);
        work.try_to_note();
        let mut view = self.view();
        view.unfinished = None;
        view.postponed = None;
        result
    }

    fn running_settings(&self) -> Option<RestartSettings> {
        self.view().settings.clone()
    }

    fn unfinished(&self) -> Option<Scope> {
        let view = self.view();
        let is_lost = |link: &Link| matches!(link.is_in_place(), Ok(false));
        let has_ended = |driver: &Driver| !driver.is_running();
        let is_lost =
            view.link.as_ref().is_some_and(is_lost) || view.driver.as_ref().is_some_and(has_ended);
        let unfinished = view.unfinished.max(view.postponed);
        // While a hook waits for an administrator, only its removal is left.
        unfinished.or(is_lost.then_some(Scope::Restart))
    }

    fn can_filter_clients(&self) -> bool {
        Firewall::is_possible(self.options.ipv6)
    }

    fn local_addresses(&self) -> Vec<LocalAddress> {
        let own = self.view().link.clone();
        let mut addresses = local_addresses().unwrap_or_else(|problem| {
            eprintln!("Could not look up the addresses of this computer: {problem}");
            Vec::new()
        });
        addresses.retain(|local| {
            own.as_ref()
                .is_none_or(|own| local.device != own.name().as_str())
        });
        addresses
    }
}

/// Docker can swap the names of two networks at every start. The devices would
/// then be connected, but reach nothing beyond this computer.
fn warn_about_other_way_out(expected: &str) {
    if let Ok(Some(actual)) = way_out()
        && actual != expected
    {
        eprintln!(
            "Devices may not reach the internet: the network device is set to {expected}, but \
             this computer reaches the internet through {actual}."
        );
    }
}

/// Nothing is started with a setting that cannot be read.
fn routing_table(saved: &SavedState) -> RoutingTable {
    RoutingTable::parse(&saved.interface.routing_table).unwrap_or(RoutingTable::Off)
}

fn is_gone(tunnel: &TunnelEntry) -> bool {
    let name = tunnel.interface.parse();
    let link = name.map(|name| Link::known(name, tunnel.index));
    link.is_ok_and(|link| matches!(link.exists(), Ok(false)))
}

fn adopt(tunnel: TunnelEntry) -> Option<Running> {
    let name: InterfaceName = tunnel.interface.parse().ok()?;
    let link = Link::known(name.clone(), tunnel.index);
    let default_routes = DefaultRoutes::left_behind(&link, tunnel.detour.clone());
    Some(Running {
        link,
        driver: None,
        firewall: if tunnel.is_filtered {
            Firewall::left_behind(&name, tunnel.has_ipv6)
        } else {
            Firewall::new(&name, tunnel.has_ipv6)
        },
        routes: Routes::new(name),
        default_routes,
        is_filtered: tunnel.is_filtered,
        has_ipv6: tunnel.has_ipv6,
        mtu: None,
        pre_down: tunnel.pre_down,
        post_down: tunnel.post_down,
        is_going_down: true,
    })
}

/// What to try again without being asked.
fn what_is_left(work: &Work) -> Option<Scope> {
    match (&work.attention, &work.running) {
        (Some(_), None) => None,
        (None, None) => Some(Scope::Restart),
        (None, Some(running)) if running.is_going_down => Some(Scope::Restart),
        // Only its removal or a detail is left.
        (_, Some(_)) => Some(Scope::Changes),
    }
}

/// Older releases accepted settings that no tunnel can have.
fn ensure_possible(interface: &Interface) -> Result<(), TunnelError> {
    let has_possible_mtu = interface.mtu.is_none_or(|mtu| {
        mtu.as_integer()
            .is_some_and(|mtu| POSSIBLE_MTUS.contains(&mtu))
    });
    let has_table = RoutingTable::parse(&interface.routing_table).is_some();
    if !has_possible_mtu || !has_table || !is_device_name(&interface.device) {
        let advice = "The VPN interface is down. Correct the saved MTU, routing table or device \
                      in the admin panel.";
        return Err(TunnelError::NeedsAttention(advice.to_owned()));
    }
    Ok(())
}

/// Everything except an address with a port, even what no lookup can find, so
/// that it only concerns this device.
fn needs_lookup(client: &Client) -> bool {
    let endpoint = client.server_endpoint.as_deref().unwrap_or_default();
    !endpoint.is_empty() && endpoint.parse::<SocketAddr>().is_err()
}

/// Trying again without being asked would repeat the hook, too.
fn must_not_repeat(hook: &str, problem: &TunnelError) -> TunnelError {
    TunnelError::NeedsAttention(format!(
        "The tunnel failed after {hook}: {problem}. Undo what the hook did if necessary, then \
         restart the VPN interface from the admin panel."
    ))
}

fn run_hook(name: &str, hook: &Hook, is_unwanted: &AtomicBool) -> Result<(), TunnelError> {
    hook.run(is_unwanted).map_err(|problem| {
        eprintln!("{name}: {problem}");
        TunnelError::NeedsAttention(format!(
            "{name} failed. Check the hook and its effects, then restart the VPN interface from \
             the admin panel."
        ))
    })
}

fn run_stop_hook(work: &mut Work, name: &str, hook: &Hook) -> Result<(), TunnelError> {
    if hook.is_empty() {
        return Ok(());
    }
    work.hook = Some(name.to_owned());
    work.try_to_note();
    let result = run_hook(name, hook, &AtomicBool::new(false));
    if let Err(TunnelError::NeedsAttention(advice)) = &result {
        work.attention.get_or_insert_with(|| advice.clone());
    }
    work.hook = None;
    result
}
