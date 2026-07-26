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

/// Порт платформы: тип службы и её имя — ОДНО объявление.
///
/// Раньше порт учитывался дважды: реализация клалась по типу
/// (`provide::<dyn UserRepo>`), а имя передавалось отдельной строкой и
/// повторялось в манифесте. Разъехаться они могли молча — и уже начали: среди
/// констант в манифесте входа завёлся строковый литерал. Теперь имя выводится
/// из типа, и «объявил одно, зарегистрировал другое» не компилируется.
pub trait Port: Send + Sync + 'static {
    /// Имя порта: попадает и в реестр, и в манифесты плагинов.
    const NAME: &'static str;
}

/// Объявить тип портом платформы: `port!(dyn UserRepo, "UserRepo");`
#[macro_export]
macro_rules! port {
    ($t:ty, $name:literal) => {
        impl $crate::platform::Port for $t {
            const NAME: &'static str = $name;
        }
    };
}

impl Platform {
    pub fn new() -> Self {
        Self::default()
    }

    /// Зарегистрировать реализацию порта. Имя берётся у типа (`Port::NAME`).
    pub fn provide<T: ?Sized + Port>(&mut self, svc: Arc<T>) -> &mut Self {
        self.services.insert(TypeId::of::<T>(), Box::new(svc));
        self.provided.push(T::NAME);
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

// ── Факты запуска, которые спрашивают плагины и интерфейс ────────────────────

/// Факты об установке: то, что верно для всего запуска и что может спросить
/// ЛЮБОЙ плагин.
///
/// Раньше это жило в конфигурации хоста, и плагину приходилось получать нужные
/// поля параметрами — то есть оболочка знала, кому что важно (экран первичной
/// настройки требовал от неё десять аргументов). Теперь плагин спрашивает сам.
#[derive(Debug, Clone, Copy, Default)]
pub struct Install {
    /// Прод-режим (`PROD_MODE=true`): строгие инварианты, без демо-заглушек.
    pub prod_mode: bool,
    /// Демонстрационная установка — наполнять ли стартовыми данными.
    pub demo_data: bool,
    /// Данные лежат в общей базе (а не в памяти процесса).
    pub database: bool,
    /// CORS ограничен явным списком origin'ов.
    pub cors_locked: bool,
}

/// Состав включённых плагинов — для `/config` и проверок «а этот включён?».
///
/// Служба, а не глобал: два приложения в одном процессе собираются из разных
/// наборов плагинов, и общий список сделал бы ответ `/config` враньём для
/// одного из них.
#[derive(Debug, Clone, Default)]
pub struct EnabledPlugins(pub Vec<String>);

impl Platform {
    /// Факты установки (значения по умолчанию, если продукт их не положил).
    pub fn install(&self) -> Install {
        self.get::<Install>().map(|i| *i).unwrap_or_default()
    }

    /// Демонстрационная ли это установка.
    pub fn demo_data(&self) -> bool {
        self.install().demo_data
    }

    /// Прод-режим установки.
    pub fn prod_mode(&self) -> bool {
        self.install().prod_mode
    }

    /// Включённые плагины.
    pub fn enabled_plugins(&self) -> Vec<String> {
        self.get::<EnabledPlugins>()
            .map(|p| p.0.clone())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    trait Greeter: Send + Sync {
        fn hi(&self) -> &'static str;
    }
    // Имя порта объявляется рядом с типом — второго источника истины нет.
    crate::port!(dyn Greeter, "Greeter");

    struct Ru;
    impl Greeter for Ru {
        fn hi(&self) -> &'static str {
            "привет"
        }
    }

    #[test]
    fn port_name_comes_from_the_type() {
        // Имя в реестре — то же, что объявлено у типа: разъехаться нечему.
        assert_eq!(<dyn Greeter as Port>::NAME, "Greeter");
        let mut p = Platform::new();
        p.provide::<dyn Greeter>(Arc::new(Ru));
        assert_eq!(p.provided(), [<dyn Greeter as Port>::NAME]);
    }

    #[test]
    fn provides_and_resolves_by_type() {
        let mut p = Platform::new();
        p.provide::<dyn Greeter>(Arc::new(Ru));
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

crate::port!(Install, "Install");
crate::port!(EnabledPlugins, "EnabledPlugins");
