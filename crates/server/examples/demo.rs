//! A panel to look at and to test the interface with. Its tunnel only pretends
//! to exist, its data is made up, and everything is gone when it ends.
//!
//! It is configured like a real panel, so it needs at least `PORT`. `demo`
//! starts before the setup. `demo 7` has an administrator and 7 clients.

#![allow(clippy::unwrap_used, reason = "nothing depends on a demonstration")]

use std::{future::pending, sync::Arc, time::Duration};

use jiff::{SignedDuration, Timestamp};
use perigee::{
    failure::Failure,
    http::serve::serve,
    outside::{
        names::{Names, PublicAddresses},
        web::{Question, Web, WebError},
    },
    panel::{Panel, Surroundings},
    settings::Settings,
};
use perigee_core::{permission::Role, secret::Secret};
use perigee_net::{PeerStatus, SimulatedTunnel};
use perigee_store::{NewClient, NewUser, Store};
use tokio::{net::TcpListener, runtime::Runtime, time::interval};

const PASSWORD: &str = "correct horse battery";
const SETUP: [(&str, &str); 5] = [
    ("INIT_ENABLED", "true"),
    ("INIT_USERNAME", "admin"),
    ("INIT_PASSWORD", PASSWORD),
    ("INIT_HOST", "vpn.example.test"),
    ("INIT_PORT", "51820"),
];

struct Sample {
    name: &'static str,
    /// Bytes per second. Without any, the device is not connected.
    download: u64,
    upload: u64,
    minutes_since_handshake: i64,
}

const fn sample(name: &'static str, download: u64, upload: u64, minutes: i64) -> Sample {
    Sample {
        name,
        download,
        upload,
        minutes_since_handshake: minutes,
    }
}

const SAMPLES: [Sample; 7] = [
    sample("MacBook Pro", 4_200_000, 310_000, 0),
    sample("Pixel 10", 85_000, 12_000, 1),
    sample("Home NAS", 120_000, 1_100_000, 2),
    sample("Kitchen tablet", 0, 0, 180),
    sample("Office router", 640_000, 220_000, 1),
    sample("Guest laptop", 0, 0, 2 * 24 * 60),
    sample("Old phone", 0, 0, 41 * 24 * 60),
];
const TURNED_OFF: usize = 6;
const EXPIRING: usize = 5;

struct NoInternet;

impl Web for NoInternet {
    fn ask(&self, _: &Question) -> Result<serde_json::Value, WebError> {
        Err(WebError::new("a demonstration stays offline"))
    }
}

impl Names for NoInternet {
    fn public_addresses(&self) -> PublicAddresses {
        PublicAddresses {
            ipv4: Some("192.0.2.80".parse().unwrap()),
            ipv6: None,
            names: vec!["vpn.example.test".to_owned()],
        }
    }
}

fn main() {
    let clients = std::env::args().nth(1).map(|count| count.parse().unwrap());
    let folder = tempfile::tempdir().unwrap();
    let setup = if clients.is_some() { &SETUP[..] } else { &[] };
    let find = |name: &str| {
        let known = setup.iter().find(|(known, _)| *known == name);
        known.map_or_else(
            || std::env::var(name).ok(),
            |(_, value)| Some((*value).to_owned()),
        )
    };
    let settings = Settings::read(find, || false).unwrap();
    let tunnel = Arc::new(SimulatedTunnel::default());
    let path = folder.path().join("demo.db");
    let interface = settings.interface.clone();
    let surroundings = Surroundings {
        store: Store::open(&path, interface, settings.ipv6, Timestamp::now()).unwrap(),
        tunnel: tunnel.clone(),
        web: Box::new(NoInternet),
        names: Box::new(NoInternet),
        clock: Box::new(Timestamp::now),
    };
    let panel = Arc::new(Panel::new(settings, surroundings).unwrap());
    if let Some(setup) = &panel.settings.initial_setup {
        panel.initialize(setup).unwrap();
    }
    add_people(&panel, clients.unwrap_or(0));
    Runtime::new().unwrap().block_on(async {
        let listener = TcpListener::bind(panel.settings.listen_on).await.unwrap();
        let pretending = pretend(Arc::clone(&panel), tunnel, clients.unwrap_or(0));
        tokio::spawn(pretending);
        serve(listener, panel, pending()).await;
    });
}

fn key(number: usize) -> Secret {
    use base64::{Engine, prelude::BASE64_STANDARD};
    let mut bytes = [7; 32];
    bytes[..8].copy_from_slice(&number.to_le_bytes());
    Secret::new(BASE64_STANDARD.encode(bytes))
}

fn add_people(panel: &Panel, clients: usize) {
    if clients == 0 {
        return;
    }
    let change = |tables: &perigee_store::Tables| {
        let users = tables.users();
        let administrator = users.all()?.remove(0);
        let helper = users.insert(&NewUser {
            username: "helper".into(),
            password_hash: administrator.password_hash,
            email: None,
            name: "Helper".into(),
            role: Role::Client,
            oauth: None,
        })?;
        let defaults = tables.interfaces().defaults()?;
        for (index, sample) in SAMPLES.iter().cycle().enumerate().take(clients) {
            let round = index / SAMPLES.len();
            let name = match round {
                0 => sample.name.to_owned(),
                round => format!("{} {}", sample.name, round + 1),
            };
            let soon = (Timestamp::now() + SignedDuration::from_hours(48)).to_string();
            let number = index + 2;
            let public_key = key(number + 100_000);
            let client = NewClient {
                owner: if index % SAMPLES.len() == 1 {
                    helper
                } else {
                    administrator.id
                },
                name: &name,
                ipv4_address: format!("10.8.{}.{}", number / 250, number % 250)
                    .parse()
                    .unwrap(),
                ipv6_address: format!("fdcc:ad94:bacf:61a4::cafe:{number:x}")
                    .parse()
                    .unwrap(),
                private_key: Some(&key(number)),
                public_key: public_key.expose(),
                pre_shared_key: None,
                expires_at: (index % SAMPLES.len() == EXPIRING).then_some(&*soon),
                enabled: index % SAMPLES.len() != TURNED_OFF,
            };
            tables.clients().insert(&client, &defaults)?;
        }
        Ok::<_, Failure>(())
    };
    panel.save(change).unwrap();
    panel.commit_and_restart(|_| Ok(())).unwrap();
}

/// Clients that someone adds later never connect.
async fn pretend(panel: Arc<Panel>, tunnel: Arc<SimulatedTunnel>, clients: usize) {
    let start = Timestamp::now();
    let mut ticks = interval(Duration::from_millis(500));
    let mut transfers = SAMPLES.map(|_| (1_200_000_000, 48_000_000_000));
    let mut time = 0;
    loop {
        ticks.tick().await;
        time += 1;
        for (sample, (received, sent)) in SAMPLES.iter().zip(&mut transfers) {
            // Traffic goes up and down, but the same way every time.
            let percent = 60 + (time * 3 + sample.download / 1000) % 80;
            *sent += sample.download / 2 * percent / 100;
            *received += sample.upload / 2 * percent / 100;
        }
        let known = panel.read(|tables| tables.clients().all()).unwrap();
        let samples = SAMPLES.iter().zip(&transfers).cycle();
        for (client, (sample, (received, sent))) in known.iter().take(clients).zip(samples) {
            let is_connected = sample.download > 0;
            let ago = SignedDuration::from_mins(sample.minutes_since_handshake);
            let latest = if is_connected {
                Timestamp::now()
            } else {
                start
            };
            tunnel.report(PeerStatus {
                public_key: client.client.public_key.clone(),
                endpoint: is_connected.then(|| "198.51.100.7:40000".to_owned()),
                latest_handshake: Some(latest - ago),
                received_bytes: *received,
                sent_bytes: *sent,
            });
        }
    }
}
