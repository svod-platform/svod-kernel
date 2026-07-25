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
    /// Разрешена ли роли возможность (`admin`, `object.create`, …).
    pub fn can(&self, cap: &str) -> bool {
        crate::authz::has_cap(&self.0, cap)
    }
    /// Уровень допуска к содержимому.
    pub fn clearance(&self) -> u8 {
        crate::authz::clearance(&self.0)
    }
    /// Русская подпись для журнала аудита.
    pub fn label(&self) -> &'static str {
        crate::authz::label(&self.0)
    }
    /// Посетитель без сессии.
    pub fn is_guest(&self) -> bool {
        self.0 == crate::authz::anonymous()
    }
}

impl std::fmt::Display for Role {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
