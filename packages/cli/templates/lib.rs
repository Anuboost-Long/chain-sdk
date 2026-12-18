use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use tauri::{Emitter, Manager};

mod attention;
mod browser;
mod browser_view;
mod dev_inspector;
mod documents;
mod folders;
mod pdf;
mod shortcuts;
mod terminal;
mod updates;
mod window;

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

// Bridges the platform capability contract (capabilities/platform in
// chain-sdk) to the Chain SDK. Keep this thin — all the real logic
// lives in chain_core.
#[tauri::command]
fn get_platform_info() -> Result<chain_core::platform::PlatformInfo, String> {
    chain_core::platform::get_platform_info(tauri::VERSION)
        .map_err(|_| "UNSUPPORTED".to_string())
}

// Bridges the storage capability contract (capabilities/storage in
// chain-sdk). The database is opened lazily, on first use, into a single
// file in this app's per-user data directory — see CONTRACT.md.
struct StorageState(Mutex<Option<chain_core::storage::Database>>);

fn with_storage<T>(
    app: &tauri::AppHandle,
    state: &tauri::State<StorageState>,
    f: impl FnOnce(&chain_core::storage::Database) -> Result<T, chain_core::storage::StorageError>,
) -> Result<T, String> {
    let mut guard = state.0.lock().expect("storage mutex poisoned");
    if guard.is_none() {
        let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
        let db = chain_core::storage::Database::open(&dir.join("app.db")).map_err(|e| e.0)?;
        *guard = Some(db);
    }
    f(guard.as_ref().expect("just initialized above")).map_err(|e| e.0)
}

#[tauri::command]
fn storage_migrate(
    app: tauri::AppHandle,
    state: tauri::State<StorageState>,
    migrations: Vec<chain_core::storage::Migration>,
) -> Result<(), String> {
    with_storage(&app, &state, |db| db.migrate(&migrations))
}

// `transaction` is the id from storage_begin, for a call made inside
// `desktop.storage.transaction()`; absent otherwise.
#[tauri::command]
fn storage_query(
    app: tauri::AppHandle,
    state: tauri::State<StorageState>,
    transaction: Option<u64>,
    sql: String,
    params: Vec<serde_json::Value>,
) -> Result<Vec<serde_json::Value>, String> {
    with_storage(&app, &state, |db| db.query(transaction, &sql, &params))
}

#[tauri::command]
fn storage_execute(
    app: tauri::AppHandle,
    state: tauri::State<StorageState>,
    transaction: Option<u64>,
    sql: String,
    params: Vec<serde_json::Value>,
) -> Result<chain_core::storage::ExecuteResult, String> {
    with_storage(&app, &state, |db| db.execute(transaction, &sql, &params))
}

#[tauri::command]
fn storage_begin(app: tauri::AppHandle, state: tauri::State<StorageState>) -> Result<u64, String> {
    with_storage(&app, &state, |db| db.begin())
}

#[tauri::command]
fn storage_commit(app: tauri::AppHandle, state: tauri::State<StorageState>, transaction: u64) -> Result<(), String> {
    with_storage(&app, &state, |db| db.commit(transaction))
}

#[tauri::command]
fn storage_rollback(app: tauri::AppHandle, state: tauri::State<StorageState>, transaction: u64) -> Result<(), String> {
    with_storage(&app, &state, |db| db.rollback(transaction))
}

// A reloaded or navigated page can't finish what the previous one started.
// The browser capability's webviews are other sites, and the pdf
// capability's are documents being rendered, not the app.
fn release_abandoned_work(webview: &tauri::Webview, payload: &tauri::webview::PageLoadPayload<'_>) {
    let label = webview.label();
    if label.starts_with(chain_core::browser::LABEL_PREFIX) || label.starts_with(chain_core::pdf::LABEL_PREFIX) {
        return;
    }
    rollback_abandoned_transaction(webview, payload);
    if payload.event() == tauri::webview::PageLoadEvent::Started {
        #[cfg(feature = "audio-recorder")]
        chain_core::audio_recorder::cancel();
        webview.state::<SaveStreamsState>().0.abandon_window(label);
        folders::release_page(webview);
        browser_view::release_page(webview);
        release_agent_server_page(webview);
        #[cfg(feature = "sql-server")]
        release_sql_server_page(webview);
    }
}

// A page that reloads mid-transaction can never commit or roll it back.
fn rollback_abandoned_transaction(webview: &tauri::Webview, payload: &tauri::webview::PageLoadPayload<'_>) {
    if payload.event() != tauri::webview::PageLoadEvent::Started {
        return;
    }
    let state = webview.state::<StorageState>();
    let guard = state.0.lock().expect("storage mutex poisoned");
    if let Some(db) = guard.as_ref() {
        if let Err(e) = db.rollback_abandoned() {
            eprintln!("[chain] couldn't roll back an abandoned storage transaction: {}", e.0);
        }
    }
}

// Bridges the sql-server capability contract (capabilities/sql-server in
// chain-sdk). chain_core::sql_server owns connections, sessions and the
// streamed executions; this layer only forwards commands and turns the
// events it produces into `chain://sql-server-event`. Ids for executions come
// from JS so its listener can be registered before the request starts, as
// with process_runner_run. See agent-docs/capabilities/sql-server/CONTRACT.md.
#[cfg(feature = "sql-server")]
#[derive(Default)]
struct SqlServerState(chain_core::sql_server::SqlServer);

// The error crosses the boundary as JSON: code, reason, message, server.
#[cfg(feature = "sql-server")]
fn to_sql_server_command_error(e: chain_core::sql_server::SqlServerError) -> String {
    serde_json::to_string(&e).unwrap_or_else(|_| e.message)
}

#[cfg(feature = "sql-server")]
#[tauri::command]
async fn sql_server_test(
    state: tauri::State<'_, SqlServerState>,
    settings: chain_core::sql_server::ConnectionSettings,
) -> Result<serde_json::Value, String> {
    match state.0.test(settings).await {
        Ok(info) => Ok(serde_json::json!({ "ok": true, "info": info })),
        Err(e) if e.code == "INVALID_ARGUMENT" => Err(to_sql_server_command_error(e)),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e })),
    }
}

#[cfg(feature = "sql-server")]
#[tauri::command]
async fn sql_server_open_connection(
    webview: tauri::Webview,
    state: tauri::State<'_, SqlServerState>,
    settings: chain_core::sql_server::ConnectionSettings,
) -> Result<serde_json::Value, String> {
    let (connection_id, info) = state.0.open_connection(settings, webview.label()).await.map_err(to_sql_server_command_error)?;
    Ok(serde_json::json!({ "connectionId": connection_id, "info": info }))
}

#[cfg(feature = "sql-server")]
#[tauri::command]
async fn sql_server_close_connection(state: tauri::State<'_, SqlServerState>, connection_id: String) -> Result<(), String> {
    state.0.close_connection(&connection_id).await.map_err(to_sql_server_command_error)
}

#[cfg(feature = "sql-server")]
#[tauri::command]
async fn sql_server_open_session(state: tauri::State<'_, SqlServerState>, connection_id: String) -> Result<serde_json::Value, String> {
    let (session_id, database) = state.0.open_session(&connection_id).await.map_err(to_sql_server_command_error)?;
    Ok(serde_json::json!({ "sessionId": session_id, "database": database }))
}

#[cfg(feature = "sql-server")]
#[tauri::command]
async fn sql_server_close_session(state: tauri::State<'_, SqlServerState>, session_id: String) -> Result<(), String> {
    state.0.close_session(&session_id).await.map_err(to_sql_server_command_error)
}

#[cfg(feature = "sql-server")]
#[tauri::command]
async fn sql_server_change_database(
    state: tauri::State<'_, SqlServerState>,
    session_id: String,
    database: String,
) -> Result<serde_json::Value, String> {
    let database = state.0.change_database(&session_id, &database).await.map_err(to_sql_server_command_error)?;
    Ok(serde_json::json!({ "database": database }))
}

#[cfg(feature = "sql-server")]
#[tauri::command]
async fn sql_server_start_query(
    app: tauri::AppHandle,
    state: tauri::State<'_, SqlServerState>,
    session_id: String,
    execution_id: String,
    sql: String,
    options: Option<chain_core::sql_server::QueryOptions>,
) -> Result<(), String> {
    let sink = std::sync::Arc::new(move |event: chain_core::sql_server::QueryEvent| {
        let _ = app.emit("chain://sql-server-event", event);
    });
    state
        .0
        .start_query(&session_id, &execution_id, sql, options.unwrap_or_default(), sink)
        .map_err(to_sql_server_command_error)
}

#[cfg(feature = "sql-server")]
#[tauri::command]
async fn sql_server_cancel_query(state: tauri::State<'_, SqlServerState>, execution_id: String) -> Result<(), String> {
    state.0.cancel_query(&execution_id).map_err(to_sql_server_command_error)
}

#[cfg(feature = "sql-server")]
#[tauri::command]
async fn sql_server_acknowledge(state: tauri::State<'_, SqlServerState>, execution_id: String) -> Result<(), String> {
    state.0.acknowledge(&execution_id);
    Ok(())
}

// A reloaded page can never close the sessions it opened, so they go with it.
#[cfg(feature = "sql-server")]
fn release_sql_server_page(webview: &tauri::Webview) {
    let server = webview.state::<SqlServerState>().0.clone();
    let label = webview.label().to_string();
    tauri::async_runtime::spawn(async move { server.close_owned_by(&label).await });
}

// Bridges the credentials capability contract (capabilities/credentials in
// chain-sdk). The secret only ever travels as a command argument or as the
// result of `credentials_get` to the calling window: never in an event, a log
// line or an error. See agent-docs/capabilities/credentials/CONTRACT.md.
struct CredentialsState(chain_core::credentials::Credentials);

fn to_credentials_command_error(e: chain_core::credentials::CredentialsError) -> String {
    use chain_core::credentials::CredentialsError::*;
    match e {
        Unsupported(m) => format!("UNSUPPORTED: {m}"),
        InvalidArgument(m) => format!("INVALID_ARGUMENT: {m}"),
        PermissionDenied(m) => format!("PERMISSION_DENIED: {m}"),
        Unavailable(m) => format!("UNAVAILABLE: {m}"),
        TimedOut(m) => format!("TIMEOUT: {m}"),
        Other(m) => m,
    }
}

// The store can block on a prompt, so every call stays off the main thread.
#[tauri::command]
async fn credentials_available(state: tauri::State<'_, CredentialsState>) -> Result<bool, String> {
    let credentials = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || credentials.available()).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn credentials_set(state: tauri::State<'_, CredentialsState>, key: String, secret: String) -> Result<(), String> {
    let credentials = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || credentials.set(&key, &secret))
        .await
        .map_err(|e| e.to_string())?
        .map_err(to_credentials_command_error)
}

#[tauri::command]
async fn credentials_get(state: tauri::State<'_, CredentialsState>, key: String) -> Result<Option<String>, String> {
    let credentials = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || credentials.get(&key))
        .await
        .map_err(|e| e.to_string())?
        .map_err(to_credentials_command_error)
}

#[tauri::command]
async fn credentials_remove(state: tauri::State<'_, CredentialsState>, key: String) -> Result<(), String> {
    let credentials = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || credentials.remove(&key))
        .await
        .map_err(|e| e.to_string())?
        .map_err(to_credentials_command_error)
}

// Bridges the files capability contract (capabilities/files in
// chain-sdk). The managed directory is opened lazily, on first use, as a
// `files/` sibling of storage's `app.db` in this app's per-user data
// directory — see CONTRACT.md.
struct FilesState(Mutex<Option<chain_core::files::Files>>);

fn with_files<T>(
    app: &tauri::AppHandle,
    state: &tauri::State<FilesState>,
    f: impl FnOnce(&chain_core::files::Files) -> Result<T, chain_core::files::FilesError>,
) -> Result<T, String> {
    let mut guard = state.0.lock().expect("files mutex poisoned");
    if guard.is_none() {
        let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
        let files = chain_core::files::Files::open(&dir.join("files")).map_err(to_files_command_error)?;
        *guard = Some(files);
    }
    f(guard.as_ref().expect("just initialized above")).map_err(to_files_command_error)
}

// The SDK checks for this exact "NOT_FOUND: " prefix to map onto
// ChainErrorCode::NOT_FOUND — see packages/sdk/src/files.ts.
fn to_files_command_error(e: chain_core::files::FilesError) -> String {
    match e {
        chain_core::files::FilesError::NotFound(m) => format!("NOT_FOUND: {m}"),
        chain_core::files::FilesError::Other(m) => m,
    }
}

#[tauri::command]
fn files_write(
    app: tauri::AppHandle,
    state: tauri::State<FilesState>,
    bytes: Vec<u8>,
    extension: Option<String>,
) -> Result<String, String> {
    with_files(&app, &state, |files| files.write(&bytes, extension.as_deref()))
}

#[tauri::command]
fn files_read(
    app: tauri::AppHandle,
    state: tauri::State<FilesState>,
    reference: String,
) -> Result<Vec<u8>, String> {
    with_files(&app, &state, |files| files.read(&reference))
}

// Internal — not part of the public SDK contract. Resolves `reference`
// to an absolute path so the SDK's `url()` can feed it to Tauri's own
// `convertFileSrc`; the app itself never sees a real filesystem path.
#[tauri::command]
fn files_resolve_path(
    app: tauri::AppHandle,
    state: tauri::State<FilesState>,
    reference: String,
) -> Result<String, String> {
    with_files(&app, &state, |files| {
        files.resolve(&reference).map(|p| p.to_string_lossy().to_string())
    })
}

#[tauri::command]
fn files_delete(
    app: tauri::AppHandle,
    state: tauri::State<FilesState>,
    reference: String,
) -> Result<(), String> {
    with_files(&app, &state, |files| files.delete(&reference))
}

fn to_open_command_error(e: chain_core::files::OpenError) -> String {
    use chain_core::files::OpenError::*;
    match e {
        NotFound(m) => format!("NOT_FOUND: {m}"),
        Unsupported(m) => format!("UNSUPPORTED: {m}"),
        Unavailable(m) => format!("UNAVAILABLE: {m}"),
        Other(m) => m,
    }
}

// Sync, so Tauri runs them on the main thread, where NSWorkspace and
// ShellExecute belong.
#[tauri::command]
fn files_open(app: tauri::AppHandle, state: tauri::State<FilesState>, reference: String) -> Result<(), String> {
    with_files(&app, &state, |files| Ok(files.open_in_app(&reference)))?.map_err(to_open_command_error)
}

#[tauri::command]
fn files_reveal(app: tauri::AppHandle, state: tauri::State<FilesState>, reference: String) -> Result<(), String> {
    with_files(&app, &state, |files| Ok(files.reveal(&reference)))?.map_err(to_open_command_error)
}

fn to_pick_command_error(e: chain_core::files::PickError) -> String {
    use chain_core::files::PickError::*;
    match e {
        InvalidArgument(m) => format!("INVALID_ARGUMENT: {m}"),
        Unavailable(m) => format!("UNAVAILABLE: {m}"),
        Other(m) => m,
    }
}

// Always shows the save panel (a sheet on macOS); native writes the bytes
// where the user chose. Returns the chosen file name, or null on cancel —
// never a path. See CONTRACT.md's save() section.
#[tauri::command]
async fn files_save(
    window: tauri::Window,
    bytes: Vec<u8>,
    suggested_name: Option<String>,
    extensions: Option<Vec<String>>,
) -> Result<Option<String>, String> {
    let options = chain_core::files::SaveOptions {
        suggested_name,
        extensions: extensions.unwrap_or_default(),
    };
    chain_core::files::save(&window, &bytes, &options).await.map_err(to_pick_command_error)
}

#[derive(Default)]
struct SaveStreamsState(chain_core::files::SaveStreams);

#[derive(serde::Serialize)]
struct SaveStreamStart {
    id: String,
    name: String,
}

// Shows the save panel once; the file then arrives through
// files_save_stream_write. See CONTRACT.md's saveStream() section.
#[tauri::command]
async fn files_save_stream_open(
    window: tauri::Window,
    state: tauri::State<'_, SaveStreamsState>,
    suggested_name: Option<String>,
    extensions: Option<Vec<String>>,
) -> Result<Option<SaveStreamStart>, String> {
    let options = chain_core::files::SaveOptions {
        suggested_name,
        extensions: extensions.unwrap_or_default(),
    };
    let started = state.0.begin(&window, window.label(), &options).await.map_err(to_pick_command_error)?;
    Ok(started.map(|s| SaveStreamStart { id: s.id, name: s.name }))
}

// The chunk is the raw request body (a JSON number array would turn
// 512 KB into ~2 MB of text); the stream id travels in a header.
#[tauri::command]
async fn files_save_stream_write(
    state: tauri::State<'_, SaveStreamsState>,
    request: tauri::ipc::Request<'_>,
) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(chunk) = request.body() else {
        return Err("INVALID_ARGUMENT: files_save_stream_write takes the chunk as raw bytes".to_string());
    };
    let id = request
        .headers()
        .get("chain-save-stream")
        .and_then(|value| value.to_str().ok())
        .ok_or("INVALID_ARGUMENT: missing the chain-save-stream header")?;
    state.0.write(id, chunk).map_err(to_pick_command_error)
}

#[tauri::command]
async fn files_save_stream_finish(state: tauri::State<'_, SaveStreamsState>, id: String) -> Result<String, String> {
    state.0.finish(&id).map_err(to_pick_command_error)
}

#[tauri::command]
fn files_save_stream_abandon(state: tauri::State<SaveStreamsState>, id: String) {
    state.0.abandon(&id);
}

#[derive(serde::Serialize)]
struct PickedFileHeader {
    name: String,
    size: usize,
}

// Async so the picker (a sheet on macOS, attached to the calling window)
// never blocks the UI thread while it's open. Returns raw bytes rather
// than JSON: a u32 little-endian header length, a JSON header
// `[{ name, size }]`, then every file's bytes back to back — JSON number
// arrays would turn a 20 MB PDF into ~70 MB of text. The SDK's
// `files.pick()` decodes it (packages/sdk/src/files.ts).
#[tauri::command]
async fn files_pick(
    window: tauri::Window,
    multiple: Option<bool>,
    extensions: Option<Vec<String>>,
) -> Result<tauri::ipc::Response, String> {
    let options = chain_core::files::PickOptions {
        multiple: multiple.unwrap_or(false),
        extensions: extensions.unwrap_or_default(),
    };
    let picked = chain_core::files::pick(&window, &options).await.map_err(to_pick_command_error)?;

    let header: Vec<PickedFileHeader> = picked
        .iter()
        .map(|file| PickedFileHeader { name: file.name.clone(), size: file.bytes.len() })
        .collect();
    let header = serde_json::to_vec(&header).map_err(|e| e.to_string())?;
    let total: usize = picked.iter().map(|file| file.bytes.len()).sum();
    let mut body = Vec::with_capacity(4 + header.len() + total);
    body.extend_from_slice(&(header.len() as u32).to_le_bytes());
    body.extend_from_slice(&header);
    for file in &picked {
        body.extend_from_slice(&file.bytes);
    }
    Ok(tauri::ipc::Response::new(body))
}

// Bridges the share capability contract (capabilities/share in
// chain-sdk). The files are copied, under the names the recipient sees,
// into a folder of their own in the cache, so the app may delete its own
// as soon as show() resolves; the folder goes on cancel, else a day later
// (a service like Copy holds only its URL). See
// agent-docs/capabilities/share/CONTRACT.md.
#[cfg(feature = "share")]
fn to_share_command_error(e: chain_core::share::ShareError) -> String {
    use chain_core::share::ShareError::*;
    match e {
        InvalidArgument(m) => format!("INVALID_ARGUMENT: {m}"),
        NotFound(m) => format!("NOT_FOUND: {m}"),
        Unavailable(m) => format!("UNAVAILABLE: {m}"),
        Unsupported(m) => format!("UNSUPPORTED: {m}"),
        Other(m) => m,
    }
}

#[cfg(feature = "share")]
#[tauri::command]
fn share_availability() -> chain_core::share::Availability {
    chain_core::share::availability()
}

#[cfg(feature = "share")]
#[tauri::command]
async fn share_show(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    files_state: tauri::State<'_, FilesState>,
    files: serde_json::Value,
    options: Option<serde_json::Value>,
) -> Result<chain_core::share::ShareResult, String> {
    use chain_core::share;
    let shared = share::parse_files(files).map_err(to_share_command_error)?;
    let options = share::ShareOptions::parse(options).map_err(to_share_command_error)?;
    let root = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("chain-share");
    share::sweep(&root);
    let (folder, copies) =
        with_files(&app, &files_state, |files| Ok(share::stage(files, &root, &shared)))?.map_err(to_share_command_error)?;

    let (tx, rx) = mpsc::channel();
    let done: share::ShowDone = Box::new(move |result| {
        let _ = tx.send(result);
    });
    webview
        .with_webview(move |page| {
            #[cfg(target_os = "macos")]
            share::show(page.inner(), &folder, &copies, &options, done);
            #[cfg(not(target_os = "macos"))]
            {
                let _ = page;
                share::show(std::ptr::null_mut(), &folder, &copies, &options, done);
            }
        })
        .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || rx.recv())
        .await
        .map_err(|e| e.to_string())?
        .map_err(|_| "the share menu closed without an answer".to_string())?
        .map_err(to_share_command_error)
}

// Bridges the http capability contract (capabilities/http in
// chain-sdk). Stateless — no data-directory involvement, unlike storage/
// files — each call is an independent request. Async, unlike the sync
// storage_*/files_* commands above: reqwest's async client just runs as
// a task on Tauri's own existing runtime, where reqwest::blocking would
// panic trying to start a nested runtime from within one — see
// agent-docs/capabilities/http/AGENTS.md.
// Any method, headers, params and body — the SDK has already serialized
// params and encoded the body (packages/sdk/src/http.ts).
#[tauri::command]
async fn http_request(request: chain_core::http::HttpRequest) -> Result<chain_core::http::HttpResponse, String> {
    chain_core::http::request(request).await.map_err(to_http_command_error)
}

// responseType "bytes": one raw buffer (head JSON, then the body — see
// chain_core::http::request_bytes), never a JSON number array.
#[tauri::command]
async fn http_request_bytes(request: chain_core::http::HttpRequest) -> Result<tauri::ipc::Response, String> {
    chain_core::http::request_bytes(request).await.map(tauri::ipc::Response::new).map_err(to_http_command_error)
}

fn to_http_command_error(e: chain_core::http::HttpError) -> String {
    match e {
        chain_core::http::HttpError::InvalidUrl(m) => format!("INVALID_ARGUMENT: {m}"),
        chain_core::http::HttpError::Unavailable(m) => format!("UNAVAILABLE: {m}"),
        chain_core::http::HttpError::TooLarge(m) => format!("TOO_LARGE: {m}"),
        chain_core::http::HttpError::Other(m) => m,
    }
}

// Bridges the agent-server capability contract (capabilities/agent-server
// in chain-sdk). chain_core::agent_server owns the actual socket/HTTP
// parsing and knows nothing about Tauri; this is the "native listens, JS
// handles, native replies" plumbing that turns its `dispatch` callback
// into an event to the webview and a blocking wait for
// `__chain_agent_server_respond` to call back — the exact same shape
// dev_inspector.rs's `run_eval` already proves works in this app shell,
// generalized beyond raw `eval` and shipped unconditionally (not gated
// behind a Cargo feature) since this is a real capability, not a
// dev-only bridge. See agent-docs/capabilities/agent-server/CONTRACT.md.
#[derive(Default)]
struct AgentServerState {
    handle: Mutex<Option<chain_core::agent_server::ServerHandle>>,
    // Arc'd separately from `handle` so the dispatch closure (which
    // outlives the `agent_server_start` command call that created it) can
    // hold its own clone without needing the whole state to be `Clone`.
    pending: Arc<Mutex<Option<(u64, mpsc::Sender<AgentServerReply>)>>>,
    next_id: Arc<Mutex<u64>>,
    // The webview that called start(): the page whose handler holds the keys.
    owner: Mutex<Option<String>>,
}

struct AgentServerReply {
    ok: bool,
    status: Option<u16>,
    headers: Option<HashMap<String, String>>,
    body: Option<String>,
    error: Option<String>,
    defer: Option<AgentServerDeferArg>,
    stream: Option<AgentServerStreamArg>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentServerResponseArg {
    status: u16,
    headers: Option<HashMap<String, String>>,
    body: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentServerDeferArg {
    key: String,
    timeout_ms: u64,
    on_timeout: AgentServerResponseArg,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentServerKeepAliveArg {
    every_ms: u64,
    chunk: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentServerStreamArg {
    id: String,
    status: Option<u16>,
    headers: Option<HashMap<String, String>>,
    keep_alive: Option<AgentServerKeepAliveArg>,
}

const AGENT_SERVER_MIN_KEEP_ALIVE_MS: u64 = 100;

fn agent_server_held_outcome(reply: AgentServerReply) -> chain_core::agent_server::DispatchOutcome {
    use chain_core::agent_server::{AgentServerResponse, Defer, DispatchOutcome, StreamStart};
    if let Some(defer) = reply.defer {
        if defer.key.is_empty() {
            return DispatchOutcome::HandlerFailed("defer.key must not be empty".to_string());
        }
        return DispatchOutcome::Defer(Defer {
            key: defer.key,
            timeout: Duration::from_millis(defer.timeout_ms),
            on_timeout: AgentServerResponse {
                status: defer.on_timeout.status,
                headers: defer.on_timeout.headers.unwrap_or_default(),
                body: defer.on_timeout.body,
            },
        });
    }
    let Some(stream) = reply.stream else {
        return DispatchOutcome::HandlerFailed("agent-server handler returned nothing to send".to_string());
    };
    if stream.id.is_empty() {
        return DispatchOutcome::HandlerFailed("stream.id must not be empty".to_string());
    }
    if matches!(&stream.keep_alive, Some(k) if k.every_ms < AGENT_SERVER_MIN_KEEP_ALIVE_MS) {
        return DispatchOutcome::HandlerFailed(format!(
            "stream.keepAlive.everyMs must be at least {AGENT_SERVER_MIN_KEEP_ALIVE_MS}"
        ));
    }
    DispatchOutcome::Stream(StreamStart {
        id: stream.id,
        status: stream.status.unwrap_or(200),
        headers: stream.headers.unwrap_or_default(),
        keep_alive: stream.keep_alive.map(|k| (Duration::from_millis(k.every_ms), k.chunk)),
    })
}

#[derive(Clone, serde::Serialize)]
struct AgentServerStreamClosedPayload {
    id: String,
    reason: &'static str,
}

#[cfg(test)]
mod agent_server_held_tests {
    use super::*;
    use chain_core::agent_server::DispatchOutcome;

    // The field names packages/sdk/src/agent-server.ts sends to
    // `__chain_agent_server_respond`.
    fn reply_from(json: &str) -> AgentServerReply {
        #[derive(serde::Deserialize)]
        struct Sent {
            defer: Option<AgentServerDeferArg>,
            stream: Option<AgentServerStreamArg>,
        }
        let sent: Sent = serde_json::from_str(json).expect("the SDK's JSON deserializes");
        AgentServerReply {
            ok: true,
            status: None,
            headers: None,
            body: None,
            error: None,
            defer: sent.defer,
            stream: sent.stream,
        }
    }

    #[test]
    fn a_deferred_reply_keeps_its_timeout_and_fixed_answer() {
        let reply = reply_from(
            r#"{"defer":{"key":"plan","timeoutMs":20000,"onTimeout":{"status":200,"headers":{"x":"y"},"body":"pending"}}}"#,
        );
        match agent_server_held_outcome(reply) {
            DispatchOutcome::Defer(defer) => {
                assert_eq!(defer.key, "plan");
                assert_eq!(defer.timeout, Duration::from_secs(20));
                assert_eq!(defer.on_timeout.status, 200);
                assert_eq!(defer.on_timeout.body, "pending");
                assert_eq!(defer.on_timeout.headers.get("x").map(String::as_str), Some("y"));
            }
            _ => panic!("expected a deferred outcome"),
        }
    }

    #[test]
    fn a_stream_reply_keeps_its_id_headers_and_keep_alive() {
        let reply = reply_from(
            r#"{"stream":{"id":"events","headers":{"content-type":"text/event-stream"},"keepAlive":{"everyMs":15000,"chunk":": ping\n\n"}}}"#,
        );
        match agent_server_held_outcome(reply) {
            DispatchOutcome::Stream(stream) => {
                assert_eq!(stream.id, "events");
                assert_eq!(stream.status, 200);
                assert_eq!(stream.keep_alive, Some((Duration::from_secs(15), ": ping\n\n".to_string())));
                assert!(stream.headers.contains_key("content-type"));
            }
            _ => panic!("expected a stream outcome"),
        }
    }

    #[test]
    fn empty_ids_and_too_fast_keep_alives_are_refused() {
        for json in [
            r#"{"defer":{"key":"","timeoutMs":1,"onTimeout":{"status":200,"body":""}}}"#,
            r#"{"stream":{"id":""}}"#,
            r#"{"stream":{"id":"a","keepAlive":{"everyMs":10,"chunk":"x"}}}"#,
        ] {
            assert!(matches!(agent_server_held_outcome(reply_from(json)), DispatchOutcome::HandlerFailed(_)), "{json}");
        }
    }
}

// A safety default (see CONTRACT.md's Errors on the 504 timeout path),
// not a contract parameter — bounds how long one slow/broken handler
// call can hold up the caller waiting on it. Longer than
// dev_inspector.rs's 10s since a real tool call (e.g. searching/writing
// app data) is expected to take longer than a debug `eval`.
const AGENT_SERVER_HANDLER_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentServerRequestPayload {
    id: u64,
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: String,
}

fn to_agent_server_command_error(e: chain_core::agent_server::AgentServerError) -> String {
    use chain_core::agent_server::AgentServerError::*;
    match e {
        InvalidPort(m) => format!("INVALID_ARGUMENT: {m}"),
        Unavailable(m) => format!("UNAVAILABLE: {m}"),
        PermissionDenied(m) => format!("PERMISSION_DENIED: {m}"),
        Other(m) => m,
    }
}

#[tauri::command]
fn agent_server_start(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    state: tauri::State<AgentServerState>,
    port: Option<i64>,
) -> Result<u16, String> {
    let mut handle_guard = state.handle.lock().expect("agent-server mutex poisoned");
    if handle_guard.is_some() {
        return Err("UNAVAILABLE: agent server is already running".to_string());
    }

    let pending = Arc::clone(&state.pending);
    let next_id = Arc::clone(&state.next_id);
    let closed_app = app.clone();
    let app = app.clone();

    let dispatch = move |request: chain_core::agent_server::AgentServerRequest| {
        let id = {
            let mut guard = next_id.lock().expect("agent-server id mutex poisoned");
            *guard += 1;
            *guard
        };
        let (tx, rx) = mpsc::channel();
        *pending.lock().expect("agent-server pending mutex poisoned") = Some((id, tx));

        let payload = AgentServerRequestPayload {
            id,
            method: request.method,
            path: request.path,
            headers: request.headers,
            body: request.body,
        };
        if app.emit("chain://agent-server-request", payload).is_err() {
            *pending.lock().expect("agent-server pending mutex poisoned") = None;
            return chain_core::agent_server::DispatchOutcome::HandlerFailed(
                "failed to reach the app's registered handler".to_string(),
            );
        }

        match rx.recv_timeout(AGENT_SERVER_HANDLER_TIMEOUT) {
            Ok(reply) if reply.ok && (reply.defer.is_some() || reply.stream.is_some()) => {
                agent_server_held_outcome(reply)
            }
            Ok(reply) if reply.ok => {
                chain_core::agent_server::DispatchOutcome::Response(chain_core::agent_server::AgentServerResponse {
                    status: reply.status.unwrap_or(200),
                    headers: reply.headers.unwrap_or_default(),
                    body: reply.body.unwrap_or_default(),
                })
            }
            Ok(reply) => chain_core::agent_server::DispatchOutcome::HandlerFailed(
                reply.error.unwrap_or_else(|| "agent-server handler failed".to_string()),
            ),
            Err(_) => {
                // Clear the slot so a late reply that arrives after we've
                // already given up isn't mistaken for the *next*
                // request's answer.
                *pending.lock().expect("agent-server pending mutex poisoned") = None;
                chain_core::agent_server::DispatchOutcome::Timeout
            }
        }
    };

    let on_stream_closed = move |id: String, reason: chain_core::agent_server::CloseReason| {
        let _ = closed_app.emit(
            "chain://agent-server-stream-closed",
            AgentServerStreamClosedPayload { id, reason: reason.as_str() },
        );
    };
    let handle = chain_core::agent_server::start_with_stream_events(port, dispatch, on_stream_closed)
        .map_err(to_agent_server_command_error)?;
    let bound_port = handle.port();
    *handle_guard = Some(handle);
    *state.owner.lock().expect("agent-server owner mutex poisoned") = Some(webview.label().to_string());
    Ok(bound_port)
}

// Held requests belong to the page that registered the handler; a reload
// loses the keys, so they end with a 503 instead of waiting for nothing.
fn release_agent_server_page(webview: &tauri::Webview) {
    let state = webview.state::<AgentServerState>();
    let owns = state.owner.lock().expect("agent-server owner mutex poisoned").as_deref() == Some(webview.label());
    if !owns {
        return;
    }
    let guard = state.handle.lock().expect("agent-server mutex poisoned");
    if let Some(handle) = guard.as_ref() {
        handle.release_all(chain_core::agent_server::CloseReason::Reload);
    }
}

#[tauri::command]
fn agent_server_complete(
    state: tauri::State<AgentServerState>,
    key: String,
    status: u16,
    headers: Option<HashMap<String, String>>,
    body: String,
) -> bool {
    let guard = state.handle.lock().expect("agent-server mutex poisoned");
    guard.as_ref().is_some_and(|handle| {
        handle.complete(
            &key,
            chain_core::agent_server::AgentServerResponse { status, headers: headers.unwrap_or_default(), body },
        )
    })
}

#[tauri::command]
fn agent_server_stream_write(state: tauri::State<AgentServerState>, id: String, chunk: String) -> bool {
    let guard = state.handle.lock().expect("agent-server mutex poisoned");
    guard.as_ref().is_some_and(|handle| handle.stream_write(&id, chunk))
}

#[tauri::command]
fn agent_server_stream_end(state: tauri::State<AgentServerState>, id: String) -> bool {
    let guard = state.handle.lock().expect("agent-server mutex poisoned");
    guard.as_ref().is_some_and(|handle| handle.stream_end(&id))
}

#[tauri::command]
fn agent_server_stop(state: tauri::State<AgentServerState>) -> Result<(), String> {
    // Idempotent — stopping an already-stopped (or never-started) server
    // is a no-op success, same reasoning files_delete's idempotency uses.
    if let Some(handle) = state.handle.lock().expect("agent-server mutex poisoned").take() {
        handle.stop();
    }
    Ok(())
}

// Callback target for the JS handler the app registered via
// desktop.agentServer.start() — see packages/sdk/src/agent-server.ts.
#[tauri::command]
fn __chain_agent_server_respond(
    state: tauri::State<AgentServerState>,
    id: u64,
    ok: bool,
    status: Option<u16>,
    headers: Option<HashMap<String, String>>,
    body: Option<String>,
    error: Option<String>,
    defer: Option<AgentServerDeferArg>,
    stream: Option<AgentServerStreamArg>,
) {
    let mut guard = state.pending.lock().expect("agent-server pending mutex poisoned");
    match guard.take() {
        Some((pending_id, tx)) if pending_id == id => {
            let _ = tx.send(AgentServerReply { ok, status, headers, body, error, defer, stream });
        }
        // Stale reply for a request we already gave up waiting on (or a
        // mismatched id) — put the actually-pending one back untouched.
        other => *guard = other,
    }
}

// Bridges the process-runner capability contract (capabilities/process-runner
// in chain-sdk). chain_core::process_runner owns the actual spawn/pipe-
// reading and knows nothing about Tauri. Unlike agent-server, this
// direction needs no blocking wait for a JS reply — output/exit are
// purely outbound events the webview listens for; the inbound calls are
// `process_runner_kill` and stdin writes. See
// agent-docs/capabilities/process-runner/CONTRACT.md.
#[derive(Default)]
struct ProcessRunnerState {
    // Arc'd so the on_output/on_exit closures (which outlive the
    // `process_runner_run` command call that created them) can hold
    // their own clone, same reasoning AgentServerState's `pending` field
    // uses.
    processes: Arc<Mutex<HashMap<String, Arc<chain_core::process_runner::ProcessHandle>>>>,
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ProcessOutputPayload {
    id: String,
    stream: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<String>,
    /// Base64, with `output: "bytes"` — JSON can't carry raw bytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    bytes: Option<String>,
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ProcessExitPayload {
    id: String,
    code: Option<i32>,
    killed: bool,
}

fn to_process_runner_command_error(e: chain_core::process_runner::ProcessRunnerError) -> String {
    use chain_core::process_runner::ProcessRunnerError::*;
    match e {
        InvalidArgument(m) => format!("INVALID_ARGUMENT: {m}"),
        NotFound(m) => format!("NOT_FOUND: {m}"),
        PermissionDenied(m) => format!("PERMISSION_DENIED: {m}"),
        Unavailable(m) => format!("UNAVAILABLE: {m}"),
        TimedOut(m) => format!("TIMEOUT: {m}"),
        Other(m) => m,
    }
}

// `id` is caller-supplied (generated in packages/sdk/src/process-runner.ts),
// not native-generated — deliberately, so the JS side can register its
// event listener for this exact id *before* invoking this command at
// all. A fast process (spawn, print, exit) can finish well within one
// IPC round trip; if native generated the id and handed it back, output
// for a very fast process could already have been emitted (and lost, no
// listener yet) before that id ever reached JS. Caller-supplied ids
// close that race entirely — see packages/sdk/src/process-runner.ts's
// comments.
// One argv element: a plain string, or a `desktop.files` reference that's
// replaced by that managed file's path here, so JS never sees it — see
// process-runner/CONTRACT.md's "File-reference arguments".
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum ProcessArg {
    Text(String),
    File {
        #[serde(rename = "fileReference")]
        file_reference: String,
    },
}

#[tauri::command]
fn process_runner_run(
    app: tauri::AppHandle,
    state: tauri::State<ProcessRunnerState>,
    files_state: tauri::State<FilesState>,
    id: String,
    command: String,
    args: Vec<ProcessArg>,
    stdin: Option<String>,
    keep_stdin_open: Option<bool>,
    cwd: Option<String>,
    env: Option<HashMap<String, String>>,
    bytes: Option<bool>,
) -> Result<(), String> {
    // Must be an existing folder inside a grant — see folders/CONTRACT.md.
    let cwd = match cwd {
        Some(cwd) => Some(folders::folders(&app)?.working_directory(&cwd).map_err(folders::to_folders_command_error)?),
        None => None,
    };
    // Resolved before anything spawns: an unknown reference rejects run()
    // with NOT_FOUND and no process is ever started.
    let args = args
        .into_iter()
        .map(|arg| match arg {
            ProcessArg::Text(text) => Ok(text),
            ProcessArg::File { file_reference } => {
                with_files(&app, &files_state, |files| files.process_path(&file_reference))
            }
        })
        .collect::<Result<Vec<String>, String>>()?;

    let processes = Arc::clone(&state.processes);
    let processes_for_exit = Arc::clone(&processes);
    let app_for_output = app.clone();
    let id_for_output = id.clone();
    let id_for_exit = id.clone();

    let handle = chain_core::process_runner::run(
        &command,
        &args,
        chain_core::process_runner::RunOptions {
            bytes: bytes.unwrap_or(false),
            stdin,
            keep_stdin_open: keep_stdin_open.unwrap_or(false),
            cwd,
            env: env.unwrap_or_default().into_iter().collect(),
        },
        move |chunk| {
            let stream = match chunk.stream {
                chain_core::process_runner::ProcessStream::Stdout => "stdout",
                chain_core::process_runner::ProcessStream::Stderr => "stderr",
            };
            let (data, bytes) = match chunk.data {
                chain_core::process_runner::ProcessOutputData::Text(text) => (Some(text), None),
                chain_core::process_runner::ProcessOutputData::Bytes(bytes) => {
                    (None, Some(chain_core::process_runner::encode_base64(&bytes)))
                }
            };
            let _ = app_for_output.emit(
                "chain://process-output",
                ProcessOutputPayload { id: id_for_output.clone(), stream, data, bytes },
            );
        },
        move |exit| {
            let _ = app.emit(
                "chain://process-exit",
                ProcessExitPayload { id: id_for_exit.clone(), code: exit.code, killed: exit.killed },
            );
            processes_for_exit.lock().expect("process-runner mutex poisoned").remove(&id_for_exit);
        },
    )
    .map_err(to_process_runner_command_error)?;

    processes.lock().expect("process-runner mutex poisoned").insert(id.clone(), Arc::new(handle));
    Ok(())
}

fn running_process(
    state: &ProcessRunnerState,
    id: &str,
) -> Option<Arc<chain_core::process_runner::ProcessHandle>> {
    state.processes.lock().expect("process-runner mutex poisoned").get(id).cloned()
}

// Async and off the main thread: stopping the tree can take up to 5s.
// The ffmpeg and ffprobe bundled beside the app (chain.mediaTools in
// package.json, compiled in as CHAIN_MEDIA_TOOLS). Chain locates and
// reports them; running reuses process_runner_run, so output, kill and
// cwd grants behave exactly as in desktop.processRunner. Never PATH.
// See agent-docs/capabilities/media-tools/.
fn declared_media_tools() -> Vec<String> {
    option_env!("CHAIN_MEDIA_TOOLS").and_then(|json| serde_json::from_str(json).ok()).unwrap_or_default()
}

fn parse_media_tool(name: &str) -> Result<chain_core::media_tools::Tool, String> {
    chain_core::media_tools::Tool::parse(name).ok_or_else(|| format!("INVALID_ARGUMENT: unknown media tool {name:?}"))
}

#[tauri::command]
async fn media_tools_available(tool: String) -> Result<serde_json::Value, String> {
    use chain_core::media_tools as core;
    let tool = parse_media_tool(&tool)?;
    tauri::async_runtime::spawn_blocking(move || match core::locate(tool, &declared_media_tools()) {
        Err(status) => Ok(status.to_json()),
        Ok(path) => core::inspect(tool, &path).map(|s| s.to_json()).map_err(|e| match e {
            core::MediaToolsError::Unsupported(m) => format!("UNSUPPORTED: {m}"),
            core::MediaToolsError::Other(m) => m,
        }),
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn media_tools_notice() -> Result<chain_core::media_tools::Notice, String> {
    use chain_core::media_tools as core;
    tauri::async_runtime::spawn_blocking(|| {
        core::notice(&declared_media_tools()).map_err(|e| match e {
            core::MediaToolsError::Unsupported(m) => format!("UNSUPPORTED: {m}"),
            core::MediaToolsError::Other(m) => m,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn media_tools_run(
    app: tauri::AppHandle,
    id: String,
    tool: String,
    args: Vec<String>,
    cwd: Option<String>,
    bytes: Option<bool>,
) -> Result<(), String> {
    let tool = parse_media_tool(&tool)?;
    let path = chain_core::media_tools::locate(tool, &declared_media_tools()).map_err(|status| {
        let why = status.to_json()["why"].as_str().unwrap_or("not available").to_string();
        format!("UNSUPPORTED: {why}")
    })?;
    process_runner_run(
        app.clone(),
        app.state(),
        app.state(),
        id,
        path.to_string_lossy().into_owned(),
        args.into_iter().map(ProcessArg::Text).collect(),
        None,
        None,
        cwd,
        None,
        bytes,
    )
}

#[tauri::command]
async fn process_runner_kill(state: tauri::State<'_, ProcessRunnerState>, id: String) -> Result<(), String> {
    // Idempotent — a missing id (already exited and cleaned up, or never
    // existed) is treated as already-stopped, not an error, same
    // reasoning ProcessHandle::kill() itself already uses.
    let Some(handle) = running_process(&state, &id) else { return Ok(()) };
    tauri::async_runtime::spawn_blocking(move || handle.kill())
        .await
        .map_err(|e| e.to_string())?
        .map_err(to_process_runner_command_error)
}

#[tauri::command]
fn process_runner_write(state: tauri::State<ProcessRunnerState>, id: String, text: String) -> Result<(), String> {
    let handle = running_process(&state, &id).ok_or_else(|| format!("UNAVAILABLE: process {id} has exited"))?;
    handle.write(text).map_err(to_process_runner_command_error)
}

#[tauri::command]
fn process_runner_close_stdin(state: tauri::State<ProcessRunnerState>, id: String) {
    if let Some(handle) = running_process(&state, &id) {
        handle.close_stdin();
    }
}

// Not tracked in ProcessRunnerState: a launched program is never the app's
// to stop, so quit-time cleanup must not find it.
#[tauri::command]
fn process_runner_launch(command: String, args: Vec<String>) -> Result<(), String> {
    chain_core::process_runner::launch(&command, &args).map_err(to_process_runner_command_error)
}

// Bridges the ports capability contract (capabilities/ports in chain-sdk):
// whether a dev server could bind a TCP port right now. Takes a u32, not a
// u16, so 70000 reaches the range check instead of failing to deserialize.
#[tauri::command]
fn ports_is_free(port: u32) -> Result<bool, String> {
    let port = u16::try_from(port)
        .ok()
        .filter(|p| *p != 0)
        .ok_or_else(|| format!("INVALID_ARGUMENT: port must be between 1 and 65535, got {port}"))?;
    chain_core::ports::is_free(port)
}

// Bridges the page-zoom capability contract (capabilities/page-zoom in
// chain-sdk): the webview's own page zoom (WKWebView pageZoom), so the page
// reflows and canvases stay sharp, unlike CSS zoom. WebKit has no getter
// through Tauri, so the factor each webview was set to is kept here.
#[derive(Default)]
struct PageZoomState(Mutex<HashMap<String, f64>>);

#[tauri::command]
fn page_zoom_set(webview: tauri::Webview, state: tauri::State<PageZoomState>, factor: f64) -> Result<(), String> {
    let factor = chain_core::page_zoom::check(factor).map_err(|e| format!("INVALID_ARGUMENT: {e}"))?;
    webview.set_zoom(factor).map_err(|e| e.to_string())?;
    state.0.lock().expect("page-zoom mutex poisoned").insert(webview.label().to_string(), factor);
    Ok(())
}

#[tauri::command]
fn page_zoom_get(webview: tauri::Webview, state: tauri::State<PageZoomState>) -> f64 {
    state.0.lock().expect("page-zoom mutex poisoned").get(webview.label()).copied().unwrap_or(1.0)
}

// Bridges the clipboard capability contract (capabilities/clipboard in
// chain-sdk). The image goes back as raw PNG bytes; an empty body means
// the clipboard holds no image.
fn to_clipboard_command_error(e: chain_core::clipboard::ClipboardError) -> String {
    use chain_core::clipboard::ClipboardError::*;
    match e {
        Unsupported(m) => format!("UNSUPPORTED: {m}"),
        Other(m) => m,
    }
}

#[tauri::command]
fn clipboard_read_text() -> Result<Option<String>, String> {
    chain_core::clipboard::read_text().map_err(to_clipboard_command_error)
}

#[tauri::command]
fn clipboard_read_image() -> Result<tauri::ipc::Response, String> {
    chain_core::clipboard::read_image()
        .map(|png| tauri::ipc::Response::new(png.unwrap_or_default()))
        .map_err(to_clipboard_command_error)
}

// Bridges the keep-awake capability contract (capabilities/keep-awake in
// chain-sdk): one power assertion for the whole app, released by the
// kernel if the app exits or crashes.
fn to_keep_awake_command_error(e: chain_core::keep_awake::KeepAwakeError) -> String {
    use chain_core::keep_awake::KeepAwakeError::*;
    match e {
        InvalidArgument(m) => format!("INVALID_ARGUMENT: {m}"),
        Unsupported(m) => format!("UNSUPPORTED: {m}"),
        Other(m) => m,
    }
}

#[tauri::command]
fn keep_awake_start(reason: String, display: Option<bool>) -> Result<(), String> {
    chain_core::keep_awake::start(&reason, display.unwrap_or(true)).map_err(to_keep_awake_command_error)
}

#[tauri::command]
fn keep_awake_stop() {
    chain_core::keep_awake::stop();
}

#[tauri::command]
fn keep_awake_status() -> Option<chain_core::keep_awake::Held> {
    chain_core::keep_awake::held()
}

// Bridges the models capability contract (capabilities/models in
// chain-sdk). Data-only model packs live in a `models/` sibling of
// `files/` in this app's data directory; engines get them by id and paths
// never reach JS. Progress goes out as `chain://models-progress` events
// keyed by model id (one install per id at a time).
#[derive(Default)]
struct ModelsState {
    models: Mutex<Option<chain_core::models::Models>>,
    installs: chain_core::models::Installs,
}

fn models_of(app: &tauri::AppHandle, state: &ModelsState) -> Result<chain_core::models::Models, String> {
    let mut guard = state.models.lock().expect("models mutex poisoned");
    if guard.is_none() {
        let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
        *guard = Some(chain_core::models::Models::open(&dir.join("models")).map_err(to_models_command_error)?);
    }
    Ok(guard.clone().expect("just initialized above"))
}

// The SDK maps these prefixes onto ChainErrorCode — see packages/sdk/src/models.ts.
fn to_models_command_error(e: chain_core::models::ModelsError) -> String {
    use chain_core::models::ModelsError::*;
    match e {
        InvalidArgument(m) => format!("INVALID_ARGUMENT: {m}"),
        NotFound(m) => format!("NOT_FOUND: {m}"),
        Unavailable(m) => format!("UNAVAILABLE: {m}"),
        Integrity(m) => format!("INTEGRITY_FAILED: {m}"),
        Cancelled => "CANCELLED: the install was cancelled".to_string(),
        Other(m) => m,
    }
}

#[derive(Clone, serde::Serialize)]
struct ModelsProgressPayload {
    id: String,
    received: u64,
    total: Option<u64>,
}

#[tauri::command]
async fn models_install(
    app: tauri::AppHandle,
    state: tauri::State<'_, ModelsState>,
    manifest: chain_core::models::ModelManifest,
) -> Result<chain_core::models::InstalledModel, String> {
    let models = models_of(&app, &state)?;
    let ticket = state.installs.begin(&manifest.id).map_err(to_models_command_error)?;
    let id = manifest.id.clone();
    let download = models
        .download(&manifest, &ticket, |received, total| {
            let _ = app.emit("chain://models-progress", ModelsProgressPayload { id: id.clone(), received, total });
        })
        .await
        .map_err(to_models_command_error)?;
    tauri::async_runtime::spawn_blocking(move || models.install(download, &ticket))
        .await
        .map_err(|e| e.to_string())?
        .map_err(to_models_command_error)
}

#[tauri::command]
fn models_cancel(state: tauri::State<ModelsState>, id: String) {
    state.installs.cancel(&id);
}

#[tauri::command]
async fn models_list(
    app: tauri::AppHandle,
    state: tauri::State<'_, ModelsState>,
) -> Result<Vec<chain_core::models::InstalledModel>, String> {
    let models = models_of(&app, &state)?;
    tauri::async_runtime::spawn_blocking(move || models.list())
        .await
        .map_err(|e| e.to_string())?
        .map_err(to_models_command_error)
}

#[tauri::command]
async fn models_remove(
    app: tauri::AppHandle,
    state: tauri::State<'_, ModelsState>,
    id: String,
) -> Result<(), String> {
    // Removing a model mid-install cancels that install first.
    state.installs.cancel(&id);
    let models = models_of(&app, &state)?;
    tauri::async_runtime::spawn_blocking(move || models.remove(&id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(to_models_command_error)
}

// Bridges the packages capability contract (capabilities/packages in
// chain-sdk): archives the app runs from, in a `packages/` sibling of
// `models/`. Same store and errors as models, but paths go to JS.
#[derive(Default)]
struct PackagesState {
    packages: Mutex<Option<chain_core::packages::Packages>>,
    installs: chain_core::packages::Installs,
}

fn packages_of(app: &tauri::AppHandle, state: &PackagesState) -> Result<chain_core::packages::Packages, String> {
    let mut guard = state.packages.lock().expect("packages mutex poisoned");
    if guard.is_none() {
        let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
        *guard = Some(chain_core::packages::Packages::open(&dir.join("packages")).map_err(to_models_command_error)?);
    }
    Ok(guard.clone().expect("just initialized above"))
}

#[tauri::command]
async fn packages_install(
    app: tauri::AppHandle,
    state: tauri::State<'_, PackagesState>,
    manifest: chain_core::packages::PackageManifest,
) -> Result<chain_core::packages::InstalledPackage, String> {
    let packages = packages_of(&app, &state)?;
    let ticket = state.installs.begin(&manifest.id).map_err(to_models_command_error)?;
    let id = manifest.id.clone();
    let download = packages
        .download(&manifest, &ticket, |received, total| {
            let _ = app.emit("chain://packages-progress", ModelsProgressPayload { id: id.clone(), received, total });
        })
        .await
        .map_err(to_models_command_error)?;
    tauri::async_runtime::spawn_blocking(move || packages.install(download, &ticket))
        .await
        .map_err(|e| e.to_string())?
        .map_err(to_models_command_error)
}

#[tauri::command]
fn packages_resolve(
    app: tauri::AppHandle,
    state: tauri::State<PackagesState>,
    id: String,
    file: String,
) -> Result<String, String> {
    packages_of(&app, &state)?.resolve(&id, &file).map_err(to_models_command_error)
}

#[tauri::command]
fn packages_cancel(state: tauri::State<PackagesState>, id: String) {
    state.installs.cancel(&id);
}

#[tauri::command]
async fn packages_list(
    app: tauri::AppHandle,
    state: tauri::State<'_, PackagesState>,
) -> Result<Vec<chain_core::packages::InstalledPackage>, String> {
    let packages = packages_of(&app, &state)?;
    tauri::async_runtime::spawn_blocking(move || packages.list())
        .await
        .map_err(|e| e.to_string())?
        .map_err(to_models_command_error)
}

#[tauri::command]
async fn packages_remove(
    app: tauri::AppHandle,
    state: tauri::State<'_, PackagesState>,
    id: String,
) -> Result<(), String> {
    state.installs.cancel(&id);
    let packages = packages_of(&app, &state)?;
    tauri::async_runtime::spawn_blocking(move || packages.remove(&id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(to_models_command_error)
}

// Bridges the tts capability contract (capabilities/tts in chain-sdk).
// Real only when chain-core is built with its `tts` feature — apps opt in
// with package.json "chain": { "gpl": true }, since it links espeak-ng
// (GPL-3.0). Otherwise both commands reject UNSUPPORTED.
#[cfg(feature = "tts")]
fn to_tts_command_error(e: chain_core::sherpa::tts::TtsError) -> String {
    use chain_core::sherpa::tts::TtsError::*;
    match e {
        InvalidArgument(m) => format!("INVALID_ARGUMENT: {m}"),
        Unsupported(m) => format!("UNSUPPORTED: {m}"),
        Unavailable(m) => format!("UNAVAILABLE: {m}"),
        Cancelled => "CANCELLED: the compile was cancelled".to_string(),
        Other(m) => m,
    }
}

#[cfg(feature = "tts")]
fn resolve_voice(
    models: &chain_core::models::Models,
    model_id: &str,
    mut config: chain_core::sherpa::tts::TtsModelConfig,
) -> Result<chain_core::sherpa::tts::TtsModelConfig, String> {
    for file in config.files_mut() {
        *file = models.resolve(model_id, file).map_err(to_models_command_error)?.to_string_lossy().into_owned();
    }
    for dir in config.dirs_mut() {
        *dir = models.resolve_dir(model_id, dir).map_err(to_models_command_error)?.to_string_lossy().into_owned();
    }
    Ok(config)
}

#[cfg(feature = "tts")]
#[tauri::command]
async fn tts_voices(
    app: tauri::AppHandle,
    models_state: tauri::State<'_, ModelsState>,
    model_id: String,
    config: chain_core::sherpa::tts::TtsModelConfig,
) -> Result<Vec<chain_core::sherpa::tts::Voice>, String> {
    let config = resolve_voice(&models_of(&app, &models_state)?, &model_id, config)?;
    tauri::async_runtime::spawn_blocking(move || chain_core::sherpa::tts::voices(&config))
        .await
        .map_err(|e| e.to_string())?
        .map_err(to_tts_command_error)
}

// Writes the WAV through the files capability and returns its reference,
// so the app plays it with files.url() and deletes it like any other file.
#[cfg(feature = "tts")]
#[tauri::command]
async fn tts_synthesize(
    app: tauri::AppHandle,
    files_state: tauri::State<'_, FilesState>,
    models_state: tauri::State<'_, ModelsState>,
    text: String,
    model_id: String,
    config: chain_core::sherpa::tts::TtsModelConfig,
    voice: Option<i32>,
    speed: Option<f32>,
) -> Result<String, String> {
    let config = resolve_voice(&models_of(&app, &models_state)?, &model_id, config)?;
    let wav = tauri::async_runtime::spawn_blocking(move || {
        chain_core::sherpa::tts::synthesize(&text, &config, voice.unwrap_or(0), speed.unwrap_or(1.0))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(to_tts_command_error)?;
    with_files(&app, &files_state, |files| files.write(&wav, Some("wav")))
}

#[cfg(feature = "tts")]
#[derive(Clone, serde::Serialize)]
struct TtsProgressPayload {
    id: String,
    fraction: f64,
}

#[cfg(feature = "tts")]
#[derive(serde::Serialize)]
struct CompiledAudio {
    file: String,
    duration: f64,
    segments: Vec<chain_core::sherpa::tts::SegmentTiming>,
}

// Encodes into a temp file and only moves it into files on success, so a
// cancelled or failed compile leaves nothing behind. Progress goes out as
// `chain://tts-progress` tagged with the caller's `id`, like speech's.
#[cfg(feature = "tts")]
#[tauri::command]
async fn tts_compile(
    app: tauri::AppHandle,
    files_state: tauri::State<'_, FilesState>,
    models_state: tauri::State<'_, ModelsState>,
    id: String,
    segments: Vec<String>,
    model_id: String,
    config: chain_core::sherpa::tts::TtsModelConfig,
    voice: Option<i32>,
    speed: Option<f32>,
) -> Result<CompiledAudio, String> {
    let config = resolve_voice(&models_of(&app, &models_state)?, &model_id, config)?;
    // Our own name, never the caller's id: a call rejected UNAVAILABLE
    // must not remove the running compile's file.
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let temp = std::env::temp_dir().join(format!("chain-tts-{}-{nanos}.m4a", std::process::id()));
    let temp_for_job = temp.clone();
    let app_for_job = app.clone();
    let compiled = tauri::async_runtime::spawn_blocking(move || {
        chain_core::sherpa::tts::compile(&segments, &config, voice.unwrap_or(0), speed.unwrap_or(1.0), &temp_for_job, |fraction| {
            let _ = app_for_job.emit("chain://tts-progress", TtsProgressPayload { id: id.clone(), fraction });
        })
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|result| result.map_err(to_tts_command_error));
    let compiled = match compiled {
        Ok(compiled) => compiled,
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            return Err(e);
        }
    };
    let file = with_files(&app, &files_state, |files| files.adopt(&temp, Some("m4a")))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&temp);
        })?;
    Ok(CompiledAudio { file, duration: compiled.duration, segments: compiled.segments })
}

#[cfg(feature = "tts")]
#[tauri::command]
fn tts_cancel() {
    chain_core::sherpa::tts::cancel_compile();
}

#[cfg(feature = "tts")]
#[tauri::command]
fn tts_set_idle_unload(ms: u64) -> Result<(), String> {
    chain_core::sherpa::tts::set_idle_unload(ms).map_err(to_tts_command_error)
}

// Waits for a synthesize call in progress to finish, so not on the main thread.
#[cfg(feature = "tts")]
#[tauri::command]
async fn tts_unload() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(chain_core::sherpa::tts::unload)
        .await
        .map_err(|e| e.to_string())?
        .map_err(to_tts_command_error)
}

// Bridges the embeddings capability contract (capabilities/embeddings in
// chain-sdk). Vectors go back as one raw buffer (chain_core::embeddings::
// Embedded::to_bytes), never a JSON number array; the caller's `id` lets
// embeddings_cancel stop that call alone.
#[cfg(feature = "embeddings")]
fn to_embeddings_command_error(e: chain_core::embeddings::EmbeddingsError) -> String {
    use chain_core::embeddings::EmbeddingsError::*;
    match e {
        InvalidArgument(m) | InvalidModel(m) => format!("INVALID_ARGUMENT: {m}"),
        NotFound(m) => format!("NOT_FOUND: {m}"),
        Unsupported(m) => format!("UNSUPPORTED: {m}"),
        OutOfMemory(m) => format!("TOO_LARGE: {m}"),
        Cancelled => "CANCELLED: the embedding was cancelled".to_string(),
        Other(m) => m,
    }
}

#[cfg(feature = "embeddings")]
fn resolve_embedding_model(
    app: &tauri::AppHandle,
    state: &ModelsState,
    model_id: &str,
    mut config: chain_core::embeddings::EmbeddingModelConfig,
) -> Result<chain_core::embeddings::EmbeddingModelConfig, String> {
    let models = models_of(app, state)?;
    let tokenizer_model_id = config.tokenizer_model_id.as_deref().unwrap_or(model_id);
    config.tokenizer = models.resolve(tokenizer_model_id, &config.tokenizer).map_err(to_models_command_error)?.to_string_lossy().into_owned();
    config.model = models.resolve(model_id, &config.model).map_err(to_models_command_error)?.to_string_lossy().into_owned();
    Ok(config)
}

#[cfg(feature = "embeddings")]
#[tauri::command]
fn embeddings_availability() -> chain_core::embeddings::Availability {
    chain_core::embeddings::availability()
}

#[cfg(feature = "embeddings")]
#[tauri::command]
async fn embeddings_embed(
    app: tauri::AppHandle,
    models_state: tauri::State<'_, ModelsState>,
    id: String,
    texts: Vec<String>,
    model_id: String,
    config: chain_core::embeddings::EmbeddingModelConfig,
    input: chain_core::embeddings::Input,
    batch_size: Option<usize>,
) -> Result<tauri::ipc::Response, String> {
    let config = resolve_embedding_model(&app, &models_state, &model_id, config)?;
    tauri::async_runtime::spawn_blocking(move || chain_core::embeddings::embed(&id, &texts, &config, input, batch_size))
        .await
        .map_err(|e| e.to_string())?
        .map(|embedded| tauri::ipc::Response::new(embedded.to_bytes()))
        .map_err(to_embeddings_command_error)
}

#[cfg(feature = "embeddings")]
#[tauri::command]
async fn embeddings_count_tokens(
    app: tauri::AppHandle,
    models_state: tauri::State<'_, ModelsState>,
    texts: Vec<String>,
    model_id: String,
    mut config: chain_core::embeddings::EmbeddingModelConfig,
    input: Option<chain_core::embeddings::Input>,
) -> Result<chain_core::embeddings::TokenCounts, String> {
    let tokenizer_model_id = config.tokenizer_model_id.clone().unwrap_or(model_id);
    config.tokenizer = models_of(&app, &models_state)?
        .resolve(&tokenizer_model_id, &config.tokenizer)
        .map_err(to_models_command_error)?
        .to_string_lossy()
        .into_owned();
    tauri::async_runtime::spawn_blocking(move || chain_core::embeddings::count_tokens(&texts, &config, input))
        .await
        .map_err(|e| e.to_string())?
        .map_err(to_embeddings_command_error)
}

#[cfg(feature = "embeddings")]
#[tauri::command]
fn embeddings_cancel(id: String) {
    chain_core::embeddings::cancel(&id);
}

// Waits for the batch in progress, so not on the main thread.
#[cfg(feature = "embeddings")]
#[tauri::command]
async fn embeddings_unload() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(chain_core::embeddings::unload).await.map_err(|e| e.to_string())
}

// Bridges the audio-recorder capability contract (capabilities/audio-recorder
// in chain-sdk). Levels go out as `chain://audio-recorder-level` tagged
// with the caller's `id`; the finished temp file moves into files on stop.
#[cfg(feature = "audio-recorder")]
fn to_audio_recorder_command_error(e: chain_core::audio_recorder::RecorderError) -> String {
    use chain_core::audio_recorder::RecorderError::*;
    match e {
        Unsupported(m) => format!("UNSUPPORTED: {m}"),
        PermissionDenied(m) => format!("PERMISSION_DENIED: {m}"),
        Unavailable(m) => format!("UNAVAILABLE: {m}"),
        Failed(m) => m,
    }
}

#[cfg(feature = "audio-recorder")]
#[derive(Clone, serde::Serialize)]
struct AudioRecorderLevelPayload {
    id: String,
    level: f32,
}

#[cfg(feature = "audio-recorder")]
#[derive(Clone, serde::Serialize)]
struct AudioRecorderMicrophonePayload {
    id: String,
    change: chain_core::audio_recorder::MicrophoneChange,
}

#[cfg(feature = "audio-recorder")]
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct FinishedRecording {
    file: String,
    mime_type: &'static str,
    duration_ms: u64,
}

#[cfg(feature = "audio-recorder")]
#[tauri::command]
async fn audio_recorder_availability() -> Result<chain_core::audio_recorder::Availability, String> {
    tauri::async_runtime::spawn_blocking(chain_core::audio_recorder::availability).await.map_err(|e| e.to_string())
}

#[cfg(feature = "audio-recorder")]
#[tauri::command]
async fn audio_recorder_microphones() -> Result<Vec<chain_core::audio_recorder::Microphone>, String> {
    tauri::async_runtime::spawn_blocking(chain_core::audio_recorder::microphones).await.map_err(|e| e.to_string())
}

// Blocks while the OS asks for permission, so not on the main thread.
// Levels go out as `chain://audio-recorder-level`, microphone switches as
// `chain://audio-recorder-microphone`, both tagged with the caller's `id`.
#[cfg(feature = "audio-recorder")]
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn audio_recorder_start(
    app: tauri::AppHandle,
    id: String,
    source: chain_core::audio_recorder::Source,
    microphone: Option<String>,
    avoid_bluetooth_microphone: bool,
    echo_cancellation: bool,
    noise_suppression: bool,
    auto_gain_control: bool,
) -> Result<chain_core::audio_recorder::Started, String> {
    let choice = chain_core::audio_recorder::MicrophoneChoice { id: microphone, avoid_bluetooth: avoid_bluetooth_microphone };
    let processing =
        chain_core::audio_recorder::Processing { echo_cancellation, noise_suppression, auto_gain_control };
    let switches = (app.clone(), id.clone());
    tauri::async_runtime::spawn_blocking(move || {
        chain_core::audio_recorder::start(
            source,
            choice,
            processing,
            move |level| {
                let _ = app.emit("chain://audio-recorder-level", AudioRecorderLevelPayload { id: id.clone(), level });
            },
            move |change| {
                let (app, id) = &switches;
                let _ = app.emit("chain://audio-recorder-microphone", AudioRecorderMicrophonePayload { id: id.clone(), change });
            },
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(to_audio_recorder_command_error)
}

#[cfg(feature = "audio-recorder")]
#[tauri::command]
fn audio_recorder_pause() -> Result<(), String> {
    chain_core::audio_recorder::pause().map_err(to_audio_recorder_command_error)
}

#[cfg(feature = "audio-recorder")]
#[tauri::command]
fn audio_recorder_resume() -> Result<(), String> {
    chain_core::audio_recorder::resume().map_err(to_audio_recorder_command_error)
}

#[cfg(feature = "audio-recorder")]
#[tauri::command]
async fn audio_recorder_stop(
    app: tauri::AppHandle,
    files_state: tauri::State<'_, FilesState>,
) -> Result<FinishedRecording, String> {
    let finished = tauri::async_runtime::spawn_blocking(chain_core::audio_recorder::stop)
        .await
        .map_err(|e| e.to_string())?
        .map_err(to_audio_recorder_command_error)?;
    let file = with_files(&app, &files_state, |files| files.adopt(&finished.path, Some("m4a"))).inspect_err(|_| {
        let _ = std::fs::remove_file(&finished.path);
    })?;
    Ok(FinishedRecording { file, mime_type: "audio/mp4", duration_ms: finished.duration_ms })
}

#[cfg(feature = "audio-recorder")]
#[tauri::command]
async fn audio_recorder_cancel() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(chain_core::audio_recorder::cancel).await.map_err(|e| e.to_string())
}

// Bridges the speech capability contract (capabilities/speech in
// chain-sdk). The audio is a `desktop.files` reference resolved to its
// path here — an hour of audio never crosses IPC. Progress goes out as
// `chain://speech-progress` events tagged with the caller-supplied `id`,
// same reasoning process_runner_run's ids use: the SDK listens before it
// invokes. chain_core::speech allows one transcription at a time.
#[cfg(feature = "speech")]
#[derive(Clone, serde::Serialize)]
struct SpeechProgressPayload {
    id: String,
    fraction: f64,
}

#[cfg(feature = "speech")]
fn to_speech_command_error(e: chain_core::speech::SpeechError) -> String {
    use chain_core::speech::SpeechError::*;
    match e {
        Unsupported(m) => format!("UNSUPPORTED: {m}"),
        Unavailable(m) => format!("UNAVAILABLE: {m}"),
        NotFound(m) => format!("NOT_FOUND: {m}"),
        PermissionDenied(m) => format!("PERMISSION_DENIED: {m}"),
        InvalidArgument(m) => format!("INVALID_ARGUMENT: {m}"),
        Cancelled => "CANCELLED: the transcription was cancelled".to_string(),
        Other(m) => m,
    }
}

// `engine` picks an installed sherpa-onnx model instead of the OS
// recognizer; its file names are resolved inside the model here.
#[cfg(feature = "speech")]
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpeechEngine {
    model_id: String,
    config: chain_core::sherpa::AsrModelConfig,
    vad: SpeechVad,
}

#[cfg(feature = "speech")]
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpeechVad {
    model_id: String,
    model: String,
}

#[cfg(feature = "speech")]
fn resolve_engine(models: &chain_core::models::Models, engine: SpeechEngine) -> Result<chain_core::sherpa::Engine, String> {
    let mut asr = engine.config;
    for file in asr.files_mut() {
        *file = models.resolve(&engine.model_id, file).map_err(to_models_command_error)?.to_string_lossy().into_owned();
    }
    let vad_model = models.resolve(&engine.vad.model_id, &engine.vad.model).map_err(to_models_command_error)?;
    Ok(chain_core::sherpa::Engine { model_id: engine.model_id, asr, vad_model })
}

#[cfg(feature = "speech")]
#[tauri::command]
async fn speech_transcribe(
    app: tauri::AppHandle,
    files_state: tauri::State<'_, FilesState>,
    models_state: tauri::State<'_, ModelsState>,
    id: String,
    reference: Option<String>,
    path: Option<String>,
    locale: Option<String>,
    words: Option<bool>,
    range: Option<chain_core::speech::TimeRange>,
    vocabulary: Option<Vec<String>>,
    engine: Option<SpeechEngine>,
) -> Result<chain_core::speech::Transcript, String> {
    let path = match (reference, path) {
        (Some(reference), None) => with_files(&app, &files_state, |files| files.process_path(&reference))?,
        (None, Some(path)) => folders::folders(&app)?
            .readable_file(&path)
            .map_err(folders::to_folders_command_error)?
            .to_string_lossy()
            .into_owned(),
        _ => return Err("INVALID_ARGUMENT: give either a files reference or a path, not both".to_string()),
    };
    let engine = match engine {
        Some(engine) => Some(resolve_engine(&models_of(&app, &models_state)?, engine)?),
        None => None,
    };
    tauri::async_runtime::spawn_blocking(move || {
        let path = std::path::Path::new(&path);
        let progress = |fraction| {
            let _ = app.emit("chain://speech-progress", SpeechProgressPayload { id: id.clone(), fraction });
        };
        let options = chain_core::speech::Options {
            locale: locale.as_deref(),
            words: words.unwrap_or(false),
            range,
            vocabulary: vocabulary.as_deref().unwrap_or_default(),
        };
        match &engine {
            Some(engine) => chain_core::speech::transcribe_with_engine(path, engine, &options, progress),
            None => chain_core::speech::transcribe(path, &options, progress),
        }
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(to_speech_command_error)
}

#[cfg(feature = "speech")]
#[tauri::command]
fn speech_cancel() {
    chain_core::speech::cancel();
}

#[cfg(feature = "speech")]
#[tauri::command]
async fn speech_locales() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(chain_core::speech::locales)
        .await
        .map_err(|e| e.to_string())?
        .map_err(to_speech_command_error)
}

// Bridges the vision capability contract (capabilities/vision in
// chain-sdk). The image arrives as the raw IPC body — not a JSON number
// array, which would turn a 10 MB photo into ~40 MB of text — with the
// options JSON in a header. Recognition runs on a blocking thread so a
// large image never stalls Tauri's async runtime.
#[cfg(feature = "vision")]
#[derive(serde::Deserialize, Default)]
struct VisionOptions {
    languages: Option<Vec<String>>,
    accurate: Option<bool>,
}

#[cfg(feature = "vision")]
fn to_vision_command_error(e: chain_core::vision::VisionError) -> String {
    use chain_core::vision::VisionError::*;
    match e {
        InvalidImage(m) => format!("INVALID_ARGUMENT: {m}"),
        Unsupported(m) => format!("UNSUPPORTED: {m}"),
        Other(m) => m,
    }
}

#[cfg(feature = "vision")]
#[tauri::command]
async fn vision_recognize_text(
    request: tauri::ipc::Request<'_>,
) -> Result<chain_core::vision::RecognizedText, String> {
    let (image, options) = vision_input(&request)?;
    let options = chain_core::vision::RecognizeOptions {
        languages: options.languages.unwrap_or_default(),
        accurate: options.accurate.unwrap_or(true),
    };
    tauri::async_runtime::spawn_blocking(move || chain_core::vision::recognize_text(&image, &options))
        .await
        .map_err(|e| e.to_string())?
        .map_err(to_vision_command_error)
}

#[cfg(feature = "vision")]
#[tauri::command]
async fn vision_recognize_document(
    request: tauri::ipc::Request<'_>,
) -> Result<chain_core::vision::RecognizedDocument, String> {
    let (image, options) = vision_input(&request)?;
    let languages = options.languages.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || chain_core::vision::recognize_document(&image, &languages))
        .await
        .map_err(|e| e.to_string())?
        .map_err(to_vision_command_error)
}

#[cfg(feature = "vision")]
#[tauri::command]
async fn vision_segment_people(request: tauri::ipc::Request<'_>) -> Result<tauri::ipc::Response, String> {
    let (image, options) = vision_input(&request)?;
    let accurate = options.accurate.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || chain_core::vision::segment_people(&image, accurate))
        .await
        .map_err(|e| e.to_string())?
        .map(tauri::ipc::Response::new)
        .map_err(to_vision_command_error)
}

#[cfg(feature = "vision")]
fn vision_input(request: &tauri::ipc::Request<'_>) -> Result<(Vec<u8>, VisionOptions), String> {
    let tauri::ipc::InvokeBody::Raw(image) = request.body() else {
        return Err("INVALID_ARGUMENT: the image must be sent as raw bytes".to_string());
    };
    let options = match request.headers().get("chain-vision-options") {
        Some(header) => serde_json::from_slice(header.as_bytes()).map_err(|e| format!("INVALID_ARGUMENT: {e}"))?,
        None => VisionOptions::default(),
    };
    Ok((image.clone(), options))
}

#[cfg(feature = "vision")]
#[tauri::command]
async fn vision_languages() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(chain_core::vision::languages)
        .await
        .map_err(|e| e.to_string())?
        .map_err(to_vision_command_error)
}

// Callback target for the dev inspector's injected JS — see dev_inspector.rs.
// Always registered (so `generate_handler!` below stays unconditional), but
// only ever invoked when the `chain-dev-inspector` feature actually started
// the bridge — see that module's doc comment for why this command's own
// signature stays feature-independent.
#[tauri::command]
fn __chain_inspector_report(
    state: tauri::State<dev_inspector::InspectorState>,
    ok: bool,
    result: Option<String>,
    error: Option<String>,
) {
    dev_inspector::report(&state, ok, result, error);
}

/// A release build stops on a panic (`panic = "abort"`) and a launched-from-Finder
/// app has no terminal, so without this the reason is lost. Appends the message,
/// where it happened and the thread to <logs>/<identifier>/panic.log.
fn write_panics_to_log(identifier: &str) {
    let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("LOCALAPPDATA")) else { return };
    let logs = std::path::PathBuf::from(home);
    #[cfg(target_os = "macos")]
    let logs = logs.join("Library/Logs");
    #[cfg(target_os = "linux")]
    let logs = logs.join(".local/state");
    let file = logs.join(identifier).join("panic.log");
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        if let Ok(mut log) = std::fs::OpenOptions::new().create(true).append(true).open(&file) {
            use std::io::Write;
            let thread = std::thread::current();
            let _ = writeln!(log, "[{:?}] thread {:?}: {info}", std::time::SystemTime::now(), thread.name());
        }
        previous(info);
    }));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // So macOS asks for the microphone etc. as this app, not as the
    // terminal that ran `chain dev` — see chain_core::dev_launch.
    #[cfg(feature = "chain-dev-inspector")]
    chain_core::dev_launch::become_responsible_for_itself();

    let mut context = tauri::generate_context!();
    write_panics_to_log(&context.config().identifier);
    window::configure(&mut context).unwrap_or_else(|e| panic!("{e}"));
    updates::configure(&mut context).unwrap_or_else(|e| panic!("{e}"));

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(updates::plugin())
        .manage(updates::UpdatesState::default())
        .manage(StorageState(Mutex::new(None)))
        .on_page_load(release_abandoned_work)
        .manage(FilesState(Mutex::new(None)))
        .manage(SaveStreamsState::default())
        .manage(AgentServerState::default())
        .manage(ProcessRunnerState::default())
        .manage(ModelsState::default())
        .manage(PackagesState::default())
        .manage(browser::BrowserState::default())
        .register_uri_scheme_protocol("chain-browser", browser::protocol)
        .manage(browser_view::BrowserViewState::default())
        .manage(window::WindowState::default())
        .manage(folders::FoldersState::default())
        .manage(documents::DocumentsState::default())
        .manage(terminal::TerminalState::default())
        .manage(attention::AttentionState::default())
        .manage(PageZoomState::default())
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                window.state::<SaveStreamsState>().0.abandon_window(window.label());
            }
            window::on_window_event(window, event);
            window::on_extra_windows(window, event);
            attention::on_window_event(window, event);
            browser_view::on_window_event(window, event);
        })
        .on_webview_event(|webview, event| folders::on_webview_event(webview, event))
        .manage(pdf::PdfState::default())
        .on_menu_event(|app, event| shortcuts::on_menu_event(app, event.id().as_ref()))
        .setup(|_app| {
            window::setup(_app)?;
            attention::setup(_app);
            browser_view::setup(_app);
            documents::launched_with(_app.handle());
            shortcuts::setup(_app)?;
            _app.manage(dev_inspector::InspectorState::default());
            #[cfg(feature = "sql-server")]
            _app.manage(SqlServerState::default());
            _app.manage(CredentialsState(chain_core::credentials::Credentials::system(&_app.config().identifier)));
            #[cfg(feature = "chain-dev-inspector")]
            dev_inspector::start(_app.handle().clone());
            Ok(())
        })
        .invoke_handler(dev_inspector::traced(tauri::generate_handler![
            greet,
            get_platform_info,
            storage_migrate,
            storage_query,
            storage_execute,
            storage_begin,
            storage_commit,
            storage_rollback,
            files_write,
            files_read,
            files_resolve_path,
            files_delete,
            files_pick,
            files_save,
            files_save_stream_open,
            files_save_stream_write,
            files_save_stream_finish,
            files_save_stream_abandon,
            files_open,
            files_reveal,
            folders::folders_pick,
            folders::folders_grants,
            folders::folders_revoke,
            folders::folders_app_folder,
            folders::folders_accept_drops,
            folders::folders_watch_drags,
            folders::folders_list,
            folders::folders_stat,
            folders::folders_exists,
            folders::folders_serve_path,
            folders::folders_read_text,
            folders::folders_read_bytes,
            folders::folders_write_text,
            folders::folders_write_bytes,
            folders::folders_create_folder,
            folders::folders_move,
            folders::folders_delete,
            folders::folders_watch,
            folders::folders_unwatch,
            credentials_available,
            credentials_set,
            credentials_get,
            credentials_remove,
            #[cfg(feature = "share")]
            share_availability,
            #[cfg(feature = "share")]
            share_show,
            #[cfg(feature = "sql-server")]
            sql_server_test,
            #[cfg(feature = "sql-server")]
            sql_server_open_connection,
            #[cfg(feature = "sql-server")]
            sql_server_close_connection,
            #[cfg(feature = "sql-server")]
            sql_server_open_session,
            #[cfg(feature = "sql-server")]
            sql_server_close_session,
            #[cfg(feature = "sql-server")]
            sql_server_change_database,
            #[cfg(feature = "sql-server")]
            sql_server_start_query,
            #[cfg(feature = "sql-server")]
            sql_server_cancel_query,
            #[cfg(feature = "sql-server")]
            sql_server_acknowledge,
            http_request,
            http_request_bytes,
            agent_server_start,
            agent_server_stop,
            agent_server_complete,
            agent_server_stream_write,
            agent_server_stream_end,
            __chain_agent_server_respond,
            process_runner_run,
            media_tools_available,
            media_tools_notice,
            media_tools_run,
            process_runner_kill,
            process_runner_write,
            process_runner_close_stdin,
            process_runner_launch,
            ports_is_free,
            attention::attention_is_focused,
            attention::attention_request,
            attention::attention_permission,
            attention::attention_notify,
            page_zoom_set,
            page_zoom_get,
            clipboard_read_text,
            clipboard_read_image,
            keep_awake_start,
            keep_awake_stop,
            keep_awake_status,
            terminal::terminal_start,
            terminal::terminal_list,
            terminal::terminal_backlog,
            terminal::terminal_write,
            terminal::terminal_resize,
            terminal::terminal_kill,
            terminal::terminal_remove,
            #[cfg(feature = "vision")]
            vision_recognize_text,
            #[cfg(feature = "vision")]
            vision_recognize_document,
            #[cfg(feature = "vision")]
            vision_segment_people,
            #[cfg(feature = "vision")]
            vision_languages,
            #[cfg(feature = "speech")]
            speech_transcribe,
            #[cfg(feature = "speech")]
            speech_cancel,
            #[cfg(feature = "speech")]
            speech_locales,
            models_install,
            models_cancel,
            models_list,
            models_remove,
            packages_install,
            packages_resolve,
            packages_cancel,
            packages_list,
            packages_remove,
            #[cfg(feature = "tts")]
            tts_voices,
            #[cfg(feature = "tts")]
            tts_synthesize,
            #[cfg(feature = "tts")]
            tts_compile,
            #[cfg(feature = "tts")]
            tts_cancel,
            #[cfg(feature = "tts")]
            tts_set_idle_unload,
            #[cfg(feature = "tts")]
            tts_unload,
            #[cfg(feature = "embeddings")]
            embeddings_availability,
            #[cfg(feature = "embeddings")]
            embeddings_embed,
            #[cfg(feature = "embeddings")]
            embeddings_count_tokens,
            #[cfg(feature = "embeddings")]
            embeddings_cancel,
            #[cfg(feature = "embeddings")]
            embeddings_unload,
            #[cfg(feature = "audio-recorder")]
            audio_recorder_availability,
            #[cfg(feature = "audio-recorder")]
            audio_recorder_microphones,
            #[cfg(feature = "audio-recorder")]
            audio_recorder_start,
            #[cfg(feature = "audio-recorder")]
            audio_recorder_pause,
            #[cfg(feature = "audio-recorder")]
            audio_recorder_resume,
            #[cfg(feature = "audio-recorder")]
            audio_recorder_stop,
            #[cfg(feature = "audio-recorder")]
            audio_recorder_cancel,
            browser::browser_availability,
            browser::browser_open,
            browser::browser_close,
            browser::browser_set_buttons,
            browser::browser_current,
            browser::browser_read,
            browser::browser_fetch,
            browser::browser_clear_session,
            browser_view::browser_view_availability,
            browser_view::browser_view_create,
            browser_view::browser_view_close,
            browser_view::browser_view_set_bounds,
            browser_view::browser_view_set_visible,
            browser_view::browser_view_set_cutouts,
            browser_view::browser_view_load,
            browser_view::browser_view_go,
            browser_view::browser_view_reload,
            browser_view::browser_view_stop,
            browser_view::browser_view_state,
            browser_view::browser_view_answer,
            browser_view::browser_view_set_rules,
            browser_view::browser_view_remove_rules,
            browser_view::browser_view_set_script,
            browser_view::browser_view_remove_script,
            browser_view::browser_view_reply,
            browser_view::browser_view_run_in_frames,
            updates::updates_status,
            updates::updates_check,
            updates::updates_download,
            updates::updates_install,
            window::window_availability,
            window::window_open,
            window::window_close_other,
            window::window_send,
            window::window_options,
            window::window_set_options,
            window::window_insets,
            window::window_is_full_screen,
            window::window_set_drag_regions,
            window::window_start_drag,
            window::window_title_bar_double_click,
            window::window_show,
            window::window_is_shown,
            window::window_page_painted,
            documents::documents_subscribe,
            pdf::pdf_availability,
            pdf::pdf_render,
            __chain_inspector_report
        ]))
        .build(context)
        .expect("error while running tauri application")
        .run(|app, event| {
            // Processes and terminal sessions run in their own process
            // groups, so nothing else stops them when the app quits.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = &event {
                documents::opened_urls(app, urls);
            }
            if let tauri::RunEvent::Exit = event {
                updates::on_exit(app);
                for handle in app.state::<ProcessRunnerState>().processes.lock().expect("process-runner mutex poisoned").values() {
                    handle.kill_now();
                }
                terminal::terminals(app).kill_all_now();
            }
        });
}
