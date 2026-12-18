//! Chain Core — see /docs/ARCHITECTURE.md.
//! Coordinates capability calls, normalizes errors, and routes to the
//! native adapter for the current platform. No Tauri or native types are
//! allowed to leak back into the Chain SDK across this boundary.

pub mod agent_server;
pub mod attention;
#[cfg(feature = "audio-recorder")]
pub mod audio_recorder;
pub mod browser;
pub mod browser_view;
pub mod clipboard;
pub mod credentials;
pub mod dev_launch;
pub mod dev_trace;
#[cfg(feature = "embeddings")]
pub mod embeddings;
pub mod files;
pub mod folders;
pub mod http;
pub mod keep_awake;
pub mod media_tools;
#[cfg(any(feature = "audio-recorder", feature = "speech"))]
pub mod m4a;
#[cfg(feature = "audio-recorder")]
mod microphone_processor;
pub mod models;
pub mod packages;
pub mod page_zoom;
pub mod pdf;
pub mod platform;
pub mod ports;
pub mod process_runner;
pub mod process_tree;
#[cfg(feature = "audio-recorder")]
mod recorder_tracks;
#[cfg(feature = "share")]
pub mod share;
#[cfg(feature = "speech")]
pub mod sherpa;
#[cfg(feature = "speech")]
mod sound;
#[cfg(feature = "speech")]
pub mod speech;
#[cfg(feature = "sql-server")]
pub mod sql_server;
pub mod storage;
pub mod terminal;
pub mod updates;
#[cfg(feature = "vision")]
pub mod vision;
pub mod window;
