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

/// Поток содержимого объекта.
///
/// Нужен там, где подписанные ссылки не годятся: если продукт решил, что файлы
/// отдаёт приложение (проверка прав, запись факта скачивания), то читать объект
/// целиком в память — значит держать столько памяти, сколько весит файл, на
/// каждого качающего. Поток снимает этот предел.
pub type BlobStream =
    std::pin::Pin<Box<dyn futures_core::Stream<Item = std::io::Result<bytes::Bytes>> + Send>>;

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

    /// Читать объект потоком.
    ///
    /// Реализация по умолчанию читает целиком и отдаёт одним куском: так
    /// существующие хранилища продолжают работать без правок, а вызывающий код
    /// уже написан по-новому. Хранилищу, которое умеет отдавать по частям
    /// (файловая система, S3), метод стоит переопределить — иначе выигрыша нет.
    async fn get_stream(&self, key: &str) -> ApiResult<Option<(BlobMeta, BlobStream)>> {
        let Some(meta) = self.head(key).await? else {
            return Ok(None);
        };
        let Some(bytes) = self.get_bytes(key).await? else {
            return Ok(None);
        };
        let chunk: std::io::Result<bytes::Bytes> = Ok(bytes::Bytes::from(bytes));
        let stream = futures_util::stream::once(async move { chunk });
        Ok(Some((meta, Box::pin(stream))))
    }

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

crate::port!(dyn BlobStore, "BlobStore");
