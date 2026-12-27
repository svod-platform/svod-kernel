//! File storage contract. The application provides the implementation.
//!
//! For large files, `presign_*` returns a temporary URL so the client can send data directly to
//! storage. If the method returns `None`, the caller chooses another transfer method. Byte-based
//! methods are suitable for small files.
use async_trait::async_trait;

use crate::error::{ApiResult, AppError};

/// Stream of an object's contents.
///
/// Needed when signed links are unsuitable: if the product decides that the application serves
/// files (to check permissions or log downloads), reading an entire object into memory means using
/// as much memory as the file size for each downloader. Streaming removes this limit.
pub type BlobStream =
    std::pin::Pin<Box<dyn futures_core::Stream<Item = std::io::Result<bytes::Bytes>> + Send>>;

/// Storage object details.
#[derive(Clone, Debug, PartialEq)]
pub struct BlobMeta {
    /// Key (path) within the storage.
    pub key: String,
    pub size: u64,
    pub content_type: String,
    /// Original file name, if known (for the response header).
    pub filename: Option<String>,
}

/// Entry in a listing of storage objects.
///
/// Separate from [`BlobMeta`]: that contains details for SERVING a file (type, name); this contains
/// details for CLEANUP (size, upload time). Combining them would force the listing to fetch each
/// object's content type, which requires a separate request per file in S3.
#[derive(Clone, Debug, PartialEq)]
pub struct BlobEntry {
    /// Key (path) within the storage.
    pub key: String,
    pub size: u64,
    /// When the object was uploaded. `None` means the storage does not report a timestamp.
    pub modified: Option<jiff::Timestamp>,
}

#[async_trait]
pub trait BlobStore: Send + Sync {
    /// List objects whose keys start with `prefix` (empty means all objects).
    ///
    /// Needed for cleanup: a file uploaded for a task description lives in storage, and its only
    /// reference is the text where it was inserted. If the text is not saved, the file remains, and
    /// without a listing there is no way to find it.
    ///
    /// By default, return DENIED, not an empty list. An empty list is indistinguishable from “there
    /// is nothing in storage,” so the cleanup process would silently conclude there is nothing to
    /// remove—the worst outcome for anyone relying on it.
    async fn list(&self, _prefix: &str) -> ApiResult<Vec<BlobEntry>> {
        Err(AppError::NotConfigured(
            "storage cannot list objects".into(),
        ))
    }

    /// Store a small object in one piece.
    async fn put_bytes(
        &self,
        key: &str,
        content_type: &str,
        filename: Option<&str>,
        bytes: Vec<u8>,
    ) -> ApiResult<BlobMeta>;

    /// Read an entire object (for small objects; use `presign_get` for large ones).
    async fn get_bytes(&self, key: &str) -> ApiResult<Option<Vec<u8>>>;

    /// Read an object as a stream.
    ///
    /// The default implementation reads the whole object and returns it in one chunk. This lets
    /// existing storage backends keep working without changes while callers use the new API.
    /// Backends that support chunked reads (filesystem, S3) should override this method; otherwise
    /// there is no benefit.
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

    /// Object details without reading its contents.
    async fn head(&self, key: &str) -> ApiResult<Option<BlobMeta>>;

    /// Delete an object. `true` if it existed.
    async fn delete(&self, key: &str) -> ApiResult<bool>;

    /// Temporary URL for direct UPLOAD to storage. `None` means the implementation cannot sign URLs
    /// (so the upload goes through the service).
    async fn presign_put(
        &self,
        _key: &str,
        _content_type: &str,
        _ttl_secs: u64,
    ) -> ApiResult<Option<String>> {
        Ok(None)
    }

    /// Temporary URL for direct DOWNLOAD from storage.
    async fn presign_get(&self, _key: &str, _ttl_secs: u64) -> ApiResult<Option<String>> {
        Ok(None)
    }
}

crate::port!(dyn BlobStore, "BlobStore");

/// Without an explicit name, the implementation also serves consumers of the default port.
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

    /// Storage backend that cannot list objects: implements only the required methods.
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
            unreachable!("test does not write files")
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

    /// The default must return DENIED. Returning an empty list is not an option: it is
    /// indistinguishable from “storage is empty,” so the cleanup process would conclude there are
    /// no orphans instead of reporting that it cannot list them.
    #[tokio::test]
    async fn default_listing_returns_not_configured_instead_of_empty_results() {
        let response = StoreWithoutListing.list("").await;
        assert!(
            matches!(response, Err(AppError::NotConfigured(_))),
            "expected a rejection, got {response:?}"
        );
    }
}
