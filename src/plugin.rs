//! Плагинная система платформы (Phase 0).
//!
//! Плагин — это модуль/крейт, реализующий трейт [`Plugin`]: он вносит свои
//! HTTP-маршруты и пункты навигации, а хост (`app::build_app`) собирает роутер
//! из **включённых** плагинов. Включение/выключение — рантайм, через конфиг
//! (`PLUGINS_DISABLED`), без изменения кода; добавить НОВЫЙ плагин = пересборка
//! (компилируемая модель, как договорено).
//!
//! Пока плагины живут как внутрикрейтовые модули (`crate::plugins::*`). Границей
//! является именно трейт — физическое извлечение в отдельные крейты станет
//! механическим шагом, когда общее ядро (домен/шина/auth-сессия) переедет в
//! `airegistry-kernel`. OpenAPI и миграции в этот заход остаются
//! централизованными (агрегация из плагинов — следующий этап).
use std::collections::HashSet;

use axum::Router;

use crate::AppState;

/// Паспорт плагина: идентификатор, зависимости и включён ли по умолчанию.
#[derive(Clone, Debug)]
pub struct PluginDep {
    /// Идентификатор нужного плагина.
    pub id: &'static str,
    /// Диапазон его версий, с которыми этот плагин совместим.
    pub version: &'static str,
}

pub struct PluginManifest {
    /// Стабильный идентификатор (латиницей, kebab/snake) — по нему тумблер и `/config`.
    pub id: &'static str,
    /// Человекочитаемое имя (для логов/админки).
    pub name: &'static str,
    /// Своя версия плагина (`env!("CARGO_PKG_VERSION")`).
    ///
    /// Плагины версионируются НЕЗАВИСИМО: у каждого свой цикл, и продукт
    /// собирается из совместимых версий. Это же поле проверяется у зависимостей.
    pub version: &'static str,
    /// Требование к версии ядра — semver-диапазон (`">=0.1, <0.2"`).
    ///
    /// Ядро — контракт плагина: его несовместимое изменение должно ловиться на
    /// СТАРТЕ с внятным текстом, а не превращаться в странное поведение.
    pub kernel: &'static str,
    /// Плагины, без которых этот не работает, с диапазоном версий каждого.
    pub deps: &'static [PluginDep],
    /// Включён ли по умолчанию (если не выключен явно).
    pub default_enabled: bool,
    /// Порты, без которых плагин не работает: имена (`ObjectRepo`, `BlobStore`…).
    /// Проверяются на СТАРТЕ против реестра служб — несобранная зависимость
    /// валит запуск с внятным текстом, а не всплывает в проде.
    pub requires: &'static [&'static str],
    /// Порты и возможности, которые плагин предоставляет другим.
    pub provides: &'static [&'static str],
}

/// Вклад плагина в навигацию (метаданные пункта меню для фронта).
///
/// Фронт получает список включённых плагинов из `/config` и строит меню сам;
/// здесь — серверная декларация на случай server-driven навигации/аудита.
#[derive(Clone, Debug)]
pub struct NavContribution {
    /// Путь SPA (напр. `/notifications`).
    pub path: &'static str,
    /// Иконка (класс PrimeIcons).
    pub icon: &'static str,
    /// Ключ i18n подписи.
    pub label_key: &'static str,
    /// Группа меню (напр. `showcase`/`work`).
    pub group: &'static str,
    /// Минимальная роль для показа (`None` — любому авторизованному).
    pub requires_role: Option<&'static str>,
}

/// Контракт плагина платформы.
#[async_trait::async_trait]
pub trait Plugin: Send + Sync {
    /// Паспорт плагина.
    fn manifest(&self) -> PluginManifest;
    /// Суб-роутер плагина (без применённого состояния — хост применит одно общее).
    fn routes(&self) -> Router<AppState>;
    /// Вклад в навигацию (по умолчанию — без пунктов).
    fn nav(&self) -> Vec<NavContribution> {
        Vec::new()
    }

    /// Принести СВОИ реализации портов хранения.
    ///
    /// Раньше в оболочке продукта лежал один тип, реализующий порты всех
    /// плагинов сразу (`FullStore`/`PgRepo`): чтобы добавить плагин со своими
    /// таблицами, приходилось править чужой файл в хосте, а продукт тащил
    /// строки и запросы даже тех плагинов, которые ему не нужны. Теперь хост
    /// открывает базу и раздаёт ручку, а таблицы и запросы держит у себя тот,
    /// чьи это данные.
    ///
    /// Вызывается ОДИН раз при старте, до `wire`. Асинхронный, потому что
    /// плагин может здесь же наполнить пустое хранилище (демо-данные, стартовые
    /// справочники) — это тоже его знание, а не хоста.
    async fn provide_ports(
        &self,
        _storage: &crate::storage::Storage,
        _platform: &mut crate::platform::Platform,
    ) -> anyhow::Result<()> {
        Ok(())
    }

    /// Подключить свои реализации ШВОВ платформы.
    ///
    /// Швы (`directory`, `suggestions`, `authorship`, `events::notify`) — это
    /// контракты ядра, которые кто-то должен закрыть. Раньше их закрывал хост, а
    /// значит знал, что подсказки значений даёт каталог, а справочник людей —
    /// плагин входа. Теперь плагин заявляет это сам, а хост лишь вызывает хук.
    ///
    /// Вызывается ОДИН раз при старте, после регистрации портов в реестре служб.
    fn wire(&self, _platform: &crate::AppState) {}

    /// Применить настройки платформы к себе.
    ///
    /// Хост не должен знать, какие поля настроек нужны плагину: раньше оболочка
    /// собирала конфигурацию ЕЛК, MDM и шины сама — и добавление плагина с
    /// настройками требовало правки общего кода. Теперь плагин достаёт своё сам.
    /// Вызывается при старте и при каждом сохранении настроек в админке.
    fn configure(&self, _platform: &AppState, _settings: &crate::domain::settings::Settings) {}

    /// Миграции своих таблиц. По умолчанию — нет.
    fn migrations(&self) -> &'static [crate::migrations::Migration] {
        &[]
    }

    /// Своя часть OpenAPI: пути и схемы, которые вносит плагин.
    ///
    /// Раньше продукт перечислял хендлеры и DTO ВСЕХ плагинов у себя — новый
    /// проект вынужден был это править. Теперь описание поверхности принадлежит
    /// тому, кто её создаёт, а хост только склеивает (фаза 6, шаг 7).
    fn openapi(&self) -> Option<utoipa::openapi::OpenApi> {
        None
    }
}

/// Имя службы реестра плагинов.
pub const PLUGIN_REGISTRY: &str = "PluginRegistry";

/// Реестр плагинов: держит зарегистрированные плагины и множество выключенных,
/// резолвит фактическую включённость (с учётом зависимостей) и собирает роутер.
pub struct PluginRegistry {
    plugins: Vec<Box<dyn Plugin>>,
    disabled: HashSet<String>,
}

impl PluginRegistry {
    /// Новый реестр. `disabled` — идентификаторы, выключенные явно (из конфига).
    pub fn new(disabled: impl IntoIterator<Item = String>) -> Self {
        Self {
            plugins: Vec::new(),
            disabled: disabled.into_iter().collect(),
        }
    }

    /// Зарегистрировать плагин.
    pub fn register(&mut self, plugin: Box<dyn Plugin>) -> &mut Self {
        self.plugins.push(plugin);
        self
    }

    /// Фактически выключен ли плагин: выключен явно, выключен по умолчанию,
    /// либо выключена любая из его зависимостей (транзитивно).
    fn is_effectively_disabled(&self, id: &str) -> bool {
        let mut off: HashSet<String> = self.disabled.clone();
        for p in &self.plugins {
            let m = p.manifest();
            if !m.default_enabled {
                off.insert(m.id.to_string());
            }
        }
        // Распространяем на зависимых до стабилизации (небольшое число плагинов).
        loop {
            let mut changed = false;
            for p in &self.plugins {
                let m = p.manifest();
                if off.contains(m.id) {
                    continue;
                }
                if m.deps.iter().any(|d| off.contains(d.id)) {
                    off.insert(m.id.to_string());
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        off.contains(id)
    }

    /// Включённые плагины.
    pub fn enabled(&self) -> Vec<&dyn Plugin> {
        self.plugins
            .iter()
            .filter(|p| !self.is_effectively_disabled(p.manifest().id))
            .map(|b| b.as_ref())
            .collect()
    }

    /// Идентификаторы включённых плагинов (для `/config` → фронт).
    pub fn enabled_ids(&self) -> Vec<String> {
        self.enabled()
            .iter()
            .map(|p| p.manifest().id.to_string())
            .collect()
    }

    /// Роутер из маршрутов всех включённых плагинов (состояние применяет хост).
    pub fn router(&self) -> Router<AppState> {
        let mut r = Router::new();
        for p in self.enabled() {
            r = r.merge(p.routes());
        }
        r
    }

    /// Сверить зависимости включённых плагинов с реестром служб.
    ///
    /// Возвращает расхождения: плагин объявил `requires`, но такого порта никто
    /// не предоставил. Хост обязан звать это ДО начала обслуживания.
    pub fn check_requirements(&self, platform: &crate::platform::Platform) -> Vec<String> {
        let mut problems = Vec::new();
        let enabled = self.enabled();
        // Версии включённых плагинов — по ним проверяются межплагинные диапазоны.
        let versions: Vec<(&str, &str)> = enabled
            .iter()
            .map(|p| {
                let m = p.manifest();
                (m.id, m.version)
            })
            .collect();

        for p in &enabled {
            let m = p.manifest();
            for port in m.requires {
                if !platform.has(port) {
                    problems.push(format!(
                        "плагин «{}» требует порт «{}», его никто не предоставил",
                        m.id, port
                    ));
                }
            }
            // Совместимость с ядром: плагины версионируются независимо, поэтому
            // «собралось» ещё не значит «подходит» — при выносе плагинов в свои
            // репозитории это единственная проверка, которая ловит рассинхрон.
            match version_matches(crate::VERSION, m.kernel) {
                Ok(true) => {}
                Ok(false) => problems.push(format!(
                    "плагин «{}» {} требует ядро {}, а собрано {}",
                    m.id,
                    m.version,
                    m.kernel,
                    crate::VERSION
                )),
                Err(e) => problems.push(format!("плагин «{}»: {e}", m.id)),
            }
            for dep in m.deps {
                match versions.iter().find(|(id, _)| *id == dep.id) {
                    None => problems.push(format!(
                        "плагин «{}» требует плагин «{}», а тот выключен",
                        m.id, dep.id
                    )),
                    Some((_, have)) => match version_matches(have, dep.version) {
                        Ok(true) => {}
                        Ok(false) => problems.push(format!(
                            "плагин «{}» требует «{}» {}, а включена {}",
                            m.id, dep.id, dep.version, have
                        )),
                        Err(e) => problems.push(format!("плагин «{}»: {e}", m.id)),
                    },
                }
            }
        }
        problems
    }

    /// Дать включённым плагинам подключить свои швы.
    /// Собрать реестр служб: каждый включённый плагин кладёт туда свои порты.
    ///
    /// Порядок — порядок включения плагинов; пересечений быть не должно (порт
    /// принадлежит одному владельцу), повторная регистрация перетирает прежнюю.
    pub async fn provide_ports_all(
        &self,
        storage: &crate::storage::Storage,
        platform: &mut crate::platform::Platform,
    ) -> anyhow::Result<()> {
        for p in self.enabled() {
            p.provide_ports(storage, platform)
                .await
                .map_err(|e| anyhow::anyhow!("плагин «{}»: {e}", p.manifest().id))?;
        }
        Ok(())
    }

    pub fn wire_all(&self, platform: &crate::AppState) {
        for p in self.enabled() {
            p.wire(platform);
        }
    }

    /// Раздать настройки всем включённым плагинам.
    pub fn configure_all(&self, platform: &AppState, settings: &crate::domain::settings::Settings) {
        for p in self.enabled() {
            p.configure(platform, settings);
        }
    }

    /// Склеенная спека всех ЗАРЕГИСТРИРОВАННЫХ плагинов (не только включённых:
    /// контракт описывает поверхность сборки, а не текущую конфигурацию).
    pub fn openapi(&self) -> utoipa::openapi::OpenApi {
        let mut doc = utoipa::openapi::OpenApiBuilder::new().build();
        for p in &self.plugins {
            if let Some(part) = p.openapi() {
                doc.merge(part);
            }
        }
        doc
    }

    /// Миграции включённых плагинов: (идентификатор плагина, его миграции).
    /// Выключенный плагин свои таблицы не накатывает.
    pub fn migrations(&self) -> Vec<(&'static str, &'static [crate::migrations::Migration])> {
        self.enabled()
            .into_iter()
            .map(|p| (p.manifest().id, p.migrations()))
            .filter(|(_, m)| !m.is_empty())
            .collect()
    }

    /// Вклад включённых плагинов в навигацию.
    pub fn nav(&self) -> Vec<NavContribution> {
        self.enabled().into_iter().flat_map(|p| p.nav()).collect()
    }
}

/// Удовлетворяет ли версия диапазону (`">=0.1, <0.2"`).
fn version_matches(version: &str, req: &str) -> Result<bool, String> {
    let v: semver::Version = version
        .parse()
        .map_err(|e| format!("неразбираемая версия «{version}»: {e}"))?;
    let r: semver::VersionReq = req
        .parse()
        .map_err(|e| format!("неразбираемое требование «{req}»: {e}"))?;
    Ok(r.matches(&v))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dummy(PluginManifest);
    impl Plugin for Dummy {
        fn manifest(&self) -> PluginManifest {
            PluginManifest { ..self.0 }
        }
        fn routes(&self) -> Router<AppState> {
            Router::new()
        }
    }
    fn plug(
        id: &'static str,
        deps: &'static [PluginDep],
        default_enabled: bool,
    ) -> Box<dyn Plugin> {
        Box::new(Dummy(PluginManifest {
            id,
            name: id,
            version: "0.1.0",
            kernel: ">=0.1, <0.2",
            deps,
            default_enabled,
            requires: &[],
            provides: &[],
        }))
    }

    /// Несовместимость с ядром и с версией другого плагина ловится на старте.
    /// Это единственная проверка, которая останется рабочей, когда плагины
    /// разъедутся по своим репозиториям и версиям.
    #[test]
    fn incompatible_versions_are_reported() {
        let platform = crate::platform::Platform::new();

        let mut reg = PluginRegistry::new(std::iter::empty());
        reg.register(Box::new(Dummy(PluginManifest {
            id: "future",
            name: "future",
            version: "0.1.0",
            kernel: ">=99.0, <100.0",
            deps: &[],
            default_enabled: true,
            requires: &[],
            provides: &[],
        })));
        let problems = reg.check_requirements(&platform);
        assert_eq!(
            problems.len(),
            1,
            "несовместимость с ядром — одна претензия"
        );
        assert!(problems[0].contains("требует ядро"), "{}", problems[0]);

        let mut reg = PluginRegistry::new(std::iter::empty());
        reg.register(plug("b", &[], true));
        reg.register(Box::new(Dummy(PluginManifest {
            id: "c",
            name: "c",
            version: "0.1.0",
            kernel: ">=0.1, <0.2",
            deps: &[PluginDep {
                id: "b",
                version: ">=5.0, <6.0",
            }],
            default_enabled: true,
            requires: &[],
            provides: &[],
        })));
        let problems = reg.check_requirements(&platform);
        assert_eq!(
            problems.len(),
            1,
            "несовместимость с плагином — одна претензия"
        );
        assert!(problems[0].contains("а включена 0.1.0"), "{}", problems[0]);
    }

    #[test]
    fn disabled_plugin_is_excluded() {
        let mut reg = PluginRegistry::new(["b".to_string()]);
        reg.register(plug("a", &[], true));
        reg.register(plug("b", &[], true));
        assert_eq!(reg.enabled_ids(), vec!["a".to_string()]);
    }

    #[test]
    fn default_disabled_is_excluded_unless_enabled() {
        let mut reg = PluginRegistry::new(std::iter::empty());
        reg.register(plug("a", &[], true));
        reg.register(plug("beta", &[], false));
        assert_eq!(reg.enabled_ids(), vec!["a".to_string()]);
    }

    #[test]
    fn dependent_disabled_when_dependency_off() {
        // c зависит от b; b выключен → c тоже выпадает.
        let mut reg = PluginRegistry::new(["b".to_string()]);
        reg.register(plug("a", &[], true));
        reg.register(plug("b", &[], true));
        reg.register(plug(
            "c",
            &[PluginDep {
                id: "b",
                version: ">=0.1, <0.2",
            }],
            true,
        ));
        assert_eq!(reg.enabled_ids(), vec!["a".to_string()]);
    }
}
