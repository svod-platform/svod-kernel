//! Storage handle: what the host passes to a plugin so it can provide its OWN port implementations.
//!
//! **What this fixes.** Previously, the product shell contained a single `PgRepo` type implementing
//! all thirteen ports for eight different plugins, plus a `FullStore` aggregate trait listing them
//! all. That meant adding a plugin with its own tables required editing a file in the host
//! belonging to SOMEONE ELSE — exactly the coupling the platform was created to eliminate. A
//! product that did not need MDM still carried its tables and queries.
//!
//! Now the host opens the storage and distributes a handle, while each plugin owns its tables,
//! records, queries, and port registrations.
//!
//! The core does NOT know which tables exist: `Storage` provides database access, not its schema.
use diesel_async::AsyncPgConnection;
use diesel_async::pooled_connection::deadpool::Pool;

use crate::error::AppError;

/// Postgres connection pool (shared by all plugins: one database, one pool).
pub type PgPool = Pool<AsyncPgConnection>;

/// Who wires up storage and applies its migrations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageMode {
    /// The host provides shared PostgreSQL or in-memory storage for development.
    HostManaged,
    /// Each plugin wires up its own storage and prepares it in its own format.
    PluginManaged,
}

/// Where this deployment's data lives.
///
/// The host chooses based on configuration; the plugin only specifies what should back its ports in
/// each case.
#[derive(Clone)]
pub enum Storage {
    /// Production storage. The host has already applied the product migrations.
    Postgres(PgPool),
    /// In-memory (demo and tests, single process). `seed_demo` controls whether to populate it with
    /// demo data; the plugin itself knows what counts as demo data.
    Memory { seed_demo: bool },
}

crate::port!(Storage, "HostStorage");

impl Storage {
    /// Pool, if the storage is relational.
    pub fn pool(&self) -> Option<&PgPool> {
        match self {
            Storage::Postgres(p) => Some(p),
            Storage::Memory { .. } => None,
        }
    }

    /// Whether to populate an empty store with demo data.
    pub fn seed_demo(&self) -> bool {
        matches!(self, Storage::Memory { seed_demo: true })
    }
}

/// Infrastructure error → application error. All port implementations need this, so it lives
/// alongside the handler rather than being copied into every plugin.
pub fn internal<E: std::fmt::Display>(e: E) -> AppError {
    AppError::Internal(e.to_string())
}

/// Enum → text column and back (`serde_plain`: bare value without quotes, as stored in the database
/// — `draft`, not `"draft"`).
pub fn enc<T: serde::Serialize>(v: &T) -> String {
    match try_enc(v) {
        Ok(text) => text,
        Err(error) => panic!("enum serialize: {error}"),
    }
}

pub fn try_enc<T: serde::Serialize>(v: &T) -> crate::error::ApiResult<String> {
    serde_plain::to_string(v).map_err(internal)
}

pub fn dec<T: serde::de::DeserializeOwned>(s: &str) -> crate::error::ApiResult<T> {
    serde_plain::from_str(s).map_err(|e| AppError::Internal(format!("decode «{s}»: {e}")))
}

/// Card translations → JSONB value and back. The `Translations` type is shared by the core, so its
/// column encoding is shared too; otherwise every plugin with bilingual fields would have to
/// reimplement the same thing.
pub fn trans_to_json(t: &crate::domain::models::Translations) -> serde_json::Value {
    serde_json::to_value(t).unwrap_or_else(|_| serde_json::json!({}))
}

pub fn json_to_trans(v: &serde_json::Value) -> crate::domain::models::Translations {
    serde_json::from_value(v.clone()).unwrap_or_default()
}
