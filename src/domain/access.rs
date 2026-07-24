//! Роли, личность пользователя и разграничение доступа по видимости
//! и владельцу (концепция §7, §8.4).
use crate::domain::models::{CardVersion, RegistryObject, VersionArtifact, Visibility};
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Неавторизованный посетитель — только публичные опубликованные сведения.
    Guest,
    Reader,
    Author,
    Moderator,
    Admin,
}

impl Role {
    /// Русская подпись для журнала аудита.
    pub fn label(self) -> &'static str {
        match self {
            Role::Guest => "Гость",
            Role::Reader => "Читатель",
            Role::Author => "Автор",
            Role::Moderator => "Модератор",
            Role::Admin => "Администратор",
        }
    }

    /// Машинный ключ роли (для JWT/хранения/DTO).
    pub fn key(self) -> &'static str {
        match self {
            Role::Guest => "guest",
            Role::Reader => "reader",
            Role::Author => "author",
            Role::Moderator => "moderator",
            Role::Admin => "admin",
        }
    }

    pub fn parse(s: &str) -> Option<Role> {
        match s.trim().to_ascii_lowercase().as_str() {
            "guest" | "гость" => Some(Role::Guest),
            "reader" | "читатель" => Some(Role::Reader),
            "author" | "автор" => Some(Role::Author),
            "moderator" | "модератор" => Some(Role::Moderator),
            "admin" | "administrator" | "администратор" => Some(Role::Admin),
            _ => None,
        }
    }

    fn clearance(self) -> u8 {
        match self {
            Role::Guest => 0,
            Role::Reader => 1,
            Role::Author => 2,
            Role::Moderator | Role::Admin => 3,
        }
    }

    pub fn is_guest(self) -> bool {
        matches!(self, Role::Guest)
    }

    pub fn can_create(self) -> bool {
        matches!(self, Role::Author | Role::Admin)
    }
}

fn visibility_rank(v: Visibility) -> u8 {
    match v {
        Visibility::Public => 0,
        Visibility::Authenticated => 1,
        Visibility::InternalRestricted => 2,
        Visibility::AuthorAdminOnly => 3,
    }
}

pub fn can_see(role: Role, v: Visibility) -> bool {
    role.clearance() >= visibility_rank(v)
}

/// Администратор/модератор видят рабочий контур целиком.
fn is_staff(role: Role) -> bool {
    matches!(role, Role::Moderator | Role::Admin)
}

/// Пользователь причастен к объекту как владелец: создатель любой версии,
/// либо одна из организационных ролей (владелец объекта / бизнес- / технический
/// владелец). Орг-роли пока хранятся отображаемым именем — матчим по `user.name`
/// (промежуточно, до привязки орг-ролей к учётным записям).
pub fn owns(obj: &RegistryObject, user: &AuthUser) -> bool {
    if user.role == Role::Guest {
        return false;
    }
    let by_name = |s: &str| !s.trim().is_empty() && s == user.name;
    // Владельческие поля версии объявляет схема продукта (`.owner()`): у реестра ИИ
    // это бизнес-/технический владелец, у другого продукта — свои. Ядро имён не знает.
    let owner_fields = crate::domain::schema::schema()
        .map(|s| s.owner_fields())
        .unwrap_or_default();
    obj.versions.iter().any(|v| v.created_by == user.sub)
        || by_name(&obj.owner)
        || obj.versions.iter().any(|v| {
            owner_fields
                .iter()
                .any(|f| v.get_field(f).as_str().is_some_and(by_name))
        })
}

/// «Полный» доступ к содержимому объекта: модератор/админ или владелец.
pub fn full_access(obj: &RegistryObject, user: &AuthUser) -> bool {
    is_staff(user.role) || owns(obj, user)
}

fn has_published_access(obj: &RegistryObject, user: &AuthUser) -> bool {
    obj.published_version()
        .map(|v| can_see(user.role, v.visibility))
        .unwrap_or(false)
}

/// Объект виден: модератор/админ — всё; иначе — есть доступная опубликованная
/// версия ИЛИ пользователь владелец (видит свои неопубликованные).
pub fn object_visible(obj: &RegistryObject, user: &AuthUser) -> bool {
    full_access(obj, user) || has_published_access(obj, user)
}

/// Версии, доступные пользователю: владельцу/модератору/админу — все;
/// прочим — только опубликованная (в пределах уровня видимости).
pub fn visible_versions(obj: &RegistryObject, user: &AuthUser) -> Vec<CardVersion> {
    if full_access(obj, user) {
        return obj.versions.clone();
    }
    match obj.published_version() {
        Some(v) if can_see(user.role, v.visibility) => vec![v.clone()],
        _ => vec![],
    }
}

/// Артефакты версии: при полном доступе — все; иначе — по уровню видимости.
pub fn visible_artifacts(v: &CardVersion, user: &AuthUser, full: bool) -> Vec<VersionArtifact> {
    if full {
        return v.artifacts.clone();
    }
    v.artifacts
        .iter()
        .filter(|a| can_see(user.role, a.visibility))
        .cloned()
        .collect()
}
