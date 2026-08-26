//! Порт кэша: плагин объявляет, ЧТО стоит кэшировать, а есть ли чем — решает
//! сборка продукта.
//!
//! Зачем контракт в ядре. Кэш нужен не всем и не везде: пока экземпляр
//! приложения один, память процесса дешевле и быстрее сети. Но плагин не должен
//! знать, сколько экземпляров у продукта, — иначе решение о разворачивании
//! протекает в код, который его не принимает.
//!
//! Поэтому: плагин просто зовёт [`cached`]. Реализация подключена — значение
//! ляжет в кэш; не подключена — функция посчитает и вернёт, как будто никакого
//! кэша нет. Ни ветвлений у вызывающего, ни зависимости на redis у того, кому
//! он не нужен.
//!
//! Чего здесь НЕТ намеренно: инвалидации по тегам, блокировок против
//! одновременного пересчёта, счётчиков попаданий. Это добавляется, когда
//! появится случай, который без них ломается, — а не потому что бывает у других.
use async_trait::async_trait;

use crate::error::ApiResult;

#[async_trait]
pub trait Cache: Send + Sync {
    /// Значение по ключу. `None` — нет или протухло.
    async fn get(&self, key: &str) -> ApiResult<Option<Vec<u8>>>;

    /// Положить со сроком жизни. Срок обязателен: кэш без срока — это база
    /// данных, в которой никто не признаётся.
    async fn set(&self, key: &str, value: &[u8], ttl_secs: u64) -> ApiResult<()>;

    /// Убрать ключ (например, после изменения объекта).
    async fn delete(&self, key: &str) -> ApiResult<()>;
}

crate::port!(dyn Cache, "Cache");

/// Посчитать значение или взять из кэша, если кэш подключён.
///
/// Ошибки кэша НЕ роняют запрос: сеть до redis отвалилась — считаем сами и
/// работаем дальше. Кэш ускоряет, а не решает, отвечать ли пользователю.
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
        tracing::warn!("кэш не записан ({key}): {e}");
    }
    Ok(value)
}
