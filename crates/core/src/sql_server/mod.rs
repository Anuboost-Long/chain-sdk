//! SQL Server sessions and streamed query execution.
//!
//! Chain's fork of tiberius (crates/tiberius) does the TDS work; this module
//! owns connections, sessions and executions, turns the driver's ordered
//! batch events into the contract's events, and keeps the producer at most
//! `WINDOW` row batches ahead of the page. See
//! agent-docs/capabilities/sql-server/CONTRACT.md.

mod error;
mod value;

pub use error::{ServerDetail, SqlServerError};
pub use value::SqlValue;

use futures_util::{FutureExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tiberius::{AuthMethod, BatchEvent, CancelHandle, Client, Config, EncryptionLevel, SqlBrowser};
use tokio::{
    net::TcpStream,
    sync::{Notify, OwnedMutexGuard, Semaphore},
    task::JoinHandle,
};
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};

type Driver = Client<Compat<TcpStream>>;

const WINDOW: usize = 4;
const BATCH_ROWS: usize = 1000;
const BATCH_BYTES: usize = 1 << 20;
const CANCEL_ACK_TIMEOUT: Duration = Duration::from_secs(5);
const DEFAULT_CONNECT_TIMEOUT_MS: u64 = 15_000;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TlsSettings {
    pub encrypt: Option<bool>,
    pub trust_unverified_certificate: Option<bool>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionSettings {
    pub host: String,
    pub port: Option<u16>,
    pub instance: Option<String>,
    pub database: Option<String>,
    pub user: String,
    pub password: String,
    #[serde(default)]
    pub tls: TlsSettings,
    pub connect_timeout_ms: Option<u64>,
}

// Written by hand so a stray `{:?}` can never print the password.
impl std::fmt::Debug for ConnectionSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectionSettings")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("instance", &self.instance)
            .field("database", &self.database)
            .field("user", &self.user)
            .field("password", &"<HIDDEN>")
            .field("tls", &self.tls)
            .field("connect_timeout_ms", &self.connect_timeout_ms)
            .finish()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionInfo {
    pub server_version: String,
    pub database: String,
    pub encrypted: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryOptions {
    pub max_rows: Option<u64>,
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnInfo {
    pub ordinal: usize,
    pub name: String,
    pub sql_type: &'static str,
    pub nullable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub precision: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<u8>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum QueryEventKind {
    Started,
    #[serde(rename_all = "camelCase")]
    ResultSetStarted { result_set_index: usize, columns: Vec<ColumnInfo> },
    #[serde(rename_all = "camelCase")]
    RowBatch { result_set_index: usize, rows: Vec<Vec<SqlValue>> },
    #[serde(rename_all = "camelCase")]
    ResultSetEnded { result_set_index: usize, row_count: u64, truncated: bool },
    #[serde(rename_all = "camelCase")]
    Message {
        text: String,
        number: u32,
        state: u8,
        severity: u8,
        #[serde(skip_serializing_if = "Option::is_none")]
        procedure: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        line: Option<u32>,
    },
    AffectedRows { count: u64 },
    DatabaseChanged { database: String },
    Error { error: SqlServerError },
    Completed { truncated: bool },
    #[serde(rename_all = "camelCase")]
    Cancelled { session_usable: bool },
    Failed { error: SqlServerError },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryEvent {
    pub execution_id: String,
    pub session_id: String,
    pub sequence: u64,
    #[serde(flatten)]
    pub kind: QueryEventKind,
}

pub type EventSink = Arc<dyn Fn(QueryEvent) + Send + Sync>;

struct Connection {
    /// The webview that opened it; when that page unloads, it goes with it.
    owner: String,
    settings: ConnectionSettings,
    sessions: Vec<String>,
}

struct Session {
    connection_id: String,
    client: Arc<tokio::sync::Mutex<Option<Driver>>>,
    cancel: CancelHandle,
    execution: Mutex<Option<String>>,
}

struct Execution {
    cancel: Arc<Notify>,
    window: Arc<Semaphore>,
    task: JoinHandle<()>,
}

#[derive(Default)]
struct State {
    connections: HashMap<String, Connection>,
    sessions: HashMap<String, Arc<Session>>,
    executions: HashMap<String, Execution>,
}

#[derive(Default, Clone)]
pub struct SqlServer {
    state: Arc<Mutex<State>>,
    next_id: Arc<AtomicU64>,
}

fn encryption(settings: &ConnectionSettings) -> EncryptionLevel {
    if settings.tls.encrypt == Some(false) {
        EncryptionLevel::NotSupported
    } else {
        EncryptionLevel::Required
    }
}

fn validate(settings: &ConnectionSettings) -> Result<(), SqlServerError> {
    if settings.host.trim().is_empty() {
        return Err(SqlServerError::invalid("host is required."));
    }
    if settings.user.is_empty() {
        return Err(SqlServerError::invalid("user is required."));
    }
    if settings.port == Some(0) {
        return Err(SqlServerError::invalid("port must be between 1 and 65535."));
    }
    Ok(())
}

async fn connect(settings: &ConnectionSettings) -> Result<Driver, SqlServerError> {
    validate(settings)?;
    let mut config = Config::new();
    config.host(settings.host.trim());
    match (&settings.instance, settings.port) {
        (Some(instance), _) if !instance.is_empty() => config.instance_name(instance),
        (_, port) => config.port(port.unwrap_or(1433)),
    }
    if let Some(database) = settings.database.as_deref().filter(|d| !d.is_empty()) {
        config.database(database);
    }
    config.authentication(AuthMethod::sql_server(&settings.user, &settings.password));
    config.encryption(encryption(settings));
    if settings.tls.trust_unverified_certificate == Some(true) {
        config.trust_cert();
    }
    config.application_name("Chain");

    let limit = Duration::from_millis(settings.connect_timeout_ms.unwrap_or(DEFAULT_CONNECT_TIMEOUT_MS));
    let attempt = async {
        let tcp = if settings.instance.as_deref().is_some_and(|i| !i.is_empty()) {
            TcpStream::connect_named(&config).await.map_err(|e| SqlServerError::from_driver(&e))?
        } else {
            TcpStream::connect(config.get_addr())
                .await
                .map_err(|e| SqlServerError::from_driver(&tiberius::error::Error::from(e)))?
        };
        tcp.set_nodelay(true).ok();
        Client::connect(config, tcp.compat_write())
            .await
            .map_err(|e| SqlServerError::from_driver(&e))
    };
    let guarded = std::panic::AssertUnwindSafe(attempt).catch_unwind();
    match tokio::time::timeout(limit, guarded).await {
        Err(_) => Err(SqlServerError::connect_timeout()),
        Ok(Err(_)) => Err(SqlServerError::new("NATIVE_FAILURE", "The SQL Server driver failed unexpectedly while connecting.")),
        Ok(Ok(result)) => result,
    }
}

/// Runs a batch to its end and returns the first row of its first result set as text.
async fn first_row_text(client: &mut Driver, sql: &str) -> Result<Vec<String>, SqlServerError> {
    let mut stream = client.batch(sql.to_string()).await.map_err(|e| SqlServerError::from_driver(&e))?;
    let mut first = Vec::new();
    while let Some(event) = stream.next().await {
        match event.map_err(|e| SqlServerError::from_driver(&e))? {
            BatchEvent::Error(error) => return Err(SqlServerError::from_server(&error)),
            BatchEvent::Row(row) if first.is_empty() => {
                first = row.cells().map(|(_, data)| value::to_value(data, "").as_text()).collect();
            }
            _ => {}
        }
    }
    Ok(first)
}

fn info_query() -> &'static str {
    "SELECT CAST(SERVERPROPERTY('ProductVersion') AS nvarchar(128)), DB_NAME()"
}

impl SqlServer {
    fn new_id(&self, prefix: &str) -> String {
        format!("{prefix}-{}", self.next_id.fetch_add(1, Ordering::Relaxed) + 1)
    }

    async fn probe(settings: &ConnectionSettings) -> Result<ConnectionInfo, SqlServerError> {
        let mut client = connect(settings).await?;
        let row = first_row_text(&mut client, info_query()).await?;
        let _ = client.close().await;
        Ok(ConnectionInfo {
            server_version: row.first().cloned().unwrap_or_default(),
            database: row.get(1).cloned().unwrap_or_default(),
            encrypted: encryption(settings) == EncryptionLevel::Required,
        })
    }

    pub async fn test(&self, settings: ConnectionSettings) -> Result<ConnectionInfo, SqlServerError> {
        validate(&settings)?;
        Self::probe(&settings).await
    }

    pub async fn open_connection(
        &self,
        settings: ConnectionSettings,
        owner: &str,
    ) -> Result<(String, ConnectionInfo), SqlServerError> {
        let info = Self::probe(&settings).await?;
        let id = self.new_id("connection");
        self.state
            .lock()
            .expect("sql-server mutex poisoned")
            .connections
            .insert(id.clone(), Connection { owner: owner.to_string(), settings, sessions: Vec::new() });
        Ok((id, info))
    }

    pub async fn close_connection(&self, connection_id: &str) -> Result<(), SqlServerError> {
        let session_ids = {
            let mut state = self.state.lock().expect("sql-server mutex poisoned");
            state.connections.remove(connection_id).map(|c| c.sessions).unwrap_or_default()
        };
        for id in session_ids {
            self.close_session(&id).await?;
        }
        Ok(())
    }

    pub async fn open_session(&self, connection_id: &str) -> Result<(String, String), SqlServerError> {
        let settings = {
            let state = self.state.lock().expect("sql-server mutex poisoned");
            state.connections.get(connection_id).ok_or_else(|| SqlServerError::not_found("connection"))?.settings.clone()
        };
        let mut client = connect(&settings).await?;
        let database = first_row_text(&mut client, info_query()).await?.get(1).cloned().unwrap_or_default();
        let id = self.new_id("session");
        let session = Arc::new(Session {
            connection_id: connection_id.to_string(),
            cancel: client.cancel_handle(),
            client: Arc::new(tokio::sync::Mutex::new(Some(client))),
            execution: Mutex::new(None),
        });
        let mut state = self.state.lock().expect("sql-server mutex poisoned");
        match state.connections.get_mut(connection_id) {
            Some(connection) => connection.sessions.push(id.clone()),
            None => return Err(SqlServerError::not_found("connection")),
        }
        state.sessions.insert(id.clone(), session);
        Ok((id, database))
    }

    pub async fn close_session(&self, session_id: &str) -> Result<(), SqlServerError> {
        let (session, execution) = {
            let mut state = self.state.lock().expect("sql-server mutex poisoned");
            let Some(session) = state.sessions.remove(session_id) else { return Ok(()) };
            if let Some(connection) = state.connections.get_mut(&session.connection_id) {
                connection.sessions.retain(|id| id != session_id);
            }
            let running = session.execution.lock().expect("sql-server mutex poisoned").clone();
            (session, running.and_then(|id| state.executions.remove(&id)))
        };
        if let Some(execution) = execution {
            execution.task.abort();
        }
        // Dropping the client closes the socket; the server rolls back.
        *session.client.lock().await = None;
        Ok(())
    }

    /// A page unloaded: closes every connection (and so session) it opened.
    pub async fn close_owned_by(&self, owner: &str) {
        let ids: Vec<String> = {
            let state = self.state.lock().expect("sql-server mutex poisoned");
            state.connections.iter().filter(|(_, c)| c.owner == owner).map(|(id, _)| id.clone()).collect()
        };
        for id in ids {
            let _ = self.close_connection(&id).await;
        }
    }

    fn session(&self, session_id: &str) -> Result<Arc<Session>, SqlServerError> {
        self.state
            .lock()
            .expect("sql-server mutex poisoned")
            .sessions
            .get(session_id)
            .cloned()
            .ok_or_else(|| SqlServerError::not_found("session"))
    }

    pub async fn change_database(&self, session_id: &str, database: &str) -> Result<String, SqlServerError> {
        let session = self.session(session_id)?;
        let mut guard = session.client.clone().try_lock_owned().map_err(|_| SqlServerError::busy())?;
        let client = guard.as_mut().ok_or_else(SqlServerError::session_lost)?;
        let sql = format!("USE [{}]; SELECT DB_NAME();", database.replace(']', "]]"));
        let row = first_row_text(client, &sql).await?;
        Ok(row.first().cloned().unwrap_or_else(|| database.to_string()))
    }

    pub fn start_query(
        &self,
        session_id: &str,
        execution_id: &str,
        sql: String,
        options: QueryOptions,
        sink: EventSink,
    ) -> Result<(), SqlServerError> {
        let session = self.session(session_id)?;
        let mut state = self.state.lock().expect("sql-server mutex poisoned");
        if state.executions.contains_key(execution_id) {
            return Err(SqlServerError::invalid("executionId is already in use."));
        }
        let guard = session.client.clone().try_lock_owned().map_err(|_| SqlServerError::busy())?;
        if guard.is_none() {
            return Err(SqlServerError::session_lost());
        }
        *session.execution.lock().expect("sql-server mutex poisoned") = Some(execution_id.to_string());

        let cancel = Arc::new(Notify::new());
        let window = Arc::new(Semaphore::new(WINDOW));
        let run = Run {
            execution_id: execution_id.to_string(),
            session_id: session_id.to_string(),
            sequence: 0,
            sink,
            cancel: cancel.clone(),
            window: window.clone(),
            handle: session.cancel.clone(),
            options,
        };
        let owner = self.clone();
        let (finished_execution, finished_session) = (execution_id.to_string(), session_id.to_string());
        let task = tokio::spawn(async move {
            let mut run = run;
            let mut guard = guard;
            let outcome = std::panic::AssertUnwindSafe(run.execute(&mut guard, sql)).catch_unwind().await;
            if outcome.is_err() {
                *guard = None;
                run.emit(QueryEventKind::Failed {
                    error: SqlServerError::new("NATIVE_FAILURE", "The SQL Server driver failed unexpectedly; the session was closed."),
                });
            }
            drop(guard);
            owner.finish(&finished_session, &finished_execution);
        });
        state.executions.insert(execution_id.to_string(), Execution { cancel, window, task });
        Ok(())
    }

    fn finish(&self, session_id: &str, execution_id: &str) {
        let mut state = self.state.lock().expect("sql-server mutex poisoned");
        state.executions.remove(execution_id);
        if let Some(session) = state.sessions.get(session_id) {
            *session.execution.lock().expect("sql-server mutex poisoned") = None;
        }
    }

    /// Stops the request on the server. The terminal event follows on the sink.
    pub fn cancel_query(&self, execution_id: &str) -> Result<(), SqlServerError> {
        let state = self.state.lock().expect("sql-server mutex poisoned");
        let execution = state.executions.get(execution_id).ok_or_else(|| SqlServerError::not_found("execution"))?;
        execution.cancel.notify_one();
        Ok(())
    }

    /// The page handled a row batch: the producer may send one more.
    pub fn acknowledge(&self, execution_id: &str) {
        if let Some(execution) = self.state.lock().expect("sql-server mutex poisoned").executions.get(execution_id) {
            execution.window.add_permits(1);
        }
    }
}

struct Run {
    execution_id: String,
    session_id: String,
    sequence: u64,
    sink: EventSink,
    cancel: Arc<Notify>,
    window: Arc<Semaphore>,
    handle: CancelHandle,
    options: QueryOptions,
}

#[derive(PartialEq)]
enum SessionState {
    Usable,
    Lost,
}

enum Stop {
    None,
    /// The app (or its timeout) asked for it.
    Requested,
    /// `maxRows` was reached.
    RowCap,
}

impl Run {
    fn emit(&mut self, kind: QueryEventKind) {
        self.sequence += 1;
        (self.sink)(QueryEvent {
            execution_id: self.execution_id.clone(),
            session_id: self.session_id.clone(),
            sequence: self.sequence,
            kind,
        });
    }

    async fn execute(&mut self, guard: &mut OwnedMutexGuard<Option<Driver>>, sql: String) {
        self.emit(QueryEventKind::Started);
        let Some(client) = guard.as_mut() else {
            return self.emit(QueryEventKind::Failed { error: SqlServerError::session_lost() });
        };
        if self.drive(client, sql).await == SessionState::Lost {
            **guard = None;
        }
    }

    async fn drive(&mut self, client: &mut Driver, sql: String) -> SessionState {
        let deadline = self.options.timeout_ms.map(|ms| tokio::time::Instant::now() + Duration::from_millis(ms));
        let mut stream = match client.batch(sql).await {
            Ok(stream) => stream,
            Err(error) => {
                self.emit(QueryEventKind::Failed { error: SqlServerError::from_driver(&error) });
                return SessionState::Lost;
            }
        };

        let mut stop = Stop::None;
        let mut cancel_started: Option<tokio::time::Instant> = None;
        let mut pending: Vec<Vec<SqlValue>> = Vec::new();
        let mut pending_bytes = 0usize;
        let mut sql_types: Vec<&'static str> = Vec::new();
        let (mut set_index, mut set_rows) = (0usize, 0u64);
        let mut ended_by_cap = false;
        let max_rows = self.options.max_rows;
        let mut failure: Option<SqlServerError> = None;
        let mut ack_timed_out = false;

        loop {
            let ack_deadline = cancel_started.map(|at| at + CANCEL_ACK_TIMEOUT);
            let event = tokio::select! {
                biased;
                _ = self.cancel.notified(), if matches!(stop, Stop::None) => {
                    stop = Stop::Requested;
                    cancel_started = Some(tokio::time::Instant::now());
                    pending.clear();
                    self.handle.cancel();
                    continue;
                }
                _ = sleep_until(deadline), if matches!(stop, Stop::None) && deadline.is_some() => {
                    stop = Stop::Requested;
                    cancel_started = Some(tokio::time::Instant::now());
                    pending.clear();
                    self.handle.cancel();
                    continue;
                }
                _ = sleep_until(ack_deadline), if ack_deadline.is_some() => {
                    ack_timed_out = true;
                    break;
                }
                event = stream.next() => event,
            };

            let event = match event {
                None => break,
                Some(Ok(event)) => event,
                Some(Err(error)) => {
                    failure = Some(SqlServerError::from_driver(&error));
                    break;
                }
            };

            if !matches!(stop, Stop::None) {
                continue;
            }

            match event {
                BatchEvent::ResultSetStarted { index, descriptions, .. } => {
                    set_index = index;
                    set_rows = 0;
                    sql_types = descriptions.iter().map(|d| d.sql_type).collect();
                    let columns = descriptions
                        .into_iter()
                        .enumerate()
                        .map(|(ordinal, d)| ColumnInfo {
                            ordinal,
                            name: d.name,
                            sql_type: d.sql_type,
                            nullable: d.nullable,
                            precision: d.precision,
                            scale: d.scale,
                        })
                        .collect();
                    self.emit(QueryEventKind::ResultSetStarted { result_set_index: index, columns });
                }
                BatchEvent::Row(row) => {
                    let cells: Vec<SqlValue> = row
                        .cells()
                        .enumerate()
                        .map(|(i, (_, data))| value::to_value(data, sql_types.get(i).copied().unwrap_or("")))
                        .collect();
                    pending_bytes += cells.iter().map(approx_size).sum::<usize>();
                    pending.push(cells);
                    set_rows += 1;
                    let capped = max_rows.is_some_and(|max| set_rows >= max);
                    if (pending.len() >= BATCH_ROWS || pending_bytes >= BATCH_BYTES || capped)
                        && !self.send_batch(set_index, &mut pending, &mut pending_bytes, &mut stop, &mut cancel_started).await
                    {
                        continue;
                    }
                    if capped {
                        ended_by_cap = true;
                        self.emit(QueryEventKind::ResultSetEnded { result_set_index: set_index, row_count: set_rows, truncated: true });
                        stop = Stop::RowCap;
                        cancel_started = Some(tokio::time::Instant::now());
                        self.handle.cancel();
                    }
                }
                BatchEvent::ResultSetEnded { index, row_count } => {
                    if !self.send_batch(index, &mut pending, &mut pending_bytes, &mut stop, &mut cancel_started).await {
                        continue;
                    }
                    self.emit(QueryEventKind::ResultSetEnded { result_set_index: index, row_count, truncated: false });
                }
                BatchEvent::Message(info) => {
                    self.send_batch(set_index, &mut pending, &mut pending_bytes, &mut stop, &mut cancel_started).await;
                    self.emit(QueryEventKind::Message {
                        text: info.message().to_string(),
                        number: info.number(),
                        state: info.state(),
                        severity: info.class(),
                        procedure: Some(info.procedure().to_string()).filter(|p| !p.is_empty()),
                        line: Some(info.line()).filter(|l| *l > 0),
                    });
                }
                BatchEvent::Error(error) => {
                    self.send_batch(set_index, &mut pending, &mut pending_bytes, &mut stop, &mut cancel_started).await;
                    self.emit(QueryEventKind::Error { error: SqlServerError::from_server(&error) });
                }
                BatchEvent::DatabaseChanged(database) => {
                    self.send_batch(set_index, &mut pending, &mut pending_bytes, &mut stop, &mut cancel_started).await;
                    self.emit(QueryEventKind::DatabaseChanged { database });
                }
                BatchEvent::RowsAffected(count) => self.emit(QueryEventKind::AffectedRows { count }),
                BatchEvent::Finished { .. } => {}
            }
        }
        drop(stream);

        if let Some(error) = failure {
            self.emit(QueryEventKind::Failed { error });
            return SessionState::Lost;
        }
        if ack_timed_out {
            self.emit(QueryEventKind::Cancelled { session_usable: false });
            return SessionState::Lost;
        }
        match stop {
            Stop::Requested => self.emit(QueryEventKind::Cancelled { session_usable: true }),
            Stop::RowCap => self.emit(QueryEventKind::Completed { truncated: ended_by_cap }),
            Stop::None => {
                self.flush_remaining(set_index, &mut pending);
                self.emit(QueryEventKind::Completed { truncated: false });
            }
        }
        SessionState::Usable
    }

    /// Sends the pending rows once the page has room for another batch.
    /// Returns false if a cancel arrived while waiting, so the batch is dropped.
    async fn send_batch(
        &mut self,
        result_set_index: usize,
        pending: &mut Vec<Vec<SqlValue>>,
        pending_bytes: &mut usize,
        stop: &mut Stop,
        cancel_started: &mut Option<tokio::time::Instant>,
    ) -> bool {
        if pending.is_empty() {
            return true;
        }
        let (cancel, window) = (self.cancel.clone(), self.window.clone());
        let permit = tokio::select! {
            biased;
            _ = cancel.notified() => None,
            permit = window.acquire() => permit.ok(),
        };
        match permit {
            Some(permit) => {
                permit.forget();
                let rows = std::mem::take(pending);
                *pending_bytes = 0;
                self.emit(QueryEventKind::RowBatch { result_set_index, rows });
                true
            }
            None => {
                *stop = Stop::Requested;
                *cancel_started = Some(tokio::time::Instant::now());
                pending.clear();
                *pending_bytes = 0;
                self.handle.cancel();
                false
            }
        }
    }

    fn flush_remaining(&mut self, result_set_index: usize, pending: &mut Vec<Vec<SqlValue>>) {
        if !pending.is_empty() {
            let rows = std::mem::take(pending);
            self.emit(QueryEventKind::RowBatch { result_set_index, rows });
        }
    }
}

async fn sleep_until(at: Option<tokio::time::Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

fn approx_size(value: &SqlValue) -> usize {
    match value {
        SqlValue::Text(text) => text.len() + 8,
        SqlValue::Tagged { value, .. } => value.len() + 16,
        _ => 8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_password_never_shows_in_debug_output() {
        let settings = ConnectionSettings {
            host: "db".into(),
            port: Some(1433),
            instance: None,
            database: None,
            user: "sa".into(),
            password: "hunter2-do-not-leak".into(),
            tls: TlsSettings::default(),
            connect_timeout_ms: None,
        };
        let shown = format!("{settings:?}");
        assert!(!shown.contains("hunter2-do-not-leak"));
        assert!(shown.contains("<HIDDEN>"));
    }
}
