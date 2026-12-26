//! Carries the traffic of a tunnel in a program instead of the kernel.

use std::{
    env, io,
    os::unix::{net::UnixStream, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
    thread::sleep,
    time::{Duration, Instant},
};

use perigee_core::interface_name::InterfaceName;

use crate::TunnelError;

const PLACE_OF_SOCKETS: &str = "/var/run";
const TIME_TO_CHANGE: Duration = Duration::from_secs(10);
const PAUSE: Duration = Duration::from_millis(20);

/// A running program. It ends by itself as soon as its interface is gone.
#[derive(Debug, Clone)]
pub struct Driver {
    child: Arc<Mutex<Child>>,
}

impl Driver {
    /// Takes over an interface that exists already.
    pub fn start(kind: &str, interface: &InterfaceName) -> Result<Self, TunnelError> {
        let program = format!("{kind}-go");
        let socket = socket_of(kind, interface);
        // The predecessor removes its socket at the end, which could be ours.
        if !comes_true(|| !answers(&socket)) {
            let reason = format!("Another {program} still controls {interface}");
            return Err(TunnelError::Failed(reason));
        }
        let mut command = Command::new(&program);
        command
            .args(["-f", interface.as_str()])
            // It needs none of the secrets that the panel may have got.
            .env_clear()
            .envs(env::var_os("PATH").map(|path| ("PATH", path)))
            .env("LOG_LEVEL", "error")
            .stdin(Stdio::null())
            .stdout(io::stderr())
            .stderr(Stdio::inherit())
            .process_group(0);
        let child = command.spawn().map_err(|error| {
            TunnelError::Failed(format!(
                "{program} could not run: {error}. Only the perigee-user image contains it."
            ))
        })?;
        let driver = Self {
            child: Arc::new(Mutex::new(child)),
        };
        if comes_true(|| answers(&socket) || !driver.is_running()) && driver.is_running() {
            return Ok(driver);
        }
        driver.end();
        let reason = format!("{program} does not control {interface}");
        Err(TunnelError::Failed(reason))
    }

    pub fn is_running(&self) -> bool {
        matches!(self.child().try_wait(), Ok(None))
    }

    /// After its interface was removed.
    pub fn wait_for_end(&self) {
        if !comes_true(|| !self.is_running()) {
            self.end();
        }
    }

    fn end(&self) {
        let mut child = self.child();
        let ended = child.kill().and_then(|()| child.wait());
        if let Err(error) = ended {
            eprintln!("Could not end the driver of a tunnel: {error}");
        }
    }

    fn child(&self) -> std::sync::MutexGuard<'_, Child> {
        self.child.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn socket_of(kind: &str, interface: &InterfaceName) -> PathBuf {
    let place = Path::new(PLACE_OF_SOCKETS).join(kind);
    place.join(format!("{interface}.sock"))
}

/// The file alone says nothing, because it stays if the program was killed.
fn answers(socket: &Path) -> bool {
    UnixStream::connect(socket).is_ok()
}

fn comes_true(condition: impl Fn() -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < TIME_TO_CHANGE {
        if condition() {
            return true;
        }
        sleep(PAUSE);
    }
    false
}
