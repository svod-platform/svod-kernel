//! Роли, личность пользователя и разграничение доступа по видимости
//! и владельцу (концепция §7, §8.4).
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Аутентифицированный пользователь (личность + роль). Из cookie-сессии,
/// в будущем — из Keycloak (тот же тип на выходе слоя аутентификации).
#[derive(Debug, Clone)]
pub struct AuthUser {
    /// СТАБИЛЬНЫЙ идентификатор личности (актор для домена): id локального
    /// пользователя, oidc-sub или логин встроенного аккаунта. В отличие от `sub`
    /// (это логин) — не меняется при переименовании и уникален у источника.
    /// Для гостя пуст. Наружу (в `/users`, `/me`) НЕ отдаётся.
    pub uid: String,
    pub sub: String,
    pub name: String,
    pub role: Role,
    /// Модель ролей ЭТОГО приложения: какие роли есть и что каждая может.
    ///
    /// Раньше модель лежала в глобальном `OnceLock`, и `role.can(...)` молча
    /// спрашивал её у процесса — значит, два продукта в одном процессе делили
    /// чужие права. Теперь она попадает сюда один раз, при аутентификации, из
    /// реестра служб приложения.
    pub model: Option<std::sync::Arc<crate::authz::RoleModel>>,
}

impl AuthUser {
    /// Стабильный идентификатор личности (актор). Пуст у гостя.
    pub fn uid(&self) -> &str {
        &self.uid
    }

    /// Разрешена ли пользователю возможность (`admin`, `object.create`, …).
    pub fn can(&self, cap: &str) -> bool {
        self.model
            .as_ref()
            .is_some_and(|m| m.has_cap(self.role.key(), cap))
    }

    /// Посетитель без сессии.
    pub fn is_guest(&self) -> bool {
        match &self.model {
            Some(m) => self.role.key() == m.anonymous,
            None => true,
        }
    }

    /// Уровень допуска к содержимому (0 — роль неизвестна модели).
    pub fn clearance(&self) -> u8 {
        self.model
            .as_ref()
            .and_then(|m| m.role(self.role.key()))
            .map(|r| r.clearance)
            .unwrap_or(0)
    }

    /// Русская подпись роли (для журнала аудита).
    pub fn role_label(&self) -> &'static str {
        self.model
            .as_ref()
            .and_then(|m| m.role(self.role.key()))
            .map(|r| r.label_ru)
            .unwrap_or("")
    }

    /// Гость этого приложения (роль по модели, без сессии).
    pub fn guest(model: Option<std::sync::Arc<crate::authz::RoleModel>>) -> Self {
        let role = Role::new(model.as_ref().map(|m| m.anonymous).unwrap_or("guest"));
        AuthUser {
            uid: String::new(),
            sub: String::new(),
            name: "Гость".into(),
            role,
            model,
        }
    }
}

/// Роль — СТРОКОВЫЙ идентификатор из модели проекта (`author`, `moderator`, …).
/// Ядро состав ролей не перечисляет: его объявляет продукт (модель ролей в
/// реестре служб), а плагины спрашивают возможности, а не конкретные роли.
/// В JSON и БД — та же строка (`serde(transparent)`), контракт не меняется.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(transparent)]
pub struct Role(pub String);

impl Role {
    pub fn new(id: impl Into<String>) -> Self {
        Role(id.into())
    }
    /// Машинный идентификатор роли (для JWT/хранения/DTO).
    pub fn key(&self) -> &str {
        &self.0
    }
    /// Это конкретная роль?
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
                label_ru: "Редактор",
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
