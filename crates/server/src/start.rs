//! Puts everything together, and takes it apart again at the end.

use std::{
    fs::{File, OpenOptions, TryLockError},
    future::poll_fn,
    io,
    os::unix::fs::OpenOptionsExt,
    path::Path,
    sync::Arc,
    task::Poll,
    time::Duration,
};

use jiff::Timestamp;
use perigee_core::config::Protocol;
use perigee_net::{Carrier, LinuxTunnel};
use perigee_store::{Store, StoreError};
use tokio::{
    net::TcpListener,
    runtime::{Handle, Runtime},
    signal::unix::{SignalKind, signal},
    task::{JoinHandle, spawn_blocking},
    time::{MissedTickBehavior, interval, timeout},
};

use crate::{
    failure::Failure,
    http::serve::serve,
    outside::{names::OpenDns, web::Internet},
    panel::{Panel, Surroundings},
    service::system::VERSION,
    settings::Settings,
};

/// wg-easy keeps its data here, so an installation can switch in place.
const DATA: &str = "/etc/wireguard";
const DATABASE: &str = "wg-easy.db";
const LOCK: &str = "perigee.lock";
const TIME_BETWEEN_MAINTENANCE: Duration = Duration::from_secs(60);

pub fn open_store(settings: &Settings) -> Result<Store, StoreError> {
    let interface = settings.interface.clone();
    Store::open(
        &Path::new(DATA).join(DATABASE),
        interface,
        settings.ipv6,
        Timestamp::now(),
    )
}

/// Runs until someone asks the program to end.
pub fn run(settings: Settings) -> Result<(), Failure> {
    ensure_kernel_support(&settings)?;
    let runtime = Runtime::new().map_err(Failure::internal)?;
    let _only_one = claim(Path::new(DATA)).map_err(Failure::internal)?;
    let panel = Arc::new(open_panel(settings, runtime.handle().clone())?);
    if let Some(setup) = &panel.settings.initial_setup {
        panel.initialize(setup)?;
    }
    let serving = serve_until_told_to_stop(Arc::clone(&panel));
    let result = runtime.block_on(serving).map_err(Failure::internal);
    eprintln!("Shutting down");
    result.and(panel.stop())
}

/// Ends the panel before it touches any data, so going back to another image is
/// always possible.
fn ensure_kernel_support(settings: &Settings) -> Result<(), Failure> {
    let name = match settings.protocol {
        Protocol::WireGuard => "WireGuard",
        Protocol::AmneziaWg => "AmneziaWG",
    };
    if settings.carrier == Carrier::Program {
        eprintln!("The tunnel uses {name} in a program instead of the kernel");
        return Ok(());
    }
    eprintln!("The tunnel uses {name} in the kernel");
    match perigee_net::supports(settings.protocol) {
        Ok(true) => Ok(()),
        Ok(false) => Err(Failure::internal(format!(
            "The kernel of this computer does not support {name}. Install or load its module, or \
             use the perigee-user image."
        ))),
        // Starting the tunnel fails for the same reason, and explains it in the
        // web interface.
        Err(problem) => {
            eprintln!("Could not find out whether the kernel supports {name}: {problem}");
            Ok(())
        }
    }
}

/// A second panel would take the tunnel of the first one for a leftover, and
/// remove it. The claim ends when the returned file is dropped, even after a
/// crash.
fn claim(folder: &Path) -> io::Result<File> {
    let mut only_for_owner = OpenOptions::new();
    only_for_owner.write(true).create(true).truncate(false);
    // Whoever can open it could keep the panel from starting.
    let lock = only_for_owner.mode(0o600).open(folder.join(LOCK))?;
    match lock.try_lock() {
        Ok(()) => Ok(lock),
        Err(TryLockError::WouldBlock) => {
            let reason = format!("Another panel already uses {}", folder.display());
            Err(io::Error::other(reason))
        }
        Err(TryLockError::Error(error)) => Err(error),
    }
}

fn open_panel(settings: Settings, runtime: Handle) -> Result<Panel, Failure> {
    let surroundings = Surroundings {
        store: open_store(&settings)?,
        tunnel: Arc::new(LinuxTunnel::new(
            settings.config_options(),
            settings.carrier,
            DATA,
        )),
        web: Box::new(Internet::new(runtime).map_err(Failure::internal)?),
        names: Box::new(OpenDns),
        clock: Box::new(Timestamp::now),
    };
    Panel::new(settings, surroundings)
}

async fn serve_until_told_to_stop(panel: Arc<Panel>) -> io::Result<()> {
    let address = panel.settings.listen_on;
    let listener = TcpListener::bind(address).await?;
    let stop = stop_signal()?;
    eprintln!("perigee {VERSION} listens on http://{address}");
    let tasks = [
        // Not part of the maintenance, which waits for hooks.
        tokio::spawn(repeat(Arc::clone(&panel), Panel::end_access)),
        tokio::spawn(repeat(Arc::clone(&panel), Panel::maintain)),
        tokio::spawn(look_up_endpoints(Arc::clone(&panel))),
        tokio::spawn(look_for_releases(Arc::clone(&panel))),
    ];
    let stop = async {
        stop.await;
        tasks.iter().for_each(JoinHandle::abort);
        panel.prepare_to_stop();
    };
    serve(listener, Arc::clone(&panel), stop).await;
    Ok(())
}

/// The first maintenance starts the tunnel. The web interface already works by
/// then, in case a saved setting is to blame for a problem.
async fn repeat(panel: Arc<Panel>, work: fn(&Panel) -> Result<(), Failure>) {
    let mut ticks = interval(TIME_BETWEEN_MAINTENANCE);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        ticks.tick().await;
        run_beside_requests(&panel, work).await;
    }
}

async fn look_up_endpoints(panel: Arc<Panel>) {
    loop {
        let is_news = timeout(TIME_BETWEEN_MAINTENANCE, panel.has_followed.notified());
        // Names can also become known without any change here.
        let _ = is_news.await;
        run_beside_requests(&panel, |panel| Ok(panel.tunnel.look_up_endpoints()?)).await;
    }
}

/// Asks nobody while nobody uses the panel.
async fn look_for_releases(panel: Arc<Panel>) {
    loop {
        panel.wants_release.notified().await;
        let panel = Arc::clone(&panel);
        let looking = spawn_blocking(move || panel.look_for_release());
        if let Err(error) = looking.await {
            eprintln!("Looking for a new version ended unexpectedly: {error}");
        }
    }
}

async fn run_beside_requests(panel: &Arc<Panel>, work: fn(&Panel) -> Result<(), Failure>) {
    let panel = Arc::clone(panel);
    match spawn_blocking(move || work(&panel)).await {
        Ok(Ok(())) => {}
        Ok(Err(failure)) => eprintln!("The tunnel needs attention: {failure}"),
        Err(error) => eprintln!("Maintenance ended unexpectedly: {error}"),
    }
}

fn stop_signal() -> io::Result<impl Future<Output = ()>> {
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    Ok(poll_fn(move |context| {
        let is_told = terminate.poll_recv(context).is_ready();
        if is_told || interrupt.poll_recv(context).is_ready() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn only_one_panel_uses_a_folder() {
        let folder = tempfile::tempdir().unwrap();
        let first = claim(folder.path()).unwrap();
        let permissions = first.metadata().unwrap().permissions();
        assert_eq!(permissions.mode() & 0o077, 0, "others could hold it");
        let refused = claim(folder.path()).unwrap_err().to_string();
        assert!(refused.contains("Another panel"), "{refused}");
        drop(first);
        claim(folder.path()).unwrap();
    }
}
