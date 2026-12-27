//! `svod-kernel` is the platform kernel.
//!
//! Contains domain models and the storage port (`domain`), common API errors (`error`), the event
//! bus (`events`), session authentication (`session`: current-user extractor, JWT cookie
//! encoding/decoding), link checking (`linkcheck`), and the plugin system (`plugin`: `Plugin`
//! trait, registry). The application and plugins use the shared kernel without depending on the
//! HTTP layer.
use std::sync::Arc;

pub mod authorship;
pub mod authz;
/// Kernel version, checked against plugin manifests (`PluginManifest::kernel`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod blobs;
pub mod cache;
pub mod config;
pub mod datetime;
pub mod diagnostics;
pub mod dictionaries;
pub mod directory;
pub mod domain;
pub mod error;
pub mod events;
pub mod extract;
pub mod jobs;
pub mod key_value;
pub mod linkcheck;
pub mod mailer;
pub mod migrations;
pub mod platform;
pub mod plugin;
pub mod product;
pub mod runtime;
pub mod search;
pub mod session;
pub mod settings_snapshot;
pub mod storage;
pub mod suggestions;
pub mod telemetry;

/// Application state for axum: the platform service registry.
///
/// A module gets its ports through `Platform::require` and builds context for `FromRef`.
pub type AppState = Arc<platform::Platform>;
