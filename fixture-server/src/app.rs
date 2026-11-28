//! The axum application: the request log, Basic Auth, the session routes,
//! and the site handler.
//!
//! The session routes and the cookie helpers come from the driller fixture
//! server (`example/server/src/main.rs`, commit edbb680).

use std::collections::HashMap;
use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::connect_info::Connected;
use axum::extract::{ConnectInfo, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use tokio::net::TcpStream;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::server::TlsStream;
use tokio_util::either::Either;

use crate::files;
use crate::routes::Routes;
use crate::{RecordedRequest, RequestLog};

/// The user name that `GET /login` accepts.
pub const SESSION_USER: &str = "example";
/// The password that `GET /login` accepts.
pub const SESSION_PASSWORD: &str = "3x4mpl3";

/// The shared state of one fixture server.
#[derive(Clone)]
pub(crate) struct AppState {
    site_dir: Arc<PathBuf>,
    routes: Arc<Routes>,
    /// The delay before each response of the site handler.
    delay: Duration,
    /// The address of the server, for `{{origin}}` when a request has no
    /// `Host` header.
    addr: SocketAddr,
    log: RequestLog,
    /// Session counters, keyed by the opaque `sid` cookie value.
    sessions: Arc<Mutex<HashMap<String, i64>>>,
    /// The source of unique session ids.
    seq: Arc<AtomicU64>,
}

impl AppState {
    pub(crate) fn new(
        site_dir: PathBuf,
        routes: Routes,
        delay: Duration,
        addr: SocketAddr,
        log: RequestLog,
    ) -> Self {
        Self {
            site_dir: Arc::new(site_dir),
            routes: Arc::new(routes),
            delay,
            addr,
            log,
            sessions: Arc::new(Mutex::new(HashMap::new())),
            seq: Arc::new(AtomicU64::new(0)),
        }
    }
}

/// Builds the router of a fixture server.
///
/// The request log is the outer layer, so it also records each request that
/// Basic Auth refuses.
pub(crate) fn router(state: AppState) -> Router {
    Router::new()
        .route("/login", get(login))
        .route("/counter", get(counter))
        .fallback(site)
        .layer(middleware::from_fn_with_state(state.clone(), basic_auth))
        .layer(middleware::from_fn_with_state(state.clone(), record))
        .with_state(state)
}

/// The TCP connection of a request: an ID, and the address of the client.
///
/// axum creates one value for each accepted connection. The ID counts all
/// connections of the process. So two connections never have the same ID,
/// also when the OS gives a client port to a second connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Connection {
    /// The ID of the connection.
    pub id: u64,
    /// The address of the client.
    pub peer: SocketAddr,
}

impl Connected<axum::serve::IncomingStream<'_, CountingListener>> for Connection {
    fn connect_info(stream: axum::serve::IncomingStream<'_, CountingListener>) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        Self {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            peer: *stream.remote_addr(),
        }
    }
}

/// A TCP listener that counts the connections that it accepts, also the
/// connections that close with no request. With a TLS acceptor, it serves
/// HTTPS (see `Options::tls`).
pub(crate) struct CountingListener {
    inner: tokio::net::TcpListener,
    accepted: Arc<std::sync::atomic::AtomicUsize>,
    tls: Option<TlsAcceptor>,
}

/// The longest time that the TLS handshake of one connection can take. The
/// listener does the handshakes one by one, so a client that sends nothing
/// must not stop the server.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

impl CountingListener {
    /// Wraps `inner`, and adds 1 to `accepted` for each connection. With
    /// `tls`, each connection starts with a TLS handshake.
    pub(crate) fn new(
        inner: tokio::net::TcpListener,
        accepted: Arc<std::sync::atomic::AtomicUsize>,
        tls: Option<TlsAcceptor>,
    ) -> Self {
        Self {
            inner,
            accepted,
            tls,
        }
    }
}

impl axum::serve::Listener for CountingListener {
    type Io = Either<TcpStream, TlsStream<TcpStream>>;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            // The accept of axum retries after an error, so each result is
            // a connection.
            let (stream, addr) = axum::serve::Listener::accept(&mut self.inner).await;
            self.accepted.fetch_add(1, Ordering::AcqRel);
            let Some(tls) = &self.tls else {
                return (Either::Left(stream), addr);
            };
            // A client that refuses the certificate closes the connection
            // in the handshake. Then the listener waits for the next one.
            if let Ok(Ok(stream)) =
                tokio::time::timeout(HANDSHAKE_TIMEOUT, tls.accept(stream)).await
            {
                return (Either::Right(stream), addr);
            }
        }
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        self.inner.local_addr()
    }
}

/// Records each request in the log of the server.
async fn record(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let headers = request
        .headers()
        .iter()
        .map(|(name, value)| {
            (
                name.as_str().to_owned(),
                String::from_utf8_lossy(value.as_bytes()).into_owned(),
            )
        })
        .collect();
    state.log.push(RecordedRequest {
        method: request.method().as_str().to_owned(),
        path: request.uri().path().to_owned(),
        query: request.uri().query().map(str::to_owned),
        headers,
        received: Instant::now(),
        connection: request
            .extensions()
            .get::<ConnectInfo<Connection>>()
            .map(|info| info.0),
    });
    next.run(request).await
}

/// Refuses each request without the credentials of the route table, when
/// the site uses Basic Auth.
async fn basic_auth(State(state): State<AppState>, request: Request, next: Next) -> Response {
    if let Some(expected) = state.routes.basic_auth() {
        let authorized = request
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value == expected);
        if !authorized {
            return (
                StatusCode::UNAUTHORIZED,
                [(header::WWW_AUTHENTICATE, "Basic realm=\"fixture\"")],
                "Unauthorized",
            )
                .into_response();
        }
    }
    next.run(request).await
}

/// Serves the site: the rules of the route table, then the static files.
async fn site(State(state): State<AppState>, headers: HeaderMap, uri: Uri) -> Response {
    let path = uri.path();
    let origin = origin(&headers, state.addr);

    if let Some((code, to)) = state.routes.redirect(path) {
        let location = to.replace(files::ORIGIN_PLACEHOLDER, &origin);
        return match HeaderValue::from_str(&location) {
            Ok(value) => (*code, [(header::LOCATION, value)]).into_response(),
            Err(_) => {
                (StatusCode::INTERNAL_SERVER_ERROR, "invalid redirect target").into_response()
            }
        };
    }
    if let Some(code) = state.routes.status(path) {
        return html(
            code,
            format!("<!doctype html><title>{code}</title><h1>{code}</h1>\n"),
        );
    }

    let delay = state.delay + state.routes.delay(path);
    if !delay.is_zero() {
        tokio::time::sleep(delay).await;
    }

    let Some(file) = files::resolve(&state.site_dir, path) else {
        return not_found();
    };
    let Ok(mut bytes) = tokio::fs::read(&file).await else {
        return not_found();
    };
    if files::has_placeholders(&file) {
        bytes = files::replace_origin(bytes, &origin);
    }
    let content_type = files::content_type(&file);

    match state.routes.truncate(path) {
        Some(after) if after < bytes.len() => truncated(content_type, bytes, after),
        _ => ([(header::CONTENT_TYPE, content_type)], bytes).into_response(),
    }
}

/// How long a truncated response waits between its first bytes and the
/// failure of its body.
const TRUNCATE_PAUSE: Duration = Duration::from_millis(50);

/// A response that announces the full length, sends `after` bytes, and then
/// fails the body. The server closes the connection, and the client receives
/// an incomplete body.
///
/// The body waits for [`TRUNCATE_PAUSE`] before it fails. hyper buffers the
/// first chunk, and a body that fails at once closes the connection before
/// the headers go out. With the pause, the client receives the status, the
/// headers, and the first bytes, as from a server that stops in the middle
/// of a body.
fn truncated(content_type: &'static str, bytes: Vec<u8>, after: usize) -> Response {
    let total = bytes.len();
    let first = Bytes::from(bytes).slice(..after);
    let (sender, receiver) = tokio::sync::mpsc::channel::<Result<Bytes, io::Error>>(2);
    tokio::spawn(async move {
        if sender.send(Ok(first)).await.is_ok() {
            tokio::time::sleep(TRUNCATE_PAUSE).await;
            let error = io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "truncated by the route table",
            );
            let _ = sender.send(Err(error)).await;
        }
    });
    let body = Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(receiver));
    let mut response = Response::new(body);
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(total));
    response
}

/// The origin of the request, from its `Host` header, for `{{origin}}`.
fn origin(headers: &HeaderMap, addr: SocketAddr) -> String {
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .map_or_else(|| addr.to_string(), str::to_owned);
    format!("http://{host}")
}

fn html(code: StatusCode, body: String) -> Response {
    (
        code,
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        body,
    )
        .into_response()
}

fn not_found() -> Response {
    html(
        StatusCode::NOT_FOUND,
        "<!doctype html><title>404</title><h1>Not found</h1>\n".to_owned(),
    )
}

// --- Session routes, from the driller fixture server -------------------------

/// `GET /login?user=example&password=3x4mpl3` starts a session and sets the
/// `sid` cookie. Other credentials give 403.
async fn login(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let valid = query.get("user").map(String::as_str) == Some(SESSION_USER)
        && query.get("password").map(String::as_str) == Some(SESSION_PASSWORD);
    if !valid {
        return (StatusCode::FORBIDDEN, "Forbidden").into_response();
    }
    let sid = format!("s{}", state.seq.fetch_add(1, Ordering::Relaxed));
    state
        .sessions
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(sid.clone(), 1);
    with_session_cookie(&sid, "Welcome!".into_response())
}

/// `GET /counter` increments and returns the counter of the session, as
/// `{"counter":N}`. Without a valid `sid` cookie, it gives 403.
async fn counter(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(sid) = cookie_sid(&headers) {
        let mut sessions = state
            .sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(value) = sessions.get_mut(&sid) {
            *value += 1;
            let body = format!("{{\"counter\":{value}}}");
            return ([(header::CONTENT_TYPE, "application/json")], body).into_response();
        }
    }
    (StatusCode::FORBIDDEN, "Forbidden").into_response()
}

/// Adds `Set-Cookie: sid=...; Path=/` to a response.
fn with_session_cookie(sid: &str, mut response: Response) -> Response {
    if let Ok(value) = HeaderValue::from_str(&format!("sid={sid}; Path=/")) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
}

/// The `sid` value of the `Cookie` header, exactly as the client sent it.
fn cookie_sid(headers: &HeaderMap) -> Option<String> {
    let cookies = headers.get(header::COOKIE)?.to_str().ok()?;
    cookies
        .split(';')
        .map(str::trim)
        .find_map(|pair| pair.strip_prefix("sid=").map(str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_origin_comes_from_the_host_header() {
        let addr: SocketAddr = "127.0.0.1:9000".parse().expect("valid address");
        let mut headers = HeaderMap::new();
        assert_eq!(origin(&headers, addr), "http://127.0.0.1:9000");
        headers.insert(
            header::HOST,
            HeaderValue::from_static("staging.new.example"),
        );
        assert_eq!(origin(&headers, addr), "http://staging.new.example");
    }

    #[test]
    fn reads_the_session_cookie() {
        let mut headers = HeaderMap::new();
        assert_eq!(cookie_sid(&headers), None);
        headers.insert(header::COOKIE, HeaderValue::from_static("a=1; sid=s7; b=2"));
        assert_eq!(cookie_sid(&headers), Some("s7".to_owned()));
    }
}
