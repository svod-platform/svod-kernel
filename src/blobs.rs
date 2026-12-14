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

use crate::error::{ApiResult, AppError};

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

/// Запись в перечне объектов хранилища.
///
/// Отдельно от [`BlobMeta`]: там сведения для ОТДАЧИ файла (тип, имя), здесь —
/// для УБОРКИ (сколько весит, когда положен). Смешивать их значило бы заставить
/// перечень тянуть content-type каждого объекта, а в S3 это отдельный запрос
/// на файл.
#[derive(Clone, Debug, PartialEq)]
pub struct BlobEntry {
    /// Ключ (путь) внутри хранилища.
    pub key: String,
    pub size: u64,
    /// Когда объект положен. `None` — хранилище не сообщает времени.
    pub modified: Option<jiff::Timestamp>,
}

#[async_trait]
pub trait BlobStore: Send + Sync {
    /// Перечислить объекты, чей ключ начинается с `prefix` (пустой — все).
    ///
    /// Нужен для уборки: файл, загруженный в описание задачи, живёт в
    /// хранилище, а единственная ссылка на него — текст, куда её вставили. Не
    /// сохранил текст — файл остался, и найти его без перечня нечем.
    ///
    /// По умолчанию — ОТКАЗ, а не пустой список. Пустой список неотличим от
    /// «в хранилище ничего нет», и уборщик молча решил бы, что убирать нечего,
    /// — худший исход для того, кто на него понадеялся.
    async fn list(&self, _prefix: &str) -> ApiResult<Vec<BlobEntry>> {
        Err(AppError::NotConfigured(
            "хранилище не умеет перечислять объекты".into(),
        ))
    }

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

/// Без явного имени реализация также обслуживает потребителей порта по умолчанию.
pub fn provide_backend(
    platform: &mut crate::platform::Platform,
    name: Option<String>,
    default_name: &'static str,
    store: std::sync::Arc<dyn BlobStore>,
) -> anyhow::Result<()> {
    if let Some(name) = name {
        platform.provide_named::<dyn BlobStore>(name, store)
    } else {
        platform.provide_named::<dyn BlobStore>(default_name, store.clone())?;
        platform.provide::<dyn BlobStore>(store);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Хранилище, не умеющее перечислять: реализует только обязательное.
    struct StoreWithoutListing;

    #[async_trait]
    impl BlobStore for StoreWithoutListing {
        async fn put_bytes(
            &self,
            _key: &str,
            _content_type: &str,
            _filename: Option<&str>,
            _bytes: Vec<u8>,
        ) -> ApiResult<BlobMeta> {
            unreachable!("тест не кладёт файлов")
        }
        async fn get_bytes(&self, _key: &str) -> ApiResult<Option<Vec<u8>>> {
            Ok(None)
        }
        async fn head(&self, _key: &str) -> ApiResult<Option<BlobMeta>> {
            Ok(None)
        }
        async fn delete(&self, _key: &str) -> ApiResult<bool> {
            Ok(false)
        }
    }

    /// Умолчание обязано ОТКАЗАТЬ. Вернуть пустой список нельзя: он неотличим
    /// от «в хранилище пусто», и уборщик решил бы, что сирот нет, — вместо
    /// того чтобы сказать, что перечислять он не умеет.
    #[tokio::test]
    async fn default_listing_returns_not_configured_instead_of_empty_results() {
        let ответ = StoreWithoutListing.list("").await;
        assert!(
            matches!(ответ, Err(AppError::NotConfigured(_))),
            "умолчание вернуло не отказ: {ответ:?}"
        );
    }
}
