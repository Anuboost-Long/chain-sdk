// Bridges the documents capability contract (capabilities/documents in
// chain-sdk): what the OS opens in the app (macOS: RunEvent::Opened; other
// platforms: a path on the command line) is granted like a picked folder
// and handed to the page. The declared types are package.json's
// "chain.documentTypes" (CHAIN_DOCUMENT_TYPES lists their extensions); the
// OS registration is the Info.plist `chain build` generates. See
// agent-docs/capabilities/documents/.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use chain_core::folders::{Grant, GrantSource};
use tauri::{Emitter, Manager};

use crate::folders;

#[derive(Default)]
pub struct DocumentsState {
    // Opened while no page was subscribed.
    pending: Mutex<Vec<Grant>>,
    subscribed: AtomicBool,
}

fn declared_extensions() -> Vec<String> {
    option_env!("CHAIN_DOCUMENT_TYPES").and_then(|json| serde_json::from_str(json).ok()).unwrap_or_default()
}

fn is_declared(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| declared_extensions().iter().any(|d| d.eq_ignore_ascii_case(ext)))
}

pub fn open(app: &tauri::AppHandle, paths: Vec<std::path::PathBuf>) {
    let Ok(folders) = folders::folders(app) else { return };
    for path in paths.into_iter().filter(|p| is_declared(p)) {
        match folders.grant(&path, GrantSource::Opened) {
            Ok(grant) => {
                let state = app.state::<DocumentsState>();
                if state.subscribed.load(Ordering::SeqCst) {
                    let _ = app.emit_to(tauri::EventTarget::webview("main"), "chain://document-opened", grant);
                } else {
                    state.pending.lock().expect("documents mutex poisoned").push(grant);
                }
            }
            Err(e) => eprintln!("[chain] couldn't open {}: {}", path.display(), e.message()),
        }
    }
}

/// macOS hands over file URLs; the others pass the path as an argument at launch.
pub fn opened_urls(app: &tauri::AppHandle, urls: &[tauri::Url]) {
    open(app, urls.iter().filter_map(|url| url.to_file_path().ok()).collect());
}

pub fn launched_with(app: &tauri::AppHandle) {
    #[cfg(not(target_os = "macos"))]
    open(app, std::env::args_os().skip(1).map(std::path::PathBuf::from).collect());
    #[cfg(target_os = "macos")]
    let _ = app;
}

/// A page subscribing gets what was opened before it did, once; from then on
/// each document arrives as an event.
#[tauri::command]
pub fn documents_subscribe(state: tauri::State<DocumentsState>, subscribe: bool) -> Vec<Grant> {
    state.subscribed.store(subscribe, Ordering::SeqCst);
    std::mem::take(&mut *state.pending.lock().expect("documents mutex poisoned"))
}
