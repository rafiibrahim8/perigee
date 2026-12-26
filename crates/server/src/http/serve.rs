//! Accepts connections and passes complete requests on. Everything has a limit,
//! so nobody can keep others out by being slow or large.

use std::{
    convert::Infallible,
    future::poll_fn,
    net::{IpAddr, SocketAddr},
    pin::pin,
    sync::Arc,
    task::Poll,
    time::{Duration, Instant},
};

use axum::{
    Router,
    body::{Body, HttpBody, to_bytes},
    extract::{Extension, RawPathParams, Request as HttpRequest, State},
    http::{HeaderValue, Response, StatusCode, header},
    routing::{MethodFilter, on},
};
use hyper::{
    server::conn::http1,
    service::{Service, service_fn},
};
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    server::graceful::GracefulShutdown,
    service::TowerToHyperService,
};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    task::{JoinError, spawn_blocking},
    time::{sleep, timeout},
};

use super::{
    answer::Answer,
    call::{Call, Request},
    connections::{Impatient, Places},
    routes::{Admission, ROUTES, Route},
    visitor::Proxies,
    web_files,
};
use crate::{
    failure::{Failure, Refusal, refuse},
    panel::Panel,
    service::setup,
};

/// Systems often allow 1024 open files, and saving changes needs some too.
const MOST_CONNECTIONS: usize = 768;
const LARGEST_HEAD: usize = 64 * 1024;
const TIME_FOR_HEAD: Duration = Duration::from_secs(15);
const TIME_FOR_BODY: Duration = Duration::from_secs(30);
/// Without any progress in what the visitor reads.
const TIME_TO_READ: Duration = Duration::from_secs(30);
/// After this, the current answer is the last one of a connection.
const LONG_CONNECTION: Duration = Duration::from_secs(10 * 60);
const LONGEST_CONNECTION: Duration = Duration::from_secs(15 * 60);
const TIME_TO_FINISH: Duration = Duration::from_secs(8);
const TIME_BETWEEN_WARNINGS: Duration = Duration::from_secs(60);
const PAUSE_AFTER_FAILURE: Duration = Duration::from_millis(100);

/// The other end of the connection, which may be a proxy.
#[derive(Debug, Clone, Copy)]
pub struct Peer(pub IpAddr);

/// Answers requests until `stop`, and then finishes those that have begun.
pub async fn serve(listener: TcpListener, panel: Arc<Panel>, stop: impl Future<Output = ()>) {
    let shutdown = GracefulShutdown::new();
    until(stop, accept_all(&listener, &panel, &shutdown)).await;
    drop(listener);
    if timeout(TIME_TO_FINISH, shutdown.shutdown()).await.is_err() {
        eprintln!("Some connections did not end in time");
    }
}

/// Works until told to stop, wherever the work is at that moment.
async fn until(stop: impl Future<Output = ()>, work: impl Future<Output = ()>) {
    let (mut stop, mut work) = (pin!(stop), pin!(work));
    poll_fn(|context| match stop.as_mut().poll(context) {
        Poll::Ready(()) => Poll::Ready(()),
        Poll::Pending => work.as_mut().poll(context),
    })
    .await;
}

async fn accept_all(listener: &TcpListener, panel: &Arc<Panel>, shutdown: &GracefulShutdown) {
    let router = router(Arc::clone(panel));
    let proxies = Proxies(&panel.settings.trusted_proxies);
    let connections = Arc::new(Semaphore::new(MOST_CONNECTIONS));
    let places = Places::default();
    let mut latest_warning: Option<Instant> = None;
    while let Ok(connection_permit) = Arc::clone(&connections).acquire_owned().await {
        let (stream, peer) = match listener.accept().await {
            Ok(connection) => connection,
            Err(error) => {
                eprintln!("Could not accept a connection: {error}");
                sleep(PAUSE_AFTER_FAILURE).await;
                continue;
            }
        };
        let is_proxy = proxies.trusts(peer.ip().to_canonical());
        let Some(place) = places.take(peer.ip(), is_proxy) else {
            if latest_warning.is_none_or(|moment| moment.elapsed() > TIME_BETWEEN_WARNINGS) {
                latest_warning = Some(Instant::now());
                eprintln!("Refusing more connections from {}", peer.ip());
            }
            continue;
        };
        let connection = converse(stream, peer, router.clone(), shutdown);
        tokio::spawn(async move {
            // Visitors who hang up are nothing to worry about.
            let _ = timeout(LONGEST_CONNECTION, connection).await;
            drop((place, connection_permit));
        });
    }
}

fn converse(
    stream: TcpStream,
    peer: SocketAddr,
    router: Router,
    shutdown: &GracefulShutdown,
) -> impl Future<Output = Result<(), hyper::Error>> + use<> {
    let router = TowerToHyperService::new(router);
    let start = Instant::now();
    let service = service_fn(move |mut request: hyper::Request<_>| {
        request.extensions_mut().insert(Peer(peer.ip()));
        let answer = router.call(request);
        async move {
            let mut answer = answer.await?;
            if start.elapsed() > LONG_CONNECTION {
                let close = HeaderValue::from_static("close");
                answer.headers_mut().insert(header::CONNECTION, close);
            }
            Ok::<_, Infallible>(answer)
        }
    });
    let connection = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(TIME_FOR_HEAD)
        .max_buf_size(LARGEST_HEAD)
        .serve_connection(TokioIo::new(Impatient::new(stream, TIME_TO_READ)), service);
    shutdown.watch(connection)
}

pub fn router(panel: Arc<Panel>) -> Router {
    let mut router = Router::new();
    for route in ROUTES {
        // Every method in the table has a filter, which a test confirms.
        let Ok(method) = MethodFilter::try_from(route.method.clone()) else {
            continue;
        };
        let handle = move |State(panel): State<Arc<Panel>>,
                           Extension(Peer(peer)): Extension<Peer>,
                           parameters: RawPathParams,
                           request: HttpRequest| {
            let parameters = parameters.iter();
            let path_values = parameters
                .map(|(name, value)| (name.to_owned(), value.to_owned()))
                .collect();
            respond(panel, Page::Known(route), peer, path_values, request)
        };
        router = router.route(route.path, on(method, handle));
    }
    let other = |page| {
        move |State(panel): State<Arc<Panel>>,
              Extension(Peer(peer)): Extension<Peer>,
              request: HttpRequest| respond(panel, page, peer, Vec::new(), request)
    };
    router
        .method_not_allowed_fallback(other(Page::WrongMethod))
        .fallback(other(Page::Missing))
        .with_state(panel)
}

#[derive(Clone, Copy)]
enum Page {
    Known(&'static Route),
    WrongMethod,
    Missing,
}

impl Page {
    fn largest_body(self) -> usize {
        match self {
            Self::Known(route) => route.largest_body(),
            Self::WrongMethod | Self::Missing => 0,
        }
    }

    fn admit(self, call: &Call) -> Result<Admission, Failure> {
        let Request {
            method, headers, ..
        } = call.request;
        let path = call.request.address.path();
        if let Some(asset) = web_files::asset(method, path, headers) {
            return Ok(Box::new(|_| Ok(asset)));
        }
        if !path.starts_with("/api/") {
            let step = call.panel.read(|tables| tables.general().setup_step())?;
            if let Some(target) = setup::redirect(path, step) {
                return Ok(Box::new(move |_| Answer::redirect(target)));
            }
        }
        match self {
            Self::Known(route) => route.admit(call),
            Self::WrongMethod => Err(refuse(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed")),
            Self::Missing => match web_files::page(method, path, headers) {
                Some(page) => Ok(Box::new(|_| Ok(page))),
                None => Err(refuse(StatusCode::NOT_FOUND, "Page not found")),
            },
        }
    }
}

async fn respond(
    panel: Arc<Panel>,
    page: Page,
    peer: IpAddr,
    path_values: Vec<(String, String)>,
    request: HttpRequest,
) -> Response<Body> {
    let (head, body) = request.into_parts();
    let request = Request {
        method: head.method,
        address: head.uri,
        headers: head.headers,
        path_values,
        body: Vec::new(),
        peer,
    };
    let answered = answer(panel, page, request, body).await;
    let answer = answered.unwrap_or_else(|error| {
        eprintln!("A request ended unexpectedly: {error}");
        Answer::refusal(&something_broke(), "")
    });
    answer.into()
}

/// Passwords and the database take their time, so they get threads of their
/// own. Other visitors must not wait.
async fn answer(
    panel: Arc<Panel>,
    page: Page,
    request: Request,
    body: Body,
) -> Result<Answer, JoinError> {
    let deciding = Arc::clone(&panel);
    let (admission, mut request, upload) = spawn_blocking(move || {
        let call = Call::new(&deciding, &request);
        let admission = page.admit(&call);
        let upload = deciding.uploads.take(call.visitor, false);
        (admission, request, upload)
    })
    .await?;
    let admission = match admission {
        Ok(_) if upload.is_none() => Err(refuse(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many requests at once",
        )),
        Ok(admission) => match receive(body, page.largest_body()).await {
            Ok(body) => {
                request.body = body;
                Ok(admission)
            }
            Err(failure) => Err(failure),
        },
        Err(failure) => Err(failure),
    };
    drop(upload);
    spawn_blocking(move || {
        let call = Call::new(&panel, &request);
        let answer = admission.and_then(|answer| answer(&call));
        answer.unwrap_or_else(|failure| explanation(&call, failure))
    })
    .await
}

async fn receive(body: Body, largest: usize) -> Result<Vec<u8>, Failure> {
    let too_large = || {
        refuse(
            StatusCode::PAYLOAD_TOO_LARGE,
            "The request is incomplete or too large",
        )
    };
    let announced = usize::try_from(body.size_hint().lower());
    if announced.is_ok_and(|size| size > largest) {
        return Err(too_large());
    }
    match timeout(TIME_FOR_BODY, to_bytes(body, largest)).await {
        Ok(Ok(body)) => Ok(body.into()),
        Ok(Err(_)) => Err(too_large()),
        Err(_) => Err(refuse(
            StatusCode::REQUEST_TIMEOUT,
            "The request took too long",
        )),
    }
}

fn explanation(call: &Call, failure: Failure) -> Answer {
    let refusal = match failure {
        Failure::Refused(refusal) => refusal,
        Failure::Internal(cause) => {
            let request = call.request;
            // The query may hold a secret, and so may the path of a link.
            eprintln!("{} request failed: {cause}", request.method);
            something_broke()
        }
    };
    let Request {
        method, headers, ..
    } = call.request;
    let path = call.request.address.path();
    web_files::refusal(&refusal, method, path, headers)
        .unwrap_or_else(|| Answer::refusal(&refusal, &call.address()))
}

fn something_broke() -> Refusal {
    Refusal {
        status: StatusCode::INTERNAL_SERVER_ERROR,
        title: "Server Error".into(),
        message: "Server Error".into(),
        retry_after_seconds: None,
        issues: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::future::pending;

    use tokio::runtime::Runtime;

    use super::*;

    /// Announces ten bytes and sends none.
    struct Announcement;

    impl HttpBody for Announcement {
        type Data = axum::body::Bytes;
        type Error = std::convert::Infallible;

        fn poll_frame(
            self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
        ) -> Poll<Option<Result<hyper::body::Frame<Self::Data>, Self::Error>>> {
            Poll::Pending
        }

        fn size_hint(&self) -> hyper::body::SizeHint {
            hyper::body::SizeHint::with_exact(10)
        }
    }

    #[test]
    fn every_route_can_be_reached() {
        for route in ROUTES {
            assert!(MethodFilter::try_from(route.method.clone()).is_ok());
        }
    }

    #[test]
    fn nobody_waits_for_a_body_that_is_too_large() {
        let received = async { receive(Body::new(Announcement), 9).await };
        let refused = Runtime::new().unwrap().block_on(received).unwrap_err();
        assert!(matches!(refused, Failure::Refused(refusal) if refusal.status == 413));
    }

    #[test]
    fn work_ends_when_told() {
        let runtime = Runtime::new().unwrap();
        runtime.block_on(until(async {}, pending()));
    }
}
