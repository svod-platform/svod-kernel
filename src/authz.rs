//! Роли и возможности (фаза 6, шаг 6).
//!
//! Раньше роли были жёстким перечислением в ядре: `Guest`/`Reader`/`Author`/
//! `Moderator`/`Admin`. Это ровно тот случай, из-за которого новый проект правит
//! общий код: у Репозитория данных роли другие, а депонент — вообще отдельная
//! сущность, а не роль.
//!
//! Теперь ядро знает только МЕХАНИЗМ: роль — строковый идентификатор, у роли есть
//! набор ВОЗМОЖНОСТЕЙ (строк) и уровень допуска. Состав ролей объявляет проект
//! ([`set_model`] при старте), а плагины спрашивают не «ты админ?», а «тебе можно
//! модерировать?» — и не знают, какие роли существуют.
use std::sync::OnceLock;

/// Возможности, общие для любого проекта платформы.
pub mod caps {
    /// Администрирование платформы: настройки, учётки, интеграции, справочники.
    pub const ADMIN: &str = "admin";
}

/// Описание роли: идентификатор, метки, возможности, уровень допуска.
#[derive(Clone, Debug)]
pub struct RoleDef {
    /// Машинный идентификатор — он же едет в JWT и DTO (`author`, `moderator`, …).
    pub id: &'static str,
    pub label_ru: &'static str,
    pub label_en: &'static str,
    /// Что роли разрешено (`admin`, `object.create`, …).
    pub caps: &'static [&'static str],
    /// Уровень допуска к содержимому: больше — видно больше. Смысл шкалы задаёт
    /// проект; каталог сравнивает её со своей шкалой видимости.
    pub clearance: u8,
}

/// Модель ролей проекта.
#[derive(Clone, Debug)]
pub struct RoleModel {
    pub roles: Vec<RoleDef>,
    /// Роль неаутентифицированного посетителя.
    pub anonymous: &'static str,
    /// Роль по умолчанию для нового пользователя.
    pub default: &'static str,
}

impl RoleModel {
    pub fn role(&self, id: &str) -> Option<&RoleDef> {
        self.roles.iter().find(|r| r.id == id)
    }
}

static MODEL: OnceLock<RoleModel> = OnceLock::new();

/// Зарегистрировать модель ролей проекта (один раз при старте).
pub fn set_model(m: RoleModel) {
    let _ = MODEL.set(m);
}

/// Модель ролей проекта, если задана.
pub fn model() -> Option<&'static RoleModel> {
    MODEL.get()
}

/// Разрешена ли роли эта возможность.
pub fn has_cap(role_id: &str, cap: &str) -> bool {
    model()
        .and_then(|m| m.role(role_id))
        .is_some_and(|r| r.caps.contains(&cap))
}

/// Уровень допуска роли (0 — если роль неизвестна).
pub fn clearance(role_id: &str) -> u8 {
    model()
        .and_then(|m| m.role(role_id))
        .map(|r| r.clearance)
        .unwrap_or(0)
}

/// Человекочитаемая метка роли (для аудита и интерфейса).
pub fn label(role_id: &str) -> &'static str {
    model()
        .and_then(|m| m.role(role_id))
        .map(|r| r.label_ru)
        .unwrap_or("")
}

/// Идентификатор роли посетителя без сессии.
pub fn anonymous() -> &'static str {
    model().map(|m| m.anonymous).unwrap_or("guest")
}

/// Идентификатор роли по умолчанию.
pub fn default_role() -> &'static str {
    model().map(|m| m.default).unwrap_or("reader")
}
