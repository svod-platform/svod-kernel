//! Server build composition.
//!
//! The application supplies the plugin set, object schema and role model to the host at startup.
use crate::authz::RoleModel;
use crate::domain::schema::ObjectSchema;
use crate::plugin::Plugin;
use crate::storage::StorageMode;

pub trait Product: Send + Sync {
    /// Stable identifier (the value of the `PRODUCT` variable).
    fn id(&self) -> &'static str;

    /// Human-readable name for logs and the UI.
    fn name(&self) -> &'static str;

    /// Object field schema: types, fields, groups, required status, and translatability.
    fn schema(&self) -> ObjectSchema;

    /// Roles and capabilities available in the application.
    fn role_model(&self) -> RoleModel;

    /// How the build connects and prepares storage.
    fn storage_mode(&self) -> StorageMode;

    /// Plugin set: both shared platform components and the product's own domain.
    fn plugins(&self) -> Vec<Box<dyn Plugin>>;

    /// Wrap `/api/v1` in product layers (request filters applied over plugin routes). Paths inside
    /// the layers omit the `/api/v1` prefix. No layers by default.
    ///
    /// Define shared rules here for routes from multiple plugins, such as checking the token's
    /// scope.
    fn layer(&self, api: axum::Router, _state: &crate::AppState) -> axum::Router {
        api
    }
}

/// Build product catalog: the products the host can choose from.
pub struct Products(Vec<Box<dyn Product>>);

impl Products {
    pub fn new(products: Vec<Box<dyn Product>>) -> Self {
        Products(products)
    }

    /// Product by ID.
    pub fn find(&self, id: &str) -> Option<&dyn Product> {
        self.0.iter().find(|p| p.id() == id).map(|p| p.as_ref())
    }

    /// IDs of all products in the build (for the error message).
    pub fn ids(&self) -> Vec<&'static str> {
        self.0.iter().map(|p| p.id()).collect()
    }
}

/// Product information visible to the UI.
///
/// The version here is the product HOST version (its `CARGO_PKG_VERSION`), not the platform plugin
/// version. This matters: `/config` shows it to the user, and beta releases stamp the version from
/// the tag into the host manifest. When the endpoint returned `env!("CARGO_PKG_VERSION")` from its
/// own crate, the UI showed the plugin version—the image had one version label, while the
/// application reported another.
#[derive(Debug, Clone)]
pub struct ProductInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub version: &'static str,
}

crate::port!(ProductInfo, "ProductInfo");
