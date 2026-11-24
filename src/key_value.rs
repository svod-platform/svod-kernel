//! Контракт хранилища значений по ключу.

use std::num::NonZeroU64;

use async_trait::async_trait;

use crate::error::ApiResult;

#[async_trait]
pub trait KeyValueStore: Send + Sync {
    /// `None` означает отсутствующий или истёкший ключ. Сбой чтения даёт ошибку.
    async fn get(&self, key: &str) -> ApiResult<Option<Vec<u8>>>;

    /// Атомарно заменить значение и срок жизни. `None` снимает срок жизни.
    async fn set(&self, key: &str, value: &[u8], ttl_secs: Option<NonZeroU64>) -> ApiResult<()>;

    /// Возвращает `true`, если ключ существовал.
    async fn delete(&self, key: &str) -> ApiResult<bool>;
}

crate::port!(dyn KeyValueStore, "KeyValueStore");
