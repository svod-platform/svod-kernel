//! Contract for key-value storage.

use std::num::NonZeroU64;

use async_trait::async_trait;

use crate::error::ApiResult;

#[async_trait]
pub trait KeyValueStore: Send + Sync {
    /// `None` means the key is missing or expired. A read failure returns an error.
    async fn get(&self, key: &str) -> ApiResult<Option<Vec<u8>>>;

    /// Atomically replace the value and its TTL. `None` removes the TTL.
    async fn set(&self, key: &str, value: &[u8], ttl_secs: Option<NonZeroU64>) -> ApiResult<()>;

    /// Returns `true` if the key existed.
    async fn delete(&self, key: &str) -> ApiResult<bool>;
}

crate::port!(dyn KeyValueStore, "KeyValueStore");
