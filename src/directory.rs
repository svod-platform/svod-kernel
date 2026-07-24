//! Справочник учётных записей за швом (фаза 4, шаг 6).
//!
//! Плагинам каталога нужно знать «есть ли такой пользователь» и «как его зовут»
//! (выдача персонального доступа к объекту). Сам справочник — продуктовая тема:
//! встроенные аккаунты, локальные пользователи БД, директория MDM. Поэтому здесь
//! только МИНИМАЛЬНЫЙ контракт, а реализацию регистрирует продукт при старте
//! ([`set_provider`] в `app::build_app`). Не зарегистрирован — справочник пуст.
use std::sync::OnceLock;

/// Запись справочника: логин и отображаемое имя.
#[derive(Clone, Debug)]
pub struct DirectoryEntry {
    pub username: String,
    pub name: String,
}

static PROVIDER: OnceLock<fn() -> Vec<DirectoryEntry>> = OnceLock::new();

/// Зарегистрировать источник справочника (один раз при старте).
pub fn set_provider(f: fn() -> Vec<DirectoryEntry>) {
    let _ = PROVIDER.set(f);
}

/// Все известные учётки (пусто, если источник не зарегистрирован).
pub fn entries() -> Vec<DirectoryEntry> {
    PROVIDER.get().map(|f| f()).unwrap_or_default()
}

/// Отображаемое имя по логину; если не найден — сам логин.
pub fn name_of(username: &str) -> String {
    entries()
        .into_iter()
        .find(|u| u.username == username)
        .map(|u| u.name)
        .unwrap_or_else(|| username.to_string())
}

/// Есть ли такая учётка в справочнике.
pub fn contains(username: &str) -> bool {
    entries().iter().any(|u| u.username == username)
}
