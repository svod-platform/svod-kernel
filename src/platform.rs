//! Переходник платформы: реестр служб (фаза 6, шаг 2).
//!
//! Ядро НЕ знает портов конкретных плагинов. Трейт-порт объявляет тот, кому он
//! принадлежит (`ObjectRepo` — каталог, `UserRepo` — аутентификация, …), а
//! реализацию регистрирует хост при старте. Плагин достаёт нужное по типу.
//!
//! Раньше здесь был трейт-агрегат `Repo`, наследовавший все 13 портов: он
//! заставлял ядро знать домены всех плагинов и делал перенос портов
//! невозможным. Реестр эту связь разрывает — ядро оперирует только `TypeId`
//! и строковым именем порта из манифеста.
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::Arc;

/// Реестр служб: реализации портов, зарегистрированные хостом при старте.
///
/// Хранит `Arc<dyn Port>` под ключом `TypeId::of::<dyn Port>()`. Параллельно
/// ведёт список ИМЁН предоставленных портов — по ним манифест плагина
/// декларирует зависимости, а [`PluginRegistry`](crate::plugin::PluginRegistry)
/// проверяет их на старте.
#[derive(Default)]
pub struct Platform {
    services: HashMap<TypeId, Box<dyn Any + Send + Sync>>,
    provided: Vec<&'static str>,
}

impl Platform {
    pub fn new() -> Self {
        Self::default()
    }

    /// Зарегистрировать реализацию порта под его именем.
    ///
    /// Имя — то же, что плагины указывают в `requires`/`provides` манифеста;
    /// договорённость — константа `PORT` рядом с трейтом (напр.
    /// `ObjectRepo::PORT`), чтобы строка и тип не разъехались.
    pub fn provide<T: ?Sized + Send + Sync + 'static>(
        &mut self,
        name: &'static str,
        svc: Arc<T>,
    ) -> &mut Self {
        self.services.insert(TypeId::of::<T>(), Box::new(svc));
        self.provided.push(name);
        self
    }

    /// Реализация порта, если зарегистрирована.
    pub fn get<T: ?Sized + Send + Sync + 'static>(&self) -> Option<Arc<T>> {
        self.services
            .get(&TypeId::of::<T>())
            .and_then(|b| b.downcast_ref::<Arc<T>>())
            .cloned()
    }

    /// Реализация порта; паника с внятным текстом, если её нет.
    ///
    /// Вызывается при сборке контекста плагина — то есть на СТАРТЕ, а не в
    /// обработчике запроса: несобранная зависимость должна валить запуск, а не
    /// всплывать на проде. Дополнительно набор проверяется по манифесту.
    pub fn require<T: ?Sized + Send + Sync + 'static>(&self) -> Arc<T> {
        self.get::<T>().unwrap_or_else(|| {
            panic!(
                "порт {} не предоставлен: хост не зарегистрировал реализацию (есть: {})",
                std::any::type_name::<T>(),
                self.provided.join(", ")
            )
        })
    }

    /// Имена зарегистрированных портов (для проверки манифестов и `/config`).
    pub fn provided(&self) -> &[&'static str] {
        &self.provided
    }

    /// Предоставлен ли порт с таким именем.
    pub fn has(&self, name: &str) -> bool {
        self.provided.contains(&name)
    }
}

// ── Флаги запуска, которые видны интерфейсу ──────────────────────────────────

static DEMO_DATA: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// Отметить, что установка наполнена демонстрационными данными.
/// Интерфейс показывает по этому признаку подсказки для демо-режима.
pub fn set_demo_data(on: bool) {
    let _ = DEMO_DATA.set(on);
}

/// Демонстрационная ли это установка.
pub fn demo_data() -> bool {
    *DEMO_DATA.get().unwrap_or(&false)
}

static CURRENT: std::sync::OnceLock<crate::AppState> = std::sync::OnceLock::new();

/// Запомнить собранный реестр служб (один раз при старте).
///
/// Нужен кросс-каттингу, который живёт вне обработчиков и не получает состояние
/// через axum — например, рассылке уведомлений по событию.
pub fn set_current(p: crate::AppState) {
    let _ = CURRENT.set(p);
}

/// Реестр служб платформы, если он уже собран.
pub fn current() -> Option<crate::AppState> {
    CURRENT.get().cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    trait Greeter: Send + Sync {
        fn hi(&self) -> &'static str;
    }
    struct Ru;
    impl Greeter for Ru {
        fn hi(&self) -> &'static str {
            "привет"
        }
    }

    #[test]
    fn provides_and_resolves_by_type() {
        let mut p = Platform::new();
        p.provide::<dyn Greeter>("Greeter", Arc::new(Ru));
        assert_eq!(p.require::<dyn Greeter>().hi(), "привет");
        assert!(p.has("Greeter"));
    }

    #[test]
    fn missing_port_is_absent() {
        let p = Platform::new();
        assert!(p.get::<dyn Greeter>().is_none());
        assert!(!p.has("Greeter"));
    }
}
