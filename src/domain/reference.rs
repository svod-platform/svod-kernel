//! Справочники-«конструктор»: два источника записей.
//! - **локальный** — наша БД (`reference_entries`), CRUD в админке (порт `Repo`);
//! - **внешний** — Keycloak directory / API ВШЭ, read-only, через провайдер за швом.
//!
//! Открытые справочники (подразделения, контуры, классы моделей) редактируемы;
//! системные перечисления (статусы, уровни видимости) фиксированы и сюда не входят.

/// Поддерживаемые виды открытых справочников.
pub const KINDS: &[&str] = &[
    "department",
    "campus",
    "position",
    "staff_category",
    "unit_group",
    "unit_kind",
    "deployment_zone",
    "model_class",
];

pub fn is_valid_kind(kind: &str) -> bool {
    KINDS.contains(&kind)
}

/// Провайдер внешнего источника (шов под Keycloak/API ВШЭ). Read-only.
/// Реализация — в `infrastructure`; провайдер-агностичный код выше по стеку.
pub trait ReferenceProvider: Send + Sync {
    /// Внешние записи для вида справочника (origin = External).
    fn external(&self, kind: &str) -> Vec<crate::domain::models::ReferenceEntry>;
}
