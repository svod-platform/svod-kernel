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
use std::collections::hash_map::Entry;
use std::sync::Arc;

use crate::authorship::Authorship;

type Services = HashMap<TypeId, Box<dyn Any + Send + Sync>>;

/// Реестр служб: реализации портов, зарегистрированные хостом при старте.
///
/// Хранит `Arc<dyn Port>` под ключом `TypeId::of::<dyn Port>()`. Параллельно
/// ведёт список ИМЁН предоставленных портов — по ним манифест плагина
/// декларирует зависимости, а [`PluginRegistry`](crate::plugin::PluginRegistry)
/// проверяет их на старте.
#[derive(Default)]
pub struct Platform {
    services: Services,
    named_services: HashMap<String, Services>,
    authorship: Vec<Arc<dyn Authorship>>,
    provided: Vec<&'static str>,
    readiness_probes: Vec<Arc<dyn ReadinessProbe>>,
}

/// Проверка обязательной зависимости. Хост ограничивает время ожидания.
#[async_trait::async_trait]
pub trait ReadinessProbe: Send + Sync {
    async fn is_ready(&self) -> bool;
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

    pub fn add_readiness_probe(&mut self, probe: Arc<dyn ReadinessProbe>) {
        self.readiness_probes.push(probe);
    }

    pub fn readiness_probes(&self) -> &[Arc<dyn ReadinessProbe>] {
        &self.readiness_probes
    }

    /// Зарегистрировать реализацию порта. Имя берётся у типа (`Port::NAME`).
    pub fn provide<T: ?Sized + Port>(&mut self, svc: Arc<T>) -> &mut Self {
        Self::record_authorship(&mut self.authorship, &svc);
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

    /// Зарегистрировать именованную реализацию. Имя должно оставаться
    /// стабильным, если оно уже записано в ссылках на данные.
    pub fn provide_named<T: ?Sized + Port>(
        &mut self,
        name: impl Into<String>,
        svc: Arc<T>,
    ) -> anyhow::Result<()> {
        let name = name.into();
        anyhow::ensure!(
            !name.trim().is_empty(),
            "имя реализации порта «{}» пустое",
            T::NAME
        );
        match self
            .named_services
            .entry(name.clone())
            .or_default()
            .entry(TypeId::of::<T>())
        {
            Entry::Vacant(entry) => {
                Self::record_authorship(&mut self.authorship, &svc);
                entry.insert(Box::new(svc));
                Ok(())
            }
            Entry::Occupied(_) => anyhow::bail!(
                "реализация «{name}» порта «{}» уже зарегистрирована",
                T::NAME
            ),
        }
    }

    fn record_authorship<T: ?Sized + Port>(providers: &mut Vec<Arc<dyn Authorship>>, svc: &Arc<T>) {
        if let Some(svc) = (svc as &dyn Any).downcast_ref::<Arc<dyn Authorship>>() {
            providers.push(Arc::clone(svc));
        }
    }

    pub(crate) fn authorship_providers(&self) -> &[Arc<dyn Authorship>] {
        &self.authorship
    }

    /// Получить конкретную реализацию по имени из сохранённой ссылки.
    pub fn get_named<T: ?Sized + Port>(&self, name: &str) -> Option<Arc<T>> {
        self.named_services
            .get(name)?
            .get(&TypeId::of::<T>())?
            .downcast_ref::<Arc<T>>()
            .cloned()
    }

    /// Выбрать реализацию для новой записи в порядке предпочтения.
    /// Возвращает имя для сохранения вместе с ключом записи.
    pub fn select_named<'a, T: ?Sized + Port>(
        &self,
        candidates: &[&'a str],
    ) -> Option<(&'a str, Arc<T>)> {
        candidates
            .iter()
            .find_map(|&name| self.get_named::<T>(name).map(|svc| (name, svc)))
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
    /// Хост предоставил общий пул PostgreSQL.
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
    fn replacing_an_ordinary_port_drops_the_old_provider() {
        let mut p = Platform::new();
        let first: Arc<dyn Greeter> = Arc::new(Ru);
        let old = Arc::downgrade(&first);
        p.provide(first);
        p.provide::<dyn Greeter>(Arc::new(Ru));
        assert!(old.upgrade().is_none());
    }

    #[test]
    fn missing_port_is_absent() {
        let p = Platform::new();
        assert!(p.get::<dyn Greeter>().is_none());
        assert!(!p.has("Greeter"));
    }

    #[test]
    fn named_choice_keeps_identity_after_preference_changes() -> anyhow::Result<()> {
        struct En;
        impl Greeter for En {
            fn hi(&self) -> &'static str {
                "hello"
            }
        }

        let mut p = Platform::new();
        p.provide_named::<dyn Greeter>("ru", Arc::new(Ru))?;
        p.provide_named::<dyn Greeter>("en", Arc::new(En))?;
        assert!(p.get::<dyn Greeter>().is_none());
        assert!(!p.has("Greeter"));
        assert!(p.get_named::<dyn Greeter>("missing").is_none());
        assert!(p.provide_named::<dyn Greeter>("ru", Arc::new(En)).is_err());

        let (saved_name, first) = p
            .select_named::<dyn Greeter>(&["missing", "ru", "en"])
            .ok_or_else(|| anyhow::anyhow!("no Russian greeter"))?;
        assert_eq!((saved_name, first.hi()), ("ru", "привет"));
        let (new_name, new) = p
            .select_named::<dyn Greeter>(&["en", "ru"])
            .ok_or_else(|| anyhow::anyhow!("no English greeter"))?;
        assert_eq!((new_name, new.hi()), ("en", "hello"));
        assert_eq!(
            p.get_named::<dyn Greeter>(saved_name).map(|g| g.hi()),
            Some("привет")
        );
        Ok(())
    }
}

crate::port!(Install, "Install");
crate::port!(EnabledPlugins, "EnabledPlugins");
