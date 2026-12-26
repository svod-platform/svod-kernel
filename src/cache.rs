//! Cache port: the plugin declares WHAT to cache; the product build decides whether a cache is
//! available.
//!
//! Why this contract belongs in core. Not every application needs a cache everywhere: while there
//! is only one application instance, process memory is cheaper and faster than the network. But a
//! plugin should not need to know how many instances the product has; otherwise deployment
//! decisions leak into code that does not make them.
//!
//! So the plugin simply calls [`cached`]. If an implementation is connected, the value goes into
//! the cache; otherwise, the function computes and returns it as if there were no cache. No
//! branching for the caller, and no Redis dependency for code that does not need it.
//!
//! Intentionally NOT included: tag-based invalidation, locks to prevent concurrent recomputation,
//! and hit counters. Add these when a real use case breaks without them, not just because other
//! systems have them.
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::error::{ApiResult, AppError};

#[async_trait]
pub trait Cache: Send + Sync {
    /// Value for a key. `None` means missing or expired.
    async fn get(&self, key: &str) -> ApiResult<Option<Vec<u8>>>;

    /// Store with a time-to-live. A TTL is required: a cache without one is a database no one
    /// admits to having.
    async fn set(&self, key: &str, value: &[u8], ttl_secs: u64) -> ApiResult<()>;

    /// Remove a key (for example, after an object changes).
    async fn delete(&self, key: &str) -> ApiResult<()>;
}

crate::port!(dyn Cache, "Cache");

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub connection: u32,
    pub user: u32,
    pub resource: u32,
    pub per_second: u32,
    pub queue: u32,
    #[schema(minimum = 1, maximum = 86400)]
    pub job_timeout_secs: u32,
    pub attempts: u32,
    pub timeout_ms: u32,
    pub failure_threshold: u32,
    pub cooldown_secs: u32,
    #[schema(max_length = 128)]
    pub resource_key: String,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connection: 8,
            user: 4,
            resource: 16,
            per_second: 50,
            queue: 16,
            job_timeout_secs: 86_400,
            attempts: 4,
            timeout_ms: 5_000,
            failure_threshold: 5,
            cooldown_secs: 30,
            resource_key: String::new(),
        }
    }
}

impl Limits {
    pub fn validate(&self) -> ApiResult<()> {
        if self.resource_key.len() > 128 || self.resource_key.chars().any(char::is_control) {
            return Err(AppError::BadRequest("Invalid resource key".into()));
        }
        for (field, value, min, max) in [
            ("connection", self.connection, 1, 10_000),
            ("user", self.user, 1, 10_000),
            ("resource", self.resource, 1, 10_000),
            ("per_second", self.per_second, 1, 1_000_000),
            ("queue", self.queue, 0, 10_000),
            ("job_timeout_secs", self.job_timeout_secs, 1, 86_400),
            ("attempts", self.attempts, 1, 100),
            ("timeout_ms", self.timeout_ms, 1, 60_000),
            ("failure_threshold", self.failure_threshold, 1, 10_000),
            ("cooldown_secs", self.cooldown_secs, 1, 86_400),
        ] {
            if !(min..=max).contains(&value) {
                return Err(AppError::BadRequest(format!(
                    "{field}: allowed value from {min} to {max}"
                )));
            }
        }
        Ok(())
    }
}

#[async_trait]
pub trait Quotas: Send + Sync {
    async fn limits(&self, connection: &str) -> ApiResult<Limits>;
    async fn set_limits(&self, connection: &str, limits: &Limits) -> ApiResult<()>;

    async fn acquire(
        &self,
        connection: &str,
        uid: &str,
        limits: &Limits,
    ) -> ApiResult<Box<dyn QuotaPermit>>;
}

crate::port!(dyn Quotas, "Quotas");

pub enum QuotaOutcome {
    Success,
    Failed,
    Throttled(u32),
    Ignored,
}

#[async_trait]
pub trait QuotaPermit: Send + Sync {
    async fn finish(self: Box<Self>, outcome: QuotaOutcome);
}

/// Compute a value or get it from the cache, if one is connected.
///
/// Cache errors do NOT fail the request: if the network connection to Redis goes down, compute the
/// value and continue. The cache speeds things up; it does not decide whether to respond to the
/// user.
pub async fn cached<T, F, Fut>(
    platform: &crate::AppState,
    key: &str,
    ttl_secs: u64,
    compute: F,
) -> ApiResult<T>
where
    T: serde::Serialize + serde::de::DeserializeOwned,
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = ApiResult<T>>,
{
    let cache = platform.get::<dyn Cache>();
    if let Some(c) = &cache
        && let Ok(Some(bytes)) = c.get(key).await
        && let Ok(v) = serde_json::from_slice(&bytes)
    {
        return Ok(v);
    }
    let value = compute().await?;
    if let Some(c) = &cache
        && let Ok(bytes) = serde_json::to_vec(&value)
        && let Err(e) = c.set(key, &bytes, ttl_secs).await
    {
        tracing::warn!("cache not written ({key}): {e}");
    }
    Ok(value)
}
