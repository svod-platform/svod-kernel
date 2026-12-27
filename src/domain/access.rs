//! Roles, user identity, and access control by visibility and ownership (concepts §7, §8.4).
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Authenticated user (identity + role). From a cookie session; in the future, from Keycloak (the
/// authentication layer returns the same type).
#[derive(Debug, Clone)]
pub struct AuthUser {
    /// STABLE identity identifier (domain actor): local user ID, oidc-sub, or built-in account
    /// username. Unlike `sub` (which is a username), it does not change when renamed and is unique
    /// within its provider. Empty for a guest. NOT exposed externally (in `/users`, `/me`).
    pub uid: String,
    pub sub: String,
    pub name: String,
    pub role: Role,
    /// Role model from the application's service registry. Captured at authentication time so
    /// instances in the same process do not share permissions.
    pub model: Option<std::sync::Arc<crate::authz::RoleModel>>,
}

impl AuthUser {
    /// Stable identity identifier (actor). Empty for a guest.
    pub fn uid(&self) -> &str {
        &self.uid
    }

    /// Whether the user is allowed a capability (`admin`, `object.create`, …).
    pub fn can(&self, cap: &str) -> bool {
        self.model
            .as_ref()
            .is_some_and(|m| m.has_cap(self.role.key(), cap))
    }

    /// Visitor without a session.
    pub fn is_guest(&self) -> bool {
        match &self.model {
            Some(m) => self.role.key() == m.anonymous,
            None => true,
        }
    }

    /// Content access level (0 means the role is unknown to the model).
    pub fn clearance(&self) -> u8 {
        self.model
            .as_ref()
            .and_then(|m| m.role(self.role.key()))
            .map(|r| r.clearance)
            .unwrap_or(0)
    }

    /// Role label for the audit log.
    pub fn role_label(&self) -> &'static str {
        self.model
            .as_ref()
            .and_then(|m| m.role(self.role.key()))
            .map(|r| {
                if r.label_en.is_empty() {
                    r.id
                } else {
                    r.label_en
                }
            })
            .unwrap_or("")
    }

    /// Guest of this application (role from the model, no session).
    pub fn guest(model: Option<std::sync::Arc<crate::authz::RoleModel>>) -> Self {
        let role = Role::new(model.as_ref().map(|m| m.anonymous).unwrap_or("guest"));
        AuthUser {
            uid: String::new(),
            sub: String::new(),
            name: "Guest".into(),
            role,
            model,
        }
    }
}

/// Role is a STRING identifier from the application's model (`author`, `moderator`, …). The core
/// does not enumerate roles: the application declares them in the service registry's role model,
/// and plugins check capabilities rather than specific roles. In JSON and the database, it is the
/// same string (`serde(transparent)`); the contract does not change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(transparent)]
pub struct Role(pub String);

impl Role {
    pub fn new(id: impl Into<String>) -> Self {
        Role(id.into())
    }
    /// Machine-readable role identifier (for JWT/storage/DTO).
    pub fn key(&self) -> &str {
        &self.0
    }
    /// Is this a specific role?
    pub fn is(&self, id: &str) -> bool {
        self.0 == id
    }
}

impl std::fmt::Display for Role {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::authz::{RoleDef, RoleModel, caps};
    use std::sync::Arc;

    fn product(caps: &'static [&'static str]) -> Arc<RoleModel> {
        Arc::new(RoleModel {
            roles: vec![RoleDef {
                id: "editor",
                label_ru: "Editor",
                label_en: "Editor",
                caps,
                clearance: 2,
            }],
            anonymous: "visitor",
            default: "editor",
        })
    }

    #[test]
    fn same_role_uses_the_current_products_capabilities() -> serde_json::Result<()> {
        let mut user = AuthUser {
            uid: "42".into(),
            sub: "alice".into(),
            name: "Alice".into(),
            role: serde_json::from_str("\"editor\"")?,
            model: Some(product(&["object.create"])),
        };
        assert!(user.can("object.create"));
        assert!(!user.can(caps::ADMIN));
        assert_eq!(user.clearance(), 2);
        user.model = Some(product(&[caps::ADMIN]));
        assert!(user.can(caps::ADMIN));
        assert!(!user.can("object.create"));
        assert_eq!(serde_json::to_string(&user.role)?, "\"editor\"");
        user.role = Role::new("admin");
        assert!(!user.can(caps::ADMIN));
        assert_eq!(user.clearance(), 0);
        let guest = AuthUser::guest(user.model);
        assert!(guest.is_guest());
        assert!(guest.role.is("visitor"));
        assert!(!guest.can(caps::ADMIN));
        Ok(())
    }
}
