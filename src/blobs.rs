//! Порт файлового хранилища (фаза 6, шаг 5).
//!
//! Реестру ИИ он не нужен — там артефакты это ссылки. Репозиторию
//! исследовательских данных нужен: файлы наборов данных, документация, полные
//! тексты. Поэтому в ядре только КОНТРАКТ, а реализацию (локальная ФС, MinIO/S3)
//! подключает проект.
//!
//! **Про большие файлы.** Наборы данных бывают гигабайтными, и гонять их через
//! сервис в `Vec<u8>` — ошибка проектирования. Поэтому основной путь —
//! «подписанные ссылки»: клиент заливает и скачивает НАПРЯМУЮ в хранилище, сервис
//! только выдаёт временный URL. Байтовые методы остаются для мелочи (превью,
//! служебные файлы) и для реализаций без подписи — тогда `presign_*` вернёт
//! `None`, и вызывающий сам решит, отдавать ли файл через себя.
use async_trait::async_trait;

use crate::error::ApiResult;

/// Имя порта для манифестов плагинов и реестра служб.
pub const BLOB_STORE: &str = "BlobStore";

/// Сведения об объекте хранилища.
#[derive(Clone, Debug, PartialEq)]
pub struct BlobMeta {
    /// Ключ (путь) внутри хранилища.
    pub key: String,
    pub size: u64,
    pub content_type: String,
    /// Исходное имя файла, если известно (для заголовка при отдаче).
    pub filename: Option<String>,
}

#[async_trait]
pub trait BlobStore: Send + Sync {
    /// Положить небольшой объект целиком.
    async fn put_bytes(
        &self,
        key: &str,
        content_type: &str,
        filename: Option<&str>,
        bytes: Vec<u8>,
    ) -> ApiResult<BlobMeta>;

    /// Прочитать объект целиком (для мелких; большие — через `presign_get`).
    async fn get_bytes(&self, key: &str) -> ApiResult<Option<Vec<u8>>>;

    /// Сведения об объекте без чтения содержимого.
    async fn head(&self, key: &str) -> ApiResult<Option<BlobMeta>>;

    /// Удалить объект. `true` — если был.
    async fn delete(&self, key: &str) -> ApiResult<bool>;

    /// Временная ссылка на ЗАГРУЗКУ напрямую в хранилище.
    /// `None` — реализация не умеет подпись (тогда заливаем через сервис).
    async fn presign_put(
        &self,
        _key: &str,
        _content_type: &str,
        _ttl_secs: u64,
    ) -> ApiResult<Option<String>> {
        Ok(None)
    }

    /// Временная ссылка на СКАЧИВАНИЕ напрямую из хранилища.
    async fn presign_get(&self, _key: &str, _ttl_secs: u64) -> ApiResult<Option<String>> {
        Ok(None)
    }
}
