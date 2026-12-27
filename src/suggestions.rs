//! Suggestions based on stored values.
//!
//! Catalogs show not only created records, but also values actually found in cards (departments,
//! owners). The catalog, as object owner, knows where to get them; the catalog plugin does not. So
//! this defines the contract, and the application registers the source at startup.
//!
//! Previously, catalogs called the object port directly; the shared storage aggregate hid the
//! coupling.

/// “From the field” values for a catalog type: values already found in the data.
///
/// Core contract; the data owner is the source (here, the card catalog). Previously, the provider
/// lived in a global `OnceLock`, with all the consequences that has for two applications in one
/// process.
#[async_trait::async_trait]
pub trait Suggestions: Send + Sync {
    async fn values(&self, kind: &str) -> Vec<String>;
}

/// Application suggestions (empty if no source is registered).
pub async fn values(p: &crate::AppState, kind: &str) -> Vec<String> {
    match p.get::<dyn Suggestions>() {
        Some(s) => s.values(kind).await,
        None => Vec::new(),
    }
}

crate::port!(dyn Suggestions, "Suggestions");
