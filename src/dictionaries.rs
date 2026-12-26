//! Accept values for reference catalogs from external sources.
//!
//! The source provides values through this port and does not depend on the storage implementation.
use async_trait::async_trait;

use crate::error::ApiResult;

#[async_trait]
pub trait Dictionaries: Send + Sync {
    /// Whether this installation knows this kind of reference catalog.
    ///
    /// An unknown kind is not an error for the receiver: the party maintaining the catalogs decides
    /// which ones exist, and an external system may send anything.
    fn knows_kind(&self, kind: &str) -> bool;

    /// Which reference catalog a message type from the external system maps to.
    ///
    /// `None` means no mapping is declared, so the receiver decides what to do (usually by applying
    /// built-in rules). The mapping belongs to the installation, not the receiver's code: each
    /// product has its own set of catalogs.
    fn kind_for_source_type(&self, _source_type: &str) -> Option<String> {
        None
    }

    /// Accept or update an entry from an external source.
    ///
    /// `external_id` is the entry's identifier in the source system; it identifies the value if it
    /// is renamed.
    async fn upsert_external(
        &self,
        kind: &str,
        value: &str,
        label: &str,
        label_en: Option<String>,
        external_id: Option<String>,
        active: bool,
    ) -> ApiResult<()>;

    /// Delete an EXTERNAL entry by source identifier or by value. Does not affect local entries.
    /// `true` if anything was deleted.
    async fn delete_external(
        &self,
        kind: &str,
        external_id: Option<&str>,
        value: Option<&str>,
    ) -> ApiResult<bool>;
}

crate::port!(dyn Dictionaries, "Dictionaries");
