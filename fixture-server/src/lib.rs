//! A local HTTP fixture server for the tests of webdiff.
//!
//! webdiff crawls and compares websites. Its tests must not depend on a
//! public website: the content of a public site changes, the site can be
//! down, and each test run sends traffic to a third party. This crate serves
//! fixture sites from `sites/<name>/` on a free loopback port instead, so a
//! test needs no network access outside `127.0.0.1`.
//!
//! - Each [`FixtureServer`] serves one site on its own thread, with its own
//!   tokio runtime, so a synchronous test and an async test use it the same
//!   way. Tests can run in parallel: each server binds port 0 and receives a
//!   free port. The server stops when the handle is dropped.
//! - A site can define the behaviors that static files cannot give in a
//!   `_routes.toml` file: redirects, status codes, delays, truncated bodies,
//!   and Basic Auth. See [`routes`].
//! - The server replaces [`files::ORIGIN_PLACEHOLDER`] (`{{origin}}`) in text
//!   files and redirect targets with its own origin, so fixture files can
//!   contain absolute URLs.
//! - Each server records the requests that it receives. See
//!   [`FixtureServer::requests`].
//! - [`generated`] writes an old site and a new site of any size, for the
//!   tests of a large crawl.
//! - `GET /login?user=example&password=3x4mpl3` starts a cookie session, and
//!   `GET /counter` gives 403 without it.
//!
//! `sites/README.md` lists the fixture sites and each known difference
//! between them.
//!
//! # Origin
//!
//! This crate starts from the axum fixture server of driller
//! (`example/server/` in `zoosky/driller`, commit edbb680, release 0.14.3),
//! copied with the permission of its owner. It keeps the static file serving
//! with the guard against path traversal, the global delay, and the cookie
//! session. It removes the routes that only the driller example plans need
//! (`POST /api/users`, `POST /api/transactions`, and the JSON replies of
//! `GET /` and `DELETE /`, because `/` here serves the index page of a site).
//!
//! # Example
//!
//! ```
//! use webdiff_fixture_server::FixtureServer;
//!
//! let server = FixtureServer::start("site-a").expect("start the fixture server");
//! assert!(server.url().starts_with("http://127.0.0.1:"));
//! assert_eq!(server.url_for("/about.html"), format!("{}/about.html", server.url()));
//! // The server stops here, when `server` is dropped.
//! ```

pub mod files;
pub mod generated;
pub mod routes;

mod app;
mod tls;

use std::future::IntoFuture;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use tokio::sync::oneshot;

pub use app::{Connection, SESSION_PASSWORD, SESSION_USER};

/// The errors of [`FixtureServer::start`] and [`FixtureServer::start_with`].
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The site directory does not exist.
    #[error("unknown fixture site {name:?}: {} is not a directory", dir.display())]
    UnknownSite {
        /// The name of the site.
        name: String,
        /// The directory that was expected.
        dir: PathBuf,
    },
    /// The route table of the site cannot be read or is not valid.
    #[error("invalid route table {}: {message}", path.display())]
    Routes {
        /// The path of the `_routes.toml` file.
        path: PathBuf,
        /// What is wrong with it.
        message: String,
    },
    /// The server cannot bind its port or start its runtime.
    #[error("cannot start the fixture server: {0}")]
    Io(#[from] std::io::Error),
    /// The server thread stopped before it was ready.
    #[error("the fixture server thread stopped before it was ready")]
    NotReady,
    /// The TLS certificate or the TLS configuration cannot be made.
    #[error("cannot make the TLS configuration of the fixture server: {0}")]
    Tls(String),
}

/// The directory of the fixture sites in this repository,
/// `fixture-server/sites/`.
pub fn default_sites_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("sites")
}

/// The settings of a fixture server.
///
/// The defaults suit a test: the sites of this repository, `127.0.0.1`, a
/// free port, and no delay.
#[derive(Debug, Clone)]
pub struct Options {
    /// The directory that contains the site directories.
    pub sites_dir: PathBuf,
    /// The address to bind.
    pub address: IpAddr,
    /// The port to bind. Port 0 gives a free port.
    pub port: u16,
    /// A delay before each response of the site, in addition to the delays
    /// of the route table. It does not apply to the session routes.
    pub delay: Duration,
    /// Serve HTTPS with a new self-signed certificate for `localhost` and
    /// `127.0.0.1`, so a client refuses it by default. Then
    /// [`FixtureServer::url`] starts with `https://`. A connection with a
    /// failed TLS handshake counts in [`FixtureServer::connections`], and it
    /// sends no request.
    pub tls: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            sites_dir: default_sites_dir(),
            address: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 0,
            delay: Duration::ZERO,
            tls: false,
        }
    }
}

/// One request that a fixture server received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedRequest {
    /// The method, for example `GET`.
    pub method: String,
    /// The path, without the query.
    pub path: String,
    /// The query, without the `?`.
    pub query: Option<String>,
    /// The headers, in the order of the request. Names are lower case.
    pub headers: Vec<(String, String)>,
    /// The time when the server received the request. All servers of one
    /// process share the clock, so a test can compare the times of two
    /// servers, for example to see that two crawls overlap.
    pub received: Instant,
    /// The TCP connection that sent the request, with its ID and the
    /// address of the client. It is `None` only when the router runs
    /// without the connect info of [`FixtureServer`], for example in a unit
    /// test of the router.
    pub connection: Option<Connection>,
}

impl RecordedRequest {
    /// The first value of a header. The name is not case-sensitive.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// The request log that a server and its handle share, with the count of
/// the requests that the server handles at the same time.
#[derive(Debug, Clone, Default)]
pub(crate) struct RequestLog {
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    /// The requests that the server handles now.
    open: Arc<AtomicUsize>,
    /// The most requests that the server handled at the same time.
    peak: Arc<AtomicUsize>,
}

impl RequestLog {
    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<RecordedRequest>> {
        self.requests.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn push(&self, request: RecordedRequest) {
        self.lock().push(request);
    }

    /// Counts a request from its arrival until the drop of the guard.
    pub(crate) fn open(&self) -> OpenRequest {
        let open = self.open.fetch_add(1, Ordering::AcqRel) + 1;
        self.peak.fetch_max(open, Ordering::AcqRel);
        OpenRequest(Arc::clone(&self.open))
    }
}

/// A request that the server handles now ([`RequestLog::open`]).
pub(crate) struct OpenRequest(Arc<AtomicUsize>);

impl Drop for OpenRequest {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// A running fixture server for one site.
///
/// The server stops when the handle is dropped.
#[derive(Debug)]
pub struct FixtureServer {
    addr: SocketAddr,
    /// `http`, or `https` with [`Options::tls`].
    scheme: &'static str,
    log: RequestLog,
    accepted: Arc<AtomicUsize>,
    shutdown: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl FixtureServer {
    /// Starts a server for the site `site` of this repository, on a free
    /// port of `127.0.0.1`.
    ///
    /// # Errors
    ///
    /// See [`Error`].
    pub fn start(site: &str) -> Result<Self, Error> {
        Self::start_with(site, Options::default())
    }

    /// Starts a server for the site `site` with the given options.
    ///
    /// The function returns when the port is bound, so a request can follow
    /// at once.
    ///
    /// # Errors
    ///
    /// See [`Error`].
    pub fn start_with(site: &str, options: Options) -> Result<Self, Error> {
        let site_dir = options.sites_dir.join(site);
        if !site_dir.is_dir() {
            return Err(Error::UnknownSite {
                name: site.to_owned(),
                dir: site_dir,
            });
        }
        let routes = routes::Routes::load(&site_dir)?;
        let acceptor = if options.tls {
            Some(tls::acceptor()?)
        } else {
            None
        };
        let scheme = if options.tls { "https" } else { "http" };

        // Bind in this thread, so the port is known and reserved when the
        // function returns.
        let listener = std::net::TcpListener::bind((options.address, options.port))?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;

        let log = RequestLog::default();
        let accepted = Arc::new(AtomicUsize::new(0));
        let state = app::AppState::new(site_dir, routes, options.delay, addr, scheme, log.clone());
        let (shutdown, stop) = oneshot::channel::<()>();
        let (ready, started) = mpsc::channel::<std::io::Result<()>>();

        let thread = std::thread::Builder::new()
            .name(format!("fixture-server-{site}"))
            .spawn({
                let accepted = Arc::clone(&accepted);
                move || serve(listener, acceptor, state, accepted, stop, ready)
            })?;

        match started.recv() {
            Ok(Ok(())) => Ok(Self {
                addr,
                scheme,
                log,
                accepted,
                shutdown: Some(shutdown),
                thread: Some(thread),
            }),
            Ok(Err(error)) => Err(Error::Io(error)),
            Err(_) => Err(Error::NotReady),
        }
    }

    /// The address of the server.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// The base URL of the server, for example `http://127.0.0.1:53124`,
    /// with no trailing slash. With [`Options::tls`], it starts with
    /// `https://`.
    pub fn url(&self) -> String {
        format!("{}://{}", self.scheme, self.addr)
    }

    /// The URL of `path` on this server. `path` starts with `/`.
    pub fn url_for(&self, path: &str) -> String {
        format!("{}://{}{path}", self.scheme, self.addr)
    }

    /// A copy of the requests that the server received, in order.
    pub fn requests(&self) -> Vec<RecordedRequest> {
        self.log.lock().clone()
    }

    /// The paths of the requests that the server received, in order.
    pub fn requested_paths(&self) -> Vec<String> {
        self.log.lock().iter().map(|r| r.path.clone()).collect()
    }

    /// The number of TCP connections that the server accepted since it
    /// started, or since the last [`clear_requests`](Self::clear_requests).
    ///
    /// The count includes the connections that closed with no request. A
    /// client can open such a connection and drop it, and the socket then
    /// stays in `TIME_WAIT` on the machine of the client (b0013).
    pub fn connections(&self) -> usize {
        self.accepted.load(Ordering::Acquire)
    }

    /// The most requests that the server handled at the same time, since it
    /// started, or since the last [`clear_requests`](Self::clear_requests).
    /// A request counts from its arrival until its response starts, so a
    /// test can check a limit of the client, for example a crawl with a
    /// concurrency of 1. Give the server a [`Options::delay`], so that the
    /// requests of a client with no limit overlap.
    pub fn most_in_flight(&self) -> usize {
        self.log.peak.load(Ordering::Acquire)
    }

    /// Removes all requests from the log, and sets the counts of
    /// [`connections`](Self::connections) and
    /// [`most_in_flight`](Self::most_in_flight) to 0.
    pub fn clear_requests(&self) {
        self.log.lock().clear();
        self.accepted.store(0, Ordering::Release);
        self.log.peak.store(0, Ordering::Release);
    }
}

impl Drop for FixtureServer {
    fn drop(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            // The server thread can already be gone; then there is nothing
            // to stop.
            let _ = shutdown.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The body of the server thread: a current-thread runtime that serves until
/// the handle sends the stop signal or is dropped. Dropping the runtime then
/// cancels each open connection, so a slow request cannot hold up a test.
fn serve(
    listener: std::net::TcpListener,
    acceptor: Option<tokio_rustls::TlsAcceptor>,
    state: app::AppState,
    accepted: Arc<AtomicUsize>,
    stop: oneshot::Receiver<()>,
    ready: mpsc::Sender<std::io::Result<()>>,
) {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    runtime.block_on(async move {
        let listener = match tokio::net::TcpListener::from_std(listener) {
            Ok(listener) => listener,
            Err(error) => {
                let _ = ready.send(Err(error));
                return;
            }
        };
        // Count each accepted connection, also one that sends no request.
        let listener = match app::CountingListener::new(listener, accepted, acceptor) {
            Ok(listener) => listener,
            Err(error) => {
                let _ = ready.send(Err(error));
                return;
            }
        };
        let _ = ready.send(Ok(()));
        let app = app::router(state).into_make_service_with_connect_info::<Connection>();
        let server = axum::serve(listener, app).into_future();
        tokio::select! {
            _ = server => {}
            _ = stop => {}
        }
    });
    runtime.shutdown_timeout(Duration::from_millis(100));
}
