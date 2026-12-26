use std::{
    collections::{BTreeMap, HashMap},
    net::IpAddr,
    sync::{Arc, LazyLock, Mutex},
};

use argon2::{
    Algorithm, Argon2, Params, Version,
    password_hash::{PasswordHasher, phc::PasswordHash},
};
use axum::{
    Router,
    body::{Body, Bytes, HttpBody, to_bytes},
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use hyper::body::Frame;
use jiff::{SignedDuration, Timestamp};
use perigee::{
    failure::Failure,
    http::serve::{Peer, router},
    outside::{
        names::{Names, PublicAddresses},
        web::{Question, Web, WebError},
    },
    panel::{Panel, Surroundings},
    settings::Settings,
};
use perigee_core::{
    model::ClientId,
    permission::{Role, UserId},
    secret::Secret,
};
use perigee_net::SimulatedTunnel;
use perigee_store::{NewClient, NewUser, SetupStep, Store};
use rusqlite::Connection;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::runtime::Runtime;
use tower::ServiceExt;

pub const ADMIN: &str = "admin";
/// Not an administrator, and the owner of one client.
pub const OWNER: &str = "owner";
pub const PASSWORD: &str = "correct horse battery";
pub const ADMIN_ID: UserId = UserId(1);
pub const OWNER_ID: UserId = UserId(2);
pub const ADMINS_CLIENT: ClientId = ClientId(1);
pub const OWNERS_CLIENT: ClientId = ClientId(2);

/// Logins in tests would take seconds with the strength of real hashes.
static HASH: LazyLock<Secret> = LazyLock::new(|| {
    let parameters = Params::new(8, 1, 1, None).unwrap();
    let weak = Argon2::new(Algorithm::Argon2id, Version::V0x13, parameters);
    let hash: PasswordHash = weak.hash_password(PASSWORD.as_bytes()).unwrap();
    Secret::new(hash.to_string())
});

pub struct World {
    pub panel: Arc<Panel>,
    pub tunnel: Arc<SimulatedTunnel>,
    pub internet: Arc<FakeInternet>,
    clock: Arc<Mutex<Timestamp>>,
    router: Router,
    pub runtime: Runtime,
    folder: TempDir,
}

impl World {
    /// After the setup, with two users who have one client each.
    pub fn new() -> Self {
        Self::with(&[])
    }

    pub fn with(variables: &[(&str, &str)]) -> Self {
        let world = Self::before_setup(variables);
        world
            .panel
            .save(|tables| {
                for (name, role) in [(ADMIN, Role::Admin), (OWNER, Role::Client)] {
                    tables.users().insert(&NewUser {
                        username: name.to_owned(),
                        password_hash: Some(HASH.clone()),
                        email: Some(format!("{name}@example.test")),
                        name: name.to_owned(),
                        role,
                        oauth: None,
                    })?;
                }
                let defaults = tables.interfaces().defaults()?;
                for (owner, number) in [(ADMIN_ID, 2), (OWNER_ID, 3)] {
                    let key = Secret::new(format!("private key {number}"));
                    let client = NewClient {
                        owner,
                        name: &format!("Client {number}"),
                        ipv4_address: format!("10.8.0.{number}").parse().unwrap(),
                        ipv6_address: format!("fdcc:ad94:bacf:61a4::cafe:{number}")
                            .parse()
                            .unwrap(),
                        private_key: Some(&key),
                        public_key: &format!("public key {number}"),
                        pre_shared_key: None,
                        expires_at: None,
                        enabled: true,
                    };
                    tables.clients().insert(&client, &defaults)?;
                }
                tables.general().update_setup_step(SetupStep::Done)?;
                Ok::<_, Failure>(())
            })
            .unwrap();
        world.panel.commit_and_restart(|_| Ok(())).unwrap();
        world
    }

    pub fn before_setup(variables: &[(&str, &str)]) -> Self {
        let find = |name: &str| {
            let mut all = [("PORT", "51821")].iter().chain(variables).rev();
            let found = all.find(|(known, _)| *known == name);
            found.map(|(_, value)| (*value).to_owned())
        };
        let settings = Settings::read(find, || false).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let now: Timestamp = "2026-12-24T10:00:00Z".parse().unwrap();
        let clock = Arc::new(Mutex::new(now));
        let tunnel = Arc::new(SimulatedTunnel::default());
        let internet = Arc::new(FakeInternet::default());
        let path = folder.path().join("wg-easy.db");
        let surroundings = Surroundings {
            store: Store::open(&path, settings.interface.clone(), settings.ipv6, now).unwrap(),
            tunnel: tunnel.clone(),
            web: Box::new(Shared(internet.clone())),
            names: Box::new(Shared(internet.clone())),
            clock: Box::new({
                let clock = clock.clone();
                move || *clock.lock().unwrap()
            }),
        };
        let panel = Arc::new(Panel::new(settings, surroundings).unwrap());
        Self {
            router: router(panel.clone()),
            panel,
            tunnel,
            internet,
            clock,
            runtime: Runtime::new().unwrap(),
            folder,
        }
    }

    pub fn database(&self) -> std::path::PathBuf {
        self.folder.path().join("wg-easy.db")
    }

    /// For what no part of the panel can do.
    pub fn edit_database(&self, statement: &str) {
        let database = Connection::open(self.database()).unwrap();
        assert_eq!(database.execute(statement, []).unwrap(), 1);
    }

    /// Lets the database fail, or work again.
    pub fn change_schema(&self, statement: &str) {
        let database = Connection::open(self.database()).unwrap();
        database.execute_batch(statement).unwrap();
    }

    pub fn wait(&self, duration: SignedDuration) {
        *self.clock.lock().unwrap() += duration;
    }

    pub fn browser(&self) -> Browser<'_> {
        Browser {
            world: self,
            cookies: BTreeMap::new(),
            headers: HeaderMap::new(),
            address: "198.51.100.1".parse().unwrap(),
        }
    }

    /// A browser in which this user has logged in.
    pub fn signed_in(&self, username: &str) -> Browser<'_> {
        let mut browser = self.browser();
        let reply = browser.log_in(username, PASSWORD);
        assert_eq!(reply.json(), json!({ "status": "success" }));
        browser
    }
}

#[derive(Clone)]
pub struct Browser<'a> {
    world: &'a World,
    pub cookies: BTreeMap<String, String>,
    pub headers: HeaderMap,
    pub address: IpAddr,
}

impl Browser<'_> {
    pub fn log_in(&mut self, username: &str, password: &str) -> Reply {
        let body = json!({ "username": username, "password": password, "remember": false });
        self.post("/api/auth/password", &body)
    }

    pub fn get(&mut self, path: &str) -> Reply {
        self.send(&Method::GET, path, Vec::new())
    }

    pub fn post(&mut self, path: &str, body: &Value) -> Reply {
        self.send(&Method::POST, path, body.to_string())
    }

    pub fn put(&mut self, path: &str, body: &Value) -> Reply {
        self.send(&Method::PUT, path, body.to_string())
    }

    pub fn delete(&mut self, path: &str) -> Reply {
        self.send(&Method::DELETE, path, Vec::new())
    }

    pub fn send(&mut self, method: &Method, path: &str, body: impl Into<Body>) -> Reply {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::HOST, "panel.example.test")
            .extension(Peer(self.address))
            .body(body.into())
            .unwrap();
        let cookies = self.cookies.iter();
        let cookies: Vec<_> = cookies
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        let headers = request.headers_mut();
        headers.extend(self.headers.clone());
        headers.insert(header::COOKIE, cookies.join("; ").parse().unwrap());

        let router = self.world.router.clone();
        let reply = self.world.runtime.block_on(async {
            let response = router.oneshot(request).await.unwrap();
            let (head, body) = response.into_parts();
            Reply {
                status: head.status,
                headers: head.headers,
                body: to_bytes(body, usize::MAX).await.unwrap().to_vec(),
            }
        });
        self.keep_cookies(&reply);
        reply
    }

    fn keep_cookies(&mut self, reply: &Reply) {
        for cookie in reply.headers.get_all(header::SET_COOKIE) {
            let cookie = cookie.to_str().unwrap();
            let (name, value) = cookie.split(';').next().unwrap().split_once('=').unwrap();
            if cookie.contains("Max-Age=0") {
                self.cookies.remove(name);
            } else {
                self.cookies.insert(name.to_owned(), value.to_owned());
            }
        }
    }
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn text(&self) -> String {
        String::from_utf8(self.body.clone()).unwrap()
    }

    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|_| panic!("{}", self.text()))
    }

    pub fn header(&self, name: &str) -> &str {
        let value = self.headers.get(name);
        value.map_or("", |value| value.to_str().unwrap())
    }

    /// The status and the reason that people read.
    pub fn refusal(&self) -> (u16, String) {
        let message = self.json()["message"].as_str().unwrap_or("").to_owned();
        (self.status.as_u16(), message)
    }

    #[track_caller]
    pub fn assert_success(&self) {
        assert!(self.status.is_success(), "{} {}", self.status, self.text());
    }

    #[track_caller]
    pub fn assert_refused(&self, status: u16, message: &str) {
        assert_eq!(self.refusal(), (status, message.to_owned()));
    }
}

/// Lets something happen after the head of a request arrived, but not its body.
pub struct Meanwhile<F> {
    pub event: Option<F>,
    pub body: Option<Vec<u8>>,
}

impl<F: FnOnce() + Unpin> HttpBody for Meanwhile<F> {
    type Data = Bytes;
    type Error = std::convert::Infallible;

    fn poll_frame(
        mut self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        if let Some(event) = self.event.take() {
            event();
        }
        let body = self.body.take();
        std::task::Poll::Ready(body.map(|body| Ok(Frame::data(body.into()))))
    }
}

/// Answers with what a test prepared, and remembers what it was asked.
#[derive(Default)]
pub struct FakeInternet {
    pages: Mutex<HashMap<String, Value>>,
    questions: Mutex<Vec<Question>>,
    pub delay: Mutex<std::time::Duration>,
}

impl FakeInternet {
    pub fn publish(&self, address: &str, answer: Value) {
        self.pages
            .lock()
            .unwrap()
            .insert(address.to_owned(), answer);
    }

    pub fn questions(&self) -> Vec<Question> {
        self.questions.lock().unwrap().clone()
    }
}

struct Shared(Arc<FakeInternet>);

impl Web for Shared {
    fn ask(&self, question: &Question) -> Result<Value, WebError> {
        self.0.questions.lock().unwrap().push(question.clone());
        std::thread::sleep(*self.0.delay.lock().unwrap());
        let pages = self.0.pages.lock().unwrap();
        let answer = pages.get(&question.address).cloned();
        answer.ok_or_else(|| WebError::new("nobody answers"))
    }
}

impl Names for Shared {
    fn public_addresses(&self) -> PublicAddresses {
        PublicAddresses {
            ipv4: Some("192.0.2.80".parse().unwrap()),
            ipv6: None,
            names: vec!["vpn.example.test".to_owned()],
        }
    }
}
