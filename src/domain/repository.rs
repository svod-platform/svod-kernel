//! Generic core ports.
//!
//! The catalog, authentication, and notification ports are defined by their respective modules.
use std::collections::HashMap;

use async_trait::async_trait;

use crate::error::ApiResult;

/// Sub-port: system settings (key/value).
#[async_trait]
pub trait SettingsRepo: Send + Sync {
    /// All system settings (key/value). Missing keys use domain defaults.
    async fn get_settings(&self) -> ApiResult<HashMap<String, String>>;
    /// Upsert a set of settings (by key).
    async fn put_settings(&self, kv: Vec<(String, String)>) -> ApiResult<()>;
}

crate::port!(dyn SettingsRepo, "SettingsRepo");
