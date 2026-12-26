//! Roles and capabilities.
//!
//! The application defines role identifiers, their capabilities, and access levels in
//! [`Product::role_model`](crate::product::Product::role_model). Plugins check capabilities through
//! [`AuthUser::can`](crate::domain::access::AuthUser::can).

/// Capabilities shared by every project on the platform.
pub mod caps {
    /// Platform administration: settings, accounts, integrations, and reference data.
    pub const ADMIN: &str = "admin";
}

/// Role description: identifier, labels, capabilities, and access level.
#[derive(Clone, Debug)]
pub struct RoleDef {
    /// Machine identifier, also used in JWTs and DTOs (`author`, `moderator`, …).
    pub id: &'static str,
    pub label_ru: &'static str,
    pub label_en: &'static str,
    /// What the role is allowed to do (`admin`, `object.create`, …).
    pub caps: &'static [&'static str],
    /// Access level for content: higher means more is visible. The project defines the scale; the
    /// catalog compares it with its own visibility scale.
    pub clearance: u8,
}

/// Project role model.
#[derive(Clone, Debug)]
pub struct RoleModel {
    pub roles: Vec<RoleDef>,
    /// Role for unauthenticated visitors.
    pub anonymous: &'static str,
    /// Default role for a new user.
    pub default: &'static str,
}

impl RoleModel {
    pub fn role(&self, id: &str) -> Option<&RoleDef> {
        self.roles.iter().find(|r| r.id == id)
    }

    /// Whether the role has this capability.
    pub fn has_cap(&self, role_id: &str, cap: &str) -> bool {
        self.role(role_id).is_some_and(|r| r.caps.contains(&cap))
    }

    /// Whether the role is known to the model and can be assigned (guest cannot be assigned).
    pub fn assignable(&self, role_id: &str) -> bool {
        role_id != self.anonymous && self.role(role_id).is_some()
    }
}

crate::port!(RoleModel, "RoleModel");
