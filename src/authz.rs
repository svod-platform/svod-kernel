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

impl RoleModel {
    /// Разрешена ли роли эта возможность.
    pub fn has_cap(&self, role_id: &str, cap: &str) -> bool {
        self.role(role_id).is_some_and(|r| r.caps.contains(&cap))
    }

    /// Известна ли роль модели и назначаема ли она (гость — не назначается).
    pub fn assignable(&self, role_id: &str) -> bool {
        role_id != self.anonymous && self.role(role_id).is_some()
    }
}

crate::port!(RoleModel, "RoleModel");
