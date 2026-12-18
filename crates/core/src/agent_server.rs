//! AgentServer capability — see
//! /agent-docs/capabilities/agent-server/CONTRACT.md.
//! A local, `127.0.0.1`-only HTTP listener, made portable by `tiny_http`
//! — a synchronous server with no async-runtime dependency, matching
//! chain-dev-inspector's own plain-thread `TcpListener` approach
//! (dev_inspector.rs) rather than pulling tokio into crates/core's
//! production path (unlike http.rs's async `reqwest` client, which only
//! needs tokio because it runs as a task on Tauri's own existing
//! runtime). There is no per-OS branching here.
//!
//! Native only understands "HTTP request in, HTTP response out" — no
//! JSON-RPC/MCP awareness. `dispatch` is how the Tauri bridge layer
//! plugs in "forward this to the webview and wait for its reply"; this
//! module has no idea a webview exists (see CONTRACT.md's "design
//! fork").

use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

/// Deferred and streaming requests together. A request held past this is
/// refused with a 503 instead of growing one thread per connection.
pub const MAX_HELD: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentServerRequest {
    pub method: String,
    /// The raw request-target from the HTTP request line, including any
    /// query string — this capability does not parse or split query
    /// parameters, that's app-level.
    pub path: String,
    /// Duplicate header names collapse to the last occurrence — matches
    /// the structural contract's `Record<string, string>` shape
    /// (contract.ts), which is already single-valued per key.
    pub headers: HashMap<String, String>,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentServerResponse {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: String,
}

/// What the dispatcher (the Tauri bridge layer, forwarding to the
/// webview and waiting for its reply) produced for one request. Kept
/// distinct from a plain `Result` so the timeout/failure-to-500/504
/// mapping below is real, unit-tested chain_core logic rather than
/// untested Tauri glue — see CONTRACT.md's Errors section for why a
/// handler exception or a timeout must never reject the whole server,
/// only that one caller's response.
pub enum DispatchOutcome {
    Response(AgentServerResponse),
    HandlerFailed(String),
    Timeout,
    /// Keep the connection open: native answers with `on_timeout` after
    /// `timeout` by itself, or with whatever `complete()` is given first.
    Defer(Defer),
    /// Answer with headers now and keep the connection open for `stream_write`.
    Stream(StreamStart),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Defer {
    pub key: String,
    pub timeout: Duration,
    pub on_timeout: AgentServerResponse,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamStart {
    pub id: String,
    pub status: u16,
    pub headers: HashMap<String, String>,
    /// Written on this interval so a client that hung up is noticed even
    /// while the app has nothing to say.
    pub keep_alive: Option<(Duration, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseReason {
    Client,
    App,
    Stopped,
    Reload,
}

impl CloseReason {
    pub fn as_str(self) -> &'static str {
        match self {
            CloseReason::Client => "client",
            CloseReason::App => "app",
            CloseReason::Stopped => "stopped",
            CloseReason::Reload => "reload",
        }
    }
}

enum StreamMessage {
    Chunk(String),
    End(CloseReason),
}

type OnStreamClosed = Arc<dyn Fn(String, CloseReason) + Send + Sync>;

#[derive(Default)]
struct HeldRequests {
    inner: Mutex<HeldInner>,
    next_token: AtomicU64,
}

#[derive(Default)]
struct HeldInner {
    deferred: HashMap<String, (u64, mpsc::Sender<AgentServerResponse>)>,
    streams: HashMap<String, (u64, mpsc::Sender<StreamMessage>)>,
}

impl HeldInner {
    fn refusal_for(&self, key: &str) -> Option<AgentServerResponse> {
        if self.deferred.len() + self.streams.len() >= MAX_HELD {
            return Some(plain(503, format!("agent server is holding {MAX_HELD} requests already")));
        }
        if self.deferred.contains_key(key) || self.streams.contains_key(key) {
            return Some(plain(500, format!("agent server already holds a request named \"{key}\"")));
        }
        None
    }
}

fn plain(status: u16, body: String) -> AgentServerResponse {
    AgentServerResponse { status, headers: HashMap::new(), body }
}

#[derive(Debug)]
pub enum AgentServerError {
    /// `port` was set but outside the valid TCP port range.
    InvalidPort(String),
    /// The requested port (explicit or ephemeral) couldn't be bound
    /// because it's already in use.
    Unavailable(String),
    /// The OS refused the bind for permission reasons (e.g. an explicit
    /// privileged port).
    PermissionDenied(String),
    Other(String),
}

impl AgentServerError {
    pub fn message(&self) -> &str {
        match self {
            AgentServerError::InvalidPort(m)
            | AgentServerError::Unavailable(m)
            | AgentServerError::PermissionDenied(m)
            | AgentServerError::Other(m) => m,
        }
    }
}

/// A running server. `stop()` is the documented, idempotent way to shut
/// it down; dropping the handle without calling it still shuts the
/// listener down the same way (see `Drop`), so a caller that forgets
/// never leaks a live socket.
pub struct ServerHandle {
    port: u16,
    server: Arc<tiny_http::Server>,
    accept_thread: Option<std::thread::JoinHandle<()>>,
    held: Arc<HeldRequests>,
}

impl ServerHandle {
    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn stop(mut self) {
        self.shut_down();
    }

    /// Answers a deferred request. `false`: unknown key, or already answered.
    pub fn complete(&self, key: &str, response: AgentServerResponse) -> bool {
        let mut inner = self.held.inner.lock().expect("agent-server held mutex poisoned");
        match inner.deferred.remove(key) {
            Some((_, tx)) => tx.send(response).is_ok(),
            None => false,
        }
    }

    /// Queues a chunk on an open stream. `false`: unknown or closed stream.
    pub fn stream_write(&self, id: &str, chunk: String) -> bool {
        let inner = self.held.inner.lock().expect("agent-server held mutex poisoned");
        match inner.streams.get(id) {
            Some((_, tx)) => tx.send(StreamMessage::Chunk(chunk)).is_ok(),
            None => false,
        }
    }

    /// Closes an open stream once what is queued has been written.
    pub fn stream_end(&self, id: &str) -> bool {
        let mut inner = self.held.inner.lock().expect("agent-server held mutex poisoned");
        match inner.streams.remove(id) {
            Some((_, tx)) => tx.send(StreamMessage::End(CloseReason::App)).is_ok(),
            None => false,
        }
    }

    /// Ends every held request: deferred ones get a 503 saying why, streams close.
    pub fn release_all(&self, reason: CloseReason) {
        let mut inner = self.held.inner.lock().expect("agent-server held mutex poisoned");
        let why = match reason {
            CloseReason::Reload => "the app reloaded and no longer holds this request",
            _ => "the agent server stopped",
        };
        for (_, (_, tx)) in inner.deferred.drain() {
            let _ = tx.send(plain(503, why.to_string()));
        }
        for (_, (_, tx)) in inner.streams.drain() {
            let _ = tx.send(StreamMessage::End(reason));
        }
    }

    fn shut_down(&mut self) {
        self.server.unblock();
        if let Some(t) = self.accept_thread.take() {
            let _ = t.join();
        }
        self.release_all(CloseReason::Stopped);
    }
}

impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.shut_down();
    }
}

/// Binds a `127.0.0.1`-only listener — an explicit `port` (`0` or `None`
/// requests an OS-assigned ephemeral one, same default
/// `chain-dev-inspector`'s own listener already uses) — and forwards
/// every accepted request to `dispatch`, **serially**: one in-flight
/// request at a time, the next connection isn't accepted until the
/// current one's response has been written (see CONTRACT.md's Non-goals
/// on concurrency). `dispatch` runs on a dedicated background thread,
/// never the calling thread.
pub fn start(
    port: Option<i64>,
    dispatch: impl Fn(AgentServerRequest) -> DispatchOutcome + Send + Sync + 'static,
) -> Result<ServerHandle, AgentServerError> {
    start_with_stream_events(port, dispatch, |_, _| {})
}

/// Like `start`, and calls `on_stream_closed(id, reason)` whenever a stream
/// the dispatcher opened ends, from whichever side ended it.
pub fn start_with_stream_events(
    port: Option<i64>,
    dispatch: impl Fn(AgentServerRequest) -> DispatchOutcome + Send + Sync + 'static,
    on_stream_closed: impl Fn(String, CloseReason) + Send + Sync + 'static,
) -> Result<ServerHandle, AgentServerError> {
    let requested: u16 = match port {
        None => 0,
        Some(p) if p == 0 => 0,
        Some(p) if (1..=65535).contains(&p) => p as u16,
        Some(p) => return Err(AgentServerError::InvalidPort(format!("port out of range: {p}"))),
    };

    let addr = format!("127.0.0.1:{requested}");
    let server = tiny_http::Server::http(&addr).map_err(classify_bind_error)?;
    let server = Arc::new(server);
    let bound_port = match server.server_addr() {
        tiny_http::ListenAddr::IP(addr) => addr.port(),
        #[allow(unreachable_patterns)]
        _ => return Err(AgentServerError::Other("server bound to a non-IP address".to_string())),
    };

    let held = Arc::new(HeldRequests::default());
    let on_stream_closed: OnStreamClosed = Arc::new(on_stream_closed);
    let accept_server = Arc::clone(&server);
    let accept_held = Arc::clone(&held);
    let accept_thread = std::thread::spawn(move || {
        for mut request in accept_server.incoming_requests() {
            let agent_request = to_agent_request(&mut request);
            let response = match dispatch(agent_request) {
                DispatchOutcome::Response(r) => r,
                DispatchOutcome::HandlerFailed(message) => plain(500, message),
                DispatchOutcome::Timeout => plain(504, "agent-server handler timed out".to_string()),
                DispatchOutcome::Defer(defer) => {
                    hold_deferred(&accept_held, request, defer);
                    continue;
                }
                DispatchOutcome::Stream(start) => {
                    hold_stream(&accept_held, request, start, Arc::clone(&on_stream_closed));
                    continue;
                }
            };
            let _ = respond(request, response);
        }
    });

    Ok(ServerHandle { port: bound_port, server, accept_thread: Some(accept_thread), held })
}

fn hold_deferred(held: &Arc<HeldRequests>, request: tiny_http::Request, defer: Defer) {
    let (tx, rx) = mpsc::channel();
    let token = held.next_token.fetch_add(1, Ordering::Relaxed);
    {
        let mut inner = held.inner.lock().expect("agent-server held mutex poisoned");
        if let Some(refusal) = inner.refusal_for(&defer.key) {
            drop(inner);
            let _ = respond(request, refusal);
            return;
        }
        inner.deferred.insert(defer.key.clone(), (token, tx));
    }

    let held = Arc::clone(held);
    std::thread::spawn(move || {
        let response = match rx.recv_timeout(defer.timeout) {
            Ok(answer) => answer,
            Err(_) => {
                let mut inner = held.inner.lock().expect("agent-server held mutex poisoned");
                let still_ours = matches!(inner.deferred.get(&defer.key), Some((t, _)) if *t == token);
                if still_ours {
                    inner.deferred.remove(&defer.key);
                    defer.on_timeout
                } else {
                    // Answered while we were timing out; the answer is already queued.
                    rx.try_recv().unwrap_or(defer.on_timeout)
                }
            }
        };
        let _ = respond(request, response);
    });
}

fn hold_stream(
    held: &Arc<HeldRequests>,
    request: tiny_http::Request,
    start: StreamStart,
    on_closed: OnStreamClosed,
) {
    let (tx, rx) = mpsc::channel();
    let token = held.next_token.fetch_add(1, Ordering::Relaxed);
    {
        let mut inner = held.inner.lock().expect("agent-server held mutex poisoned");
        if let Some(refusal) = inner.refusal_for(&start.id) {
            drop(inner);
            let _ = respond(request, refusal);
            return;
        }
        inner.streams.insert(start.id.clone(), (token, tx));
    }

    let held = Arc::clone(held);
    std::thread::spawn(move || {
        // `upgrade` is tiny_http's only way to keep writing to the socket
        // and flush each write; a normal response buffers its chunked body.
        let mut head = tiny_http::Response::empty(start.status);
        for (name, value) in &start.headers {
            if let Ok(header) = tiny_http::Header::from_bytes(name.as_bytes(), value.as_bytes()) {
                head.add_header(header);
            }
        }
        let mut connection = request.upgrade("chain-stream", head);

        let reason = loop {
            let message = match &start.keep_alive {
                Some((every, _)) => match rx.recv_timeout(*every) {
                    Ok(message) => message,
                    Err(mpsc::RecvTimeoutError::Timeout) => StreamMessage::Chunk(
                        start.keep_alive.as_ref().map(|(_, chunk)| chunk.clone()).unwrap_or_default(),
                    ),
                    Err(mpsc::RecvTimeoutError::Disconnected) => break CloseReason::Stopped,
                },
                None => match rx.recv() {
                    Ok(message) => message,
                    Err(_) => break CloseReason::Stopped,
                },
            };
            match message {
                StreamMessage::Chunk(chunk) => {
                    let written = connection.write_all(chunk.as_bytes()).and_then(|_| connection.flush());
                    if written.is_err() {
                        break CloseReason::Client;
                    }
                }
                StreamMessage::End(reason) => break reason,
            }
        };

        {
            let mut inner = held.inner.lock().expect("agent-server held mutex poisoned");
            if matches!(inner.streams.get(&start.id), Some((t, _)) if *t == token) {
                inner.streams.remove(&start.id);
            }
        }
        drop(connection);
        on_closed(start.id, reason);
    });
}

fn classify_bind_error(e: Box<dyn std::error::Error + Send + Sync>) -> AgentServerError {
    if let Some(io_err) = e.downcast_ref::<std::io::Error>() {
        return match io_err.kind() {
            std::io::ErrorKind::AddrInUse => AgentServerError::Unavailable(io_err.to_string()),
            std::io::ErrorKind::PermissionDenied => {
                AgentServerError::PermissionDenied(io_err.to_string())
            }
            _ => AgentServerError::Other(io_err.to_string()),
        };
    }
    AgentServerError::Other(e.to_string())
}

fn to_agent_request(request: &mut tiny_http::Request) -> AgentServerRequest {
    let method = request.method().as_str().to_string();
    let path = request.url().to_string();
    let headers = request
        .headers()
        .iter()
        .map(|h| (h.field.as_str().as_str().to_string(), h.value.as_str().to_string()))
        .collect();

    let mut bytes = Vec::new();
    let _ = request.as_reader().read_to_end(&mut bytes);
    let body = String::from_utf8_lossy(&bytes).into_owned();

    AgentServerRequest { method, path, headers, body }
}

fn respond(request: tiny_http::Request, response: AgentServerResponse) -> std::io::Result<()> {
    let mut http_response =
        tiny_http::Response::from_string(response.body).with_status_code(response.status);
    for (name, value) in &response.headers {
        if let Ok(header) = tiny_http::Header::from_bytes(name.as_bytes(), value.as_bytes()) {
            http_response.add_header(header);
        }
    }
    request.respond(http_response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;

    /// Sends a raw HTTP/1.1 request over a fresh loopback connection and
    /// reads the full response back as text — exercises the real
    /// tiny_http parse/respond path, not just `dispatch`'s inputs.
    /// `Connection: close` makes the server close the socket once it's
    /// responded, so reading to EOF gives us the whole response cleanly.
    fn send_request(port: u16, method: &str, path: &str, body: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes()).unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    }

    fn status_line_of(response: &str) -> &str {
        response.lines().next().unwrap()
    }

    fn body_of(response: &str) -> &str {
        response.split("\r\n\r\n").nth(1).unwrap_or("")
    }

    #[test]
    fn round_trips_a_request_to_the_dispatcher_and_back() {
        let handle = start(None, |req| {
            assert_eq!(req.method, "POST");
            assert_eq!(req.path, "/mcp");
            assert_eq!(req.body, "hello from the client");
            DispatchOutcome::Response(AgentServerResponse {
                status: 200,
                headers: HashMap::new(),
                body: "hello from the handler".to_string(),
            })
        })
        .unwrap();

        assert_ne!(handle.port(), 0, "an ephemeral bind should resolve to a real port");

        let response = send_request(handle.port(), "POST", "/mcp", "hello from the client");
        assert_eq!(status_line_of(&response), "HTTP/1.1 200 OK");
        assert_eq!(body_of(&response), "hello from the handler");

        handle.stop();
    }

    #[test]
    fn a_handler_failure_becomes_a_500_not_a_dropped_connection() {
        let handle = start(None, |_req| DispatchOutcome::HandlerFailed("boom".to_string())).unwrap();

        let response = send_request(handle.port(), "GET", "/", "");
        assert_eq!(status_line_of(&response), "HTTP/1.1 500 Internal Server Error");
        assert_eq!(body_of(&response), "boom");

        handle.stop();
    }

    #[test]
    fn a_handler_timeout_becomes_a_504_not_a_hang() {
        let handle = start(None, |_req| DispatchOutcome::Timeout).unwrap();

        let response = send_request(handle.port(), "GET", "/", "");
        assert_eq!(status_line_of(&response), "HTTP/1.1 504 Gateway Timeout");

        handle.stop();
    }

    #[test]
    fn rejects_a_port_already_in_use() {
        let first = start(None, |_req| {
            DispatchOutcome::Response(AgentServerResponse {
                status: 200,
                headers: HashMap::new(),
                body: String::new(),
            })
        })
        .unwrap();

        let second = start(Some(first.port() as i64), |_req| {
            DispatchOutcome::Response(AgentServerResponse {
                status: 200,
                headers: HashMap::new(),
                body: String::new(),
            })
        });
        match second {
            Err(AgentServerError::Unavailable(_)) => {}
            Err(other) => panic!("expected Unavailable, got {}", other.message()),
            Ok(_) => panic!("expected the second bind to the same port to fail"),
        }

        first.stop();
    }

    #[test]
    fn rejects_an_out_of_range_port() {
        match start(Some(-1), |_req| unreachable!()) {
            Err(AgentServerError::InvalidPort(_)) => {}
            other => panic!("expected InvalidPort, got {:?}", other.map(|h| h.port())),
        }

        match start(Some(70000), |_req| unreachable!()) {
            Err(AgentServerError::InvalidPort(_)) => {}
            other => panic!("expected InvalidPort, got {:?}", other.map(|h| h.port())),
        }
    }

    fn ok(body: &str) -> AgentServerResponse {
        plain(200, body.to_string())
    }

    fn defer_on_path(timeout_ms: u64) -> impl Fn(AgentServerRequest) -> DispatchOutcome + Send + Sync {
        move |req| {
            if let Some(key) = req.path.strip_prefix("/hold/") {
                DispatchOutcome::Defer(Defer {
                    key: key.to_string(),
                    timeout: Duration::from_millis(timeout_ms),
                    on_timeout: ok("pending"),
                })
            } else {
                DispatchOutcome::Response(ok("served"))
            }
        }
    }

    fn open_request(port: u16, path: &str) -> TcpStream {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let request = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).unwrap();
        stream
    }

    fn read_all(mut stream: TcpStream) -> String {
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    }

    fn wait_until(what: &str, condition: impl Fn() -> bool) {
        for _ in 0..200 {
            if condition() {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("timed out waiting for {what}");
    }

    #[test]
    fn a_deferred_request_is_answered_by_complete() {
        let handle = start(None, defer_on_path(10_000)).unwrap();
        let held = open_request(handle.port(), "/hold/plan");
        wait_until("the request to be held", || handle.complete("nope", ok("x")) == false);

        let waiter = std::thread::spawn(move || read_all(held));
        wait_until("complete to find the key", || handle.complete("plan", ok("approved")));
        let response = waiter.join().unwrap();
        assert_eq!(status_line_of(&response), "HTTP/1.1 200 OK");
        assert_eq!(body_of(&response), "approved");
        assert!(!handle.complete("plan", ok("again")), "an answered key is gone");
        handle.stop();
    }

    #[test]
    fn a_deferred_request_times_out_with_its_own_response() {
        let handle = start(None, defer_on_path(150)).unwrap();
        let started = std::time::Instant::now();
        let response = read_all(open_request(handle.port(), "/hold/question"));
        assert_eq!(body_of(&response), "pending");
        assert!(started.elapsed() >= Duration::from_millis(150));
        assert!(!handle.complete("question", ok("late")));
        handle.stop();
    }

    #[test]
    fn another_request_is_served_while_one_is_held() {
        let handle = start(None, defer_on_path(10_000)).unwrap();
        let held = open_request(handle.port(), "/hold/plan");
        let waiter = std::thread::spawn(move || read_all(held));
        std::thread::sleep(Duration::from_millis(100));

        let response = send_request(handle.port(), "GET", "/other", "");
        assert_eq!(body_of(&response), "served");

        assert!(handle.complete("plan", ok("done")));
        waiter.join().unwrap();
        handle.stop();
    }

    #[test]
    fn stop_ends_held_requests_with_a_503() {
        let handle = start(None, defer_on_path(10_000)).unwrap();
        let held = open_request(handle.port(), "/hold/plan");
        let waiter = std::thread::spawn(move || read_all(held));
        std::thread::sleep(Duration::from_millis(100));

        handle.stop();
        let response = waiter.join().unwrap();
        assert_eq!(status_line_of(&response), "HTTP/1.1 503 Service Unavailable");
        assert!(body_of(&response).contains("stopped"));
    }

    #[test]
    fn release_all_for_a_reload_says_so() {
        let handle = start(None, defer_on_path(10_000)).unwrap();
        let held = open_request(handle.port(), "/hold/plan");
        let waiter = std::thread::spawn(move || read_all(held));
        std::thread::sleep(Duration::from_millis(100));

        handle.release_all(CloseReason::Reload);
        let response = waiter.join().unwrap();
        assert_eq!(status_line_of(&response), "HTTP/1.1 503 Service Unavailable");
        assert!(body_of(&response).contains("reloaded"));
        handle.stop();
    }

    #[test]
    fn the_thirty_third_held_request_and_a_repeated_key_are_refused() {
        let handle = start(None, defer_on_path(10_000)).unwrap();
        let mut held = Vec::new();
        for n in 0..MAX_HELD {
            held.push(open_request(handle.port(), &format!("/hold/k{n}")));
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(100));

        let over = read_all(open_request(handle.port(), "/hold/one-too-many"));
        assert_eq!(status_line_of(&over), "HTTP/1.1 503 Service Unavailable");

        assert!(handle.complete("k0", ok("freed")));
        wait_until("a slot to free up", || {
            let repeat = read_all(open_request(handle.port(), "/hold/k1"));
            status_line_of(&repeat) == "HTTP/1.1 500 Internal Server Error"
        });
        handle.release_all(CloseReason::Stopped);
        handle.stop();
    }

    fn stream_on_path(
        keep_alive: Option<(Duration, String)>,
    ) -> impl Fn(AgentServerRequest) -> DispatchOutcome + Send + Sync {
        move |req| {
            DispatchOutcome::Stream(StreamStart {
                id: req.path.trim_start_matches('/').to_string(),
                status: 200,
                headers: HashMap::from([("Content-Type".to_string(), "text/event-stream".to_string())]),
                keep_alive: keep_alive.clone(),
            })
        }
    }

    fn read_until(stream: &mut TcpStream, needle: &str) -> String {
        let mut seen = String::new();
        let mut buffer = [0u8; 256];
        while !seen.contains(needle) {
            let n = stream.read(&mut buffer).unwrap();
            assert_ne!(n, 0, "stream closed before {needle:?} arrived; got {seen:?}");
            seen.push_str(&String::from_utf8_lossy(&buffer[..n]));
        }
        seen
    }

    #[test]
    fn a_stream_delivers_each_small_chunk_at_once_and_ends_when_told() {
        let closed = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&closed);
        let handle = start_with_stream_events(None, stream_on_path(None), move |id, reason| {
            seen.lock().unwrap().push((id, reason));
        })
        .unwrap();

        let mut client = open_request(handle.port(), "/events");
        let head = read_until(&mut client, "\r\n\r\n");
        assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");
        assert!(head.contains("text/event-stream"));

        wait_until("the stream to open", || handle.stream_write("events", "data: one\n\n".to_string()));
        let first = read_until(&mut client, "data: one");
        assert!(first.contains("data: one"));

        assert!(handle.stream_write("events", "data: two\n\n".to_string()));
        read_until(&mut client, "data: two");

        assert!(handle.stream_end("events"));
        let mut rest = String::new();
        client.read_to_string(&mut rest).unwrap();
        wait_until("the close to be reported", || !closed.lock().unwrap().is_empty());
        assert_eq!(closed.lock().unwrap()[0], ("events".to_string(), CloseReason::App));
        assert!(!handle.stream_write("events", "late".to_string()));
        assert!(!handle.stream_end("events"));
        handle.stop();
    }

    #[test]
    fn a_client_that_hangs_up_is_noticed_through_the_keep_alive() {
        let closed = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&closed);
        let keep_alive = Some((Duration::from_millis(50), ": ping\n\n".to_string()));
        let handle = start_with_stream_events(None, stream_on_path(keep_alive), move |id, reason| {
            seen.lock().unwrap().push((id, reason));
        })
        .unwrap();

        let mut client = open_request(handle.port(), "/events");
        read_until(&mut client, ": ping");
        drop(client);

        wait_until("the hang-up to be noticed", || !closed.lock().unwrap().is_empty());
        assert_eq!(closed.lock().unwrap()[0], ("events".to_string(), CloseReason::Client));
        assert!(!handle.stream_write("events", "late".to_string()));
        handle.stop();
    }

    #[test]
    fn stop_closes_open_streams() {
        let closed = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&closed);
        let handle = start_with_stream_events(None, stream_on_path(None), move |id, reason| {
            seen.lock().unwrap().push((id, reason));
        })
        .unwrap();
        let mut client = open_request(handle.port(), "/events");
        read_until(&mut client, "\r\n\r\n");

        handle.stop();
        let mut rest = String::new();
        client.read_to_string(&mut rest).unwrap();
        wait_until("the close to be reported", || !closed.lock().unwrap().is_empty());
        assert_eq!(closed.lock().unwrap()[0].1, CloseReason::Stopped);
    }
}
