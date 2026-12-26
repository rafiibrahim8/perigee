use std::{
    collections::HashSet,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU16, Ordering},
};

use perigee_core::{
    config::{ConfigOptions, Protocol},
    model::{Client, ClientId, Hooks, Interface, PeerObfuscation, SharedObfuscation},
    number::Number,
    permission::UserId,
    secret::Secret,
};
use perigee_net::{Carrier, LinuxTunnel, SavedState, Scope, Tunnel, TunnelError};
use tempfile::TempDir;

/// `tests/network/refusing` looks here.
const WISHES: &str = "/tmp/refuse";

pub const JOURNAL: &str = "perigee-recovery.json";

static NEXT: AtomicU16 = AtomicU16::new(0);

/// One tunnel with a name, a port and a folder of its own, so that tests can
/// run at the same time.
pub struct World {
    pub tunnel: LinuxTunnel,
    pub saved: SavedState,
    pub name: String,
    pub number: u16,
    pub folder: PathBuf,
    carrier: Carrier,
    /// Removes the folder at the end.
    temporary: Option<TempDir>,
}

impl World {
    pub fn new() -> Self {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let temporary = tempfile::tempdir().unwrap();
        let mut world = Self::at(number, temporary.path().to_owned());
        world.temporary = Some(temporary);
        world
    }

    /// The same number and folder always lead to the same tunnel.
    pub fn at(number: u16, folder: PathBuf) -> Self {
        let name = format!("wgtest{number}");
        Self {
            tunnel: open(Carrier::Kernel, &folder),
            saved: SavedState {
                interface: interface(&name, number),
                hooks: Hooks::default(),
                clients: (1..=3).map(|client| self::client(number, client)).collect(),
                default_allowed_ips: vec!["0.0.0.0/0".to_owned(), "::/0".to_owned()],
            },
            name,
            number,
            folder,
            carrier: Carrier::Kernel,
            temporary: None,
        }
    }

    /// As if the panel had been killed and started again.
    pub fn forget(&mut self) {
        self.tunnel = open(self.carrier, &self.folder);
    }

    /// As if the other image had been started with the same data.
    pub fn change_carrier(&mut self, carrier: Carrier) {
        self.carrier = carrier;
        self.forget();
    }

    /// The same, but with `DISABLE_IPV6`.
    pub fn forget_ipv6(&mut self) {
        let without_ipv6 = ConfigOptions {
            ipv6: false,
            ..options()
        };
        self.tunnel = LinuxTunnel::new(without_ipv6, self.carrier, &self.folder);
    }

    pub fn started() -> Self {
        let world = Self::new();
        world.apply(Scope::Restart).unwrap();
        world
    }

    pub fn apply(&self, scope: Scope) -> Result<(), TunnelError> {
        self.tunnel.apply(&self.saved, scope)
    }

    pub fn needs_attention(&self, scope: Scope) -> String {
        match self.apply(scope) {
            Err(TunnelError::NeedsAttention(advice)) => advice,
            other => panic!("expected to need attention: {other:?}"),
        }
    }

    pub fn fails(&self, scope: Scope) -> String {
        match self.apply(scope) {
            Err(TunnelError::Failed(reason)) => reason,
            other => panic!("expected a failure: {other:?}"),
        }
    }

    pub fn exists(&self) -> bool {
        self.index().is_some()
    }

    pub fn index(&self) -> Option<String> {
        self.about("ifindex")
    }

    pub fn mtu(&self) -> String {
        self.about("mtu").unwrap()
    }

    fn about(&self, property: &str) -> Option<String> {
        let path = format!("/sys/class/net/{}/{property}", self.name);
        let value = fs::read_to_string(path).ok()?;
        Some(value.trim().to_owned())
    }

    pub fn peers(&self) -> Vec<String> {
        let peers = self.tunnel.peers().unwrap().into_iter();
        let mut keys: Vec<_> = peers.map(|peer| peer.public_key).collect();
        keys.sort();
        keys
    }

    pub fn show(&self, property: &str) -> String {
        run("wg", &["show", &self.name, property])
    }

    pub fn path(&self, file: &str) -> PathBuf {
        self.folder.join(file)
    }

    /// Every hook adds its name to a file.
    pub fn record_hooks(&mut self) {
        let note = |hook| format!("echo {hook} >> {}", self.path("ran").display());
        self.saved.hooks = Hooks {
            pre_up: note("PreUp"),
            post_up: note("PostUp"),
            pre_down: note("PreDown"),
            post_down: note("PostDown"),
        };
    }

    /// As if the journal came from another container, whose network had the same
    /// number.
    pub fn move_to_new_container(&mut self) {
        let path = self.path(JOURNAL);
        let journal = fs::read_to_string(&path).unwrap();
        let moved = journal.replace("\"container_start\":\"", "\"container_start\":\"9");
        assert_ne!(moved, journal);
        fs::write(path, moved).unwrap();
        self.forget();
    }

    /// Something else makes an interface with the same name.
    pub fn replace_interface(&self) {
        run("ip", &["link", "delete", "dev", &self.name]);
        run(
            "ip",
            &["link", "add", "dev", &self.name, "type", "wireguard"],
        );
    }

    /// The rules of the tunnel in the words of `iptables` or `ip6tables`.
    pub fn rules(&self, program: &str) -> Vec<String> {
        let rules = run(program, &["-S"]);
        let is_ours = |rule: &&str| rule.split(' ').any(|word| word.ends_with(&self.name));
        rules.lines().filter(is_ours).map(str::to_owned).collect()
    }

    /// Lets a program fail if it is called like this. For `iptables-restore`,
    /// this includes the rules.
    pub fn refuse(&self, command: &str) {
        fs::create_dir_all(WISHES).unwrap();
        fs::write(self.wish(), command.replace("%i", &self.name)).unwrap();
    }

    /// Lets `ip` or `wg` take a minute if they are called like this.
    pub fn slow_down(&self, command: &str) {
        self.refuse(command);
        fs::rename(self.wish(), self.wish().with_extension("slow")).unwrap();
    }

    /// Lets a program wait for a second before it does its work.
    pub fn delay(&self, command: &str) {
        self.refuse(command);
        fs::rename(self.wish(), self.wish().with_extension("late")).unwrap();
    }

    /// Lets a hook decide when programs begin to fail, with a file that has the
    /// name of the interface and ends with `.armed`.
    pub fn only_when_armed(&self) {
        fs::rename(self.wish(), self.wish().with_extension("trap")).unwrap();
    }

    /// A network that no other test uses.
    pub fn site(&self, last: &str) -> String {
        let (high, low) = (self.number / 256, self.number % 256);
        format!("172.{}.{low}.{last}", 16 + high)
    }

    /// Commands with these words fail as if the kernel had no WireGuard.
    pub fn without_kernel_support(&self, words: &str) {
        self.refuse(words);
        fs::rename(self.wish(), self.wish().with_extension("unknown")).unwrap();
    }

    pub fn refuse_nothing(&self) {
        let _ = fs::remove_file(self.wish());
        for extension in ["slow", "late", "unknown", "trap", "armed"] {
            let _ = fs::remove_file(self.wish().with_extension(extension));
        }
    }

    fn wish(&self) -> PathBuf {
        PathBuf::from(WISHES).join(&self.name)
    }

    /// Which hooks ran since the last question.
    pub fn hooks_that_ran(&self) -> String {
        let text = fs::read_to_string(self.path("ran")).unwrap_or_default();
        let _ = fs::remove_file(self.path("ran"));
        text.trim().replace('\n', " ")
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.refuse_nothing();
        let _ = self.tunnel.stop();
    }
}

/// `tests/network/machine` runs all tests with both.
pub fn protocol() -> Protocol {
    match env::var("PROTOCOL").as_deref() {
        Ok("amneziawg") => Protocol::AmneziaWg,
        _ => Protocol::WireGuard,
    }
}

/// How the kernel calls the interfaces of this protocol.
pub fn kind() -> &'static str {
    match protocol() {
        Protocol::WireGuard => "wireguard",
        Protocol::AmneziaWg => "amneziawg",
    }
}

pub fn options() -> ConfigOptions {
    ConfigOptions {
        protocol: protocol(),
        ipv6: true,
        ui_port: 51821,
    }
}

fn open(carrier: Carrier, folder: &Path) -> LinuxTunnel {
    LinuxTunnel::new(options(), carrier, folder)
}

/// Only matters for `AmneziaWG`.
fn shared_obfuscation() -> SharedObfuscation {
    let header = |number: u32| Some(number.to_string());
    SharedObfuscation {
        padding_sizes: [
            Some(Number::from(122_u32)),
            Some(Number::from(77_u32)),
            None,
            None,
        ],
        magic_headers: [
            header(1_234_567),
            header(2_345_678),
            header(3_456_789),
            header(4_567_890),
        ],
        header_protection_key: None,
        random_trailers: None,
    }
}

/// Everyone except the clients with these numbers.
pub fn without(clients: &[i64]) -> HashSet<String> {
    let numbers = (1..=3).filter(|number| !clients.contains(number));
    numbers.map(key).collect()
}

pub fn run(program: &str, arguments: &[&str]) -> String {
    let output = Command::new(program).args(arguments).output().unwrap();
    let complaint = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "{program} {arguments:?}: {complaint}"
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

pub fn key(number: i64) -> String {
    let letter = char::from(b'A' + u8::try_from(number).unwrap());
    format!("{}A=", letter.to_string().repeat(42))
}

fn interface(name: &str, number: u16) -> Interface {
    Interface {
        name: name.parse().unwrap(),
        device: "eth0".to_owned(),
        port: 40_000 + number,
        private_key: Secret::new(key(25)),
        public_key: String::new(),
        ipv4_subnet: format!("10.{}.{}.0/24", number / 256, number % 256)
            .parse()
            .unwrap(),
        ipv6_subnet: format!("fd00:{number}::/64").parse().unwrap(),
        mtu: None,
        routing_table: "auto".to_owned(),
        shared_obfuscation: shared_obfuscation(),
        obfuscation: PeerObfuscation::default(),
        enabled: true,
        firewall_enabled: false,
    }
}

fn client(world: u16, number: i64) -> Client {
    Client {
        id: ClientId(number),
        owner: UserId(1),
        name: format!("Client {number}"),
        enabled: true,
        ipv4_address: format!("10.{}.{}.{}", world / 256, world % 256, number + 1),
        ipv6_address: format!("fd00:{world}::{}", number + 1),
        private_key: None,
        public_key: key(number),
        pre_shared_key: Some(Secret::new(key(number + 10))),
        expires_at: None,
        allowed_ips: None,
        dns: None,
        server_allowed_ips: Vec::new(),
        firewall_ips: None,
        server_endpoint: None,
        persistent_keepalive: Number::from(0_u32),
        mtu: None,
        obfuscation: PeerObfuscation::default(),
        hooks: Hooks::default(),
    }
}
