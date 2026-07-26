//! Роли, личность пользователя и разграничение доступа по видимости
//! и владельцу (концепция §7, §8.4).
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Аутентифицированный пользователь (личность + роль). Из cookie-сессии,
/// в будущем — из Keycloak (тот же тип на выходе слоя аутентификации).
#[derive(Debug, Clone)]
pub struct AuthUser {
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
    /// Разрешена ли пользователю возможность (`admin`, `object.create`, …).
    pub fn can(&self, cap: &str) -> bool {
        self.model
            .as_ref()
            .and_then(|m| m.role(self.role.key()))
            .is_some_and(|r| r.caps.contains(&cap))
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
            sub: String::new(),
            name: "Гость".into(),
            role,
            model,
        }
    }
}

/// Роль — СТРОКОВЫЙ идентификатор из модели проекта (`author`, `moderator`, …).
/// Ядро состав ролей не перечисляет: его объявляет проект (`authz::set_model`),
/// а плагины спрашивают возможности, а не конкретные роли. В JSON и БД — та же
/// строка, что и раньше (`serde(transparent)`), поэтому контракт не меняется.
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
