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
//! `svod-kernel`. OpenAPI и миграции в этот заход остаются
//! централизованными (агрегация из плагинов — следующий этап).
use std::collections::{BTreeMap, HashMap, HashSet};

use axum::Router;

use crate::AppState;

#[derive(Clone, Copy, Debug)]
pub struct Permission {
    pub key: &'static str,
    pub description: &'static str,
}

impl Permission {
    pub const fn new(key: &'static str, description: &'static str) -> Self {
        Self { key, description }
    }
}

/// Each active action has exactly one owner in this application.
#[derive(Default)]
pub struct StaticPermissions(BTreeMap<&'static str, (&'static str, &'static str)>);
crate::port!(StaticPermissions, "StaticPermissions");

impl StaticPermissions {
    pub fn new<'a>(
        entries: impl IntoIterator<Item = (&'static str, &'a [Permission])>,
    ) -> anyhow::Result<Self> {
        let mut registry = Self::default();
        for (owner, declarations) in entries {
            for &Permission { key, description } in declarations {
                anyhow::ensure!(
                    key.len() <= 128
                        && key != crate::authz::caps::ADMIN
                        && !key.starts_with("integrations.")
                        && key.split('.').all(|segment| !segment.is_empty()
                            && segment
                                .bytes()
                                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')))
                        && !description.is_empty()
                        && description.len() <= 512
                        && description.trim() == description
                        && !description.chars().any(char::is_control),
                    "Invalid permission '{key}' declared by {owner}"
                );
                if let Some((previous, _)) = registry.0.insert(key, (owner, description)) {
                    anyhow::bail!("Permission '{key}' declared by both {previous} and {owner}");
                }
            }
        }
        Ok(registry)
    }

    pub fn contains(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&'static str, Permission)> + '_ {
        self.0
            .iter()
            .map(|(&key, &(owner, description))| (owner, Permission { key, description }))
    }
}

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
    /// ПОРТЫ, которые плагин кладёт в реестр служб. Сверяются с реальностью на
    /// старте: манифест не должен обещать того, чего нет.
    pub provides: &'static [&'static str],
    /// Возможности, которые плагин даёт установке: разделы API, экраны, домены
    /// (`config`, `settings`, `study`). Не порты — их никто не «требует» через
    /// реестр служб, поэтому и не сверяются; поле описательное, для логов и
    /// разговора о составе продукта.
    ///
    /// Разделены потому, что раньше это лежало в одном списке, и проверка
    /// «объявил порт — зарегистрируй» ловила ложные срабатывания на ярлыках.
    pub features: &'static [&'static str],
}

/// Per-request contributions to the product specification from live connections.
#[async_trait::async_trait]
pub trait LiveOpenApi: Send + Sync {
    async fn extend(
        &self,
        state: &AppState,
        user: &crate::domain::access::AuthUser,
        spec: &mut utoipa::openapi::OpenApi,
    ) -> crate::error::ApiResult<()>;
}
crate::port!(dyn LiveOpenApi, "LiveOpenApi");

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
/// Жизненный цикл плагина: фазы идут в этом порядке, и на каждой доступно своё.
///
/// Порядок раньше нигде не был записан, а ошибка в нём молчаливая: плагин,
/// прочитавший чужой порт слишком рано, получал не ошибку, а панику при старте
/// либо — хуже — значение по умолчанию.
///
/// | Фаза | Что можно | Чего ещё нет |
/// |---|---|---|
/// | [`Plugin::provide_ports`] | зарегистрировать СВОИ порты, прочитать то, что положил продукт (схему, модель ролей, факты установки), наполнить пустое хранилище | портов ДРУГИХ плагинов: они регистрируются в этой же фазе, порядок не гарантирован |
/// | [`Plugin::wire`] | всё из реестра: реестр собран и проверен | эффективных настроек — они читаются из базы после |
/// | [`Plugin::configure`] | настройки (и повторно при каждом сохранении в админке) | — |
///
/// Между `provide_ports` и `wire` хост проверяет манифесты: объявленные
/// `requires` должны быть предоставлены, а объявленные `provides` — реально
/// зарегистрированы.
#[async_trait::async_trait]
pub trait Plugin: Send + Sync {
    /// Паспорт плагина.
    fn manifest(&self) -> PluginManifest;
    /// Actions that can be assigned through RBAC while this module is enabled.
    fn permissions(&self) -> &'static [Permission] {
        &[]
    }
    /// Суб-роутер плагина (без применённого состояния — хост применит одно общее).
    fn routes(&self) -> Router<AppState>;
    /// Вклад в навигацию (по умолчанию — без пунктов).
    fn nav(&self) -> Vec<NavContribution> {
        Vec::new()
    }

    /// Подключить хранилища, выполнить их миграции и зарегистрировать порты.
    /// Плагин с хранилищем хоста объявляет `HostStorage` в `requires`.
    /// Хук вызывается один раз при старте до `wire`.
    async fn provide_ports(&self, _platform: &mut crate::platform::Platform) -> anyhow::Result<()> {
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

    /// SQL-миграции плагина для PostgreSQL, управляемого хостом.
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

    /// Полная проверка состава и зарегистрированных служб.
    pub fn check_requirements(&self, platform: &crate::platform::Platform) -> Vec<String> {
        let mut problems = self.check_manifests();
        problems.extend(self.check_ports(platform));
        problems
    }

    /// Сверить объявления включённых плагинов с реестром после регистрации служб.
    pub fn check_ports(&self, platform: &crate::platform::Platform) -> Vec<String> {
        let mut problems = Vec::new();
        for p in self.enabled() {
            let m = p.manifest();
            for port in m.requires {
                if !platform.has(port) {
                    problems.push(format!(
                        "плагин «{}» требует порт «{}», его никто не предоставил",
                        m.id, port
                    ));
                }
            }
            // Манифест не должен врать: обещанное в `provides` обязано быть
            // зарегистрировано. Раньше это поле никто не сверял с реальностью —
            // плагин мог объявить порт и не положить его.
            for port in m.provides {
                if !platform.has(port) {
                    problems.push(format!(
                        "плагин «{}» объявил порт «{}» в `provides`, но не зарегистрировал его",
                        m.id, port
                    ));
                }
            }
        }
        problems
    }

    fn permissions(&self) -> anyhow::Result<StaticPermissions> {
        StaticPermissions::new(
            self.enabled()
                .into_iter()
                .map(|p| (p.manifest().id, p.permissions())),
        )
    }

    /// Проверить состав по манифестам до открытия хранилища и миграций.
    pub fn check_manifests(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if let Err(error) = self.permissions() {
            problems.push(error.to_string());
        }
        let mut ids = HashSet::new();
        for plugin in &self.plugins {
            let id = plugin.manifest().id;
            if !ids.insert(id) {
                problems.push(format!("идентификатор плагина «{id}» повторяется"));
            }
        }

        let enabled: Vec<_> = self.enabled().into_iter().map(|p| p.manifest()).collect();
        let mut providers = HashMap::new();
        for m in &enabled {
            for &port in m.provides {
                let first = *providers.entry(port).or_insert(m.id);
                if first != m.id {
                    problems.push(format!(
                        "порт «{port}» объявлен плагинами «{first}» и «{}»",
                        m.id
                    ));
                }
            }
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
                match enabled.iter().find(|p| p.id == dep.id) {
                    None => problems.push(format!(
                        "плагин «{}» требует плагин «{}», а тот выключен",
                        m.id, dep.id
                    )),
                    Some(provider) => match version_matches(provider.version, dep.version) {
                        Ok(true) => {}
                        Ok(false) => problems.push(format!(
                            "плагин «{}» требует «{}» {}, а включена {}",
                            m.id, dep.id, dep.version, provider.version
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
        platform: &mut crate::platform::Platform,
    ) -> anyhow::Result<()> {
        platform.provide(std::sync::Arc::new(self.permissions()?));
        for p in self.enabled() {
            p.provide_ports(platform)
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
        Self::collect_openapi(self.plugins.iter().map(Box::as_ref))
    }

    /// Контракт работающего сервера, без отключённых модулей и их зависимых.
    pub fn enabled_openapi(&self) -> utoipa::openapi::OpenApi {
        Self::collect_openapi(self.enabled())
    }

    fn collect_openapi<'a>(
        plugins: impl IntoIterator<Item = &'a dyn Plugin>,
    ) -> utoipa::openapi::OpenApi {
        let mut doc = utoipa::openapi::OpenApiBuilder::new().build();
        for p in plugins {
            if let Some(part) = p.openapi() {
                doc.merge(part);
            }
        }
        fill_response_descriptions(&mut doc);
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

/// utoipa 6 не выводит пустое описание ответа, а в OpenAPI 3.1 оно обязательно:
/// без него спецификацию отвергают строгие валидаторы. Ответам без описания
/// ставим смысл кода статуса.
fn fill_response_descriptions(doc: &mut utoipa::openapi::OpenApi) {
    for item in doc.paths.paths.values_mut() {
        let ops = [
            &mut item.get,
            &mut item.put,
            &mut item.post,
            &mut item.delete,
            &mut item.options,
            &mut item.head,
            &mut item.patch,
            &mut item.trace,
            &mut item.query,
        ];
        let ops = ops
            .into_iter()
            .flatten()
            .chain(item.additional_operations.values_mut());
        for op in ops {
            for (code, r) in op.responses.responses.iter_mut() {
                if let utoipa::openapi::RefOr::T(r) = r
                    && r.description.is_empty()
                {
                    r.description = status_description(code).to_string();
                }
            }
        }
    }
}

fn status_description(code: &str) -> &'static str {
    match code {
        "200" => "Успешно",
        "201" => "Создано",
        "204" => "Выполнено, тела ответа нет",
        "400" => "Некорректный запрос",
        "401" => "Требуется вход",
        "403" => "Недостаточно прав",
        "404" => "Не найдено",
        "409" => "Конфликт с текущим состоянием",
        "422" => "Данные не прошли проверку",
        "500" => "Внутренняя ошибка сервера",
        _ => "Ответ",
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
        fn permissions(&self) -> &'static [Permission] {
            if self.0.id.starts_with("reader-") {
                const ACTIONS: &[Permission] = &[Permission::new("examples.read", "Read examples")];
                ACTIONS
            } else {
                &[]
            }
        }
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
            kernel: crate::VERSION,
            deps,
            default_enabled,
            requires: &[],
            provides: &[],
            features: &[],
        }))
    }

    #[test]
    fn only_enabled_owners_contribute_permissions() -> anyhow::Result<()> {
        let mut modules = PluginRegistry::new(["dependency".to_string()]);
        modules.register(plug("dependency", &[], true));
        modules.register(plug(
            "reader-dependent",
            &[PluginDep {
                id: "dependency",
                version: "0.1",
            }],
            true,
        ));
        assert!(!modules.permissions()?.contains("examples.read"));
        modules.register(plug("reader-first", &[], true));
        assert!(modules.permissions()?.contains("examples.read"));
        modules.register(plug("reader-second", &[], true));
        assert!(modules.permissions().is_err());
        assert!(!modules.check_manifests().is_empty());
        Ok(())
    }

    #[test]
    fn reserved_or_invalid_permission_keys_are_rejected() {
        for declarations in [
            &[Permission::new("admin", "Grant administration")][..],
            &[Permission::new(
                "integrations.another.view",
                "Foreign owner",
            )],
            &[Permission::new("read..all", "Invalid key")],
        ] {
            assert!(StaticPermissions::new([("examples", declarations)]).is_err());
        }
    }

    /// Несовместимость с ядром и с версией другого плагина ловится на старте.
    /// Это единственная проверка, которая останется рабочей, когда плагины
    /// разъедутся по своим репозиториям и версиям.
    /// Порядок фаз зафиксирован тестом: он неявный, а ошибка в нём молчаливая —
    /// плагин, обратившийся к чужому порту слишком рано, получил бы не ошибку, а
    /// панику при старте или значение по умолчанию.
    #[tokio::test]
    async fn lifecycle_phases_run_in_order() -> anyhow::Result<()> {
        use std::sync::{Arc, Mutex};

        struct Spy(Arc<Mutex<Vec<&'static str>>>);

        #[async_trait::async_trait]
        impl Plugin for Spy {
            fn manifest(&self) -> PluginManifest {
                PluginManifest {
                    id: "spy",
                    name: "spy",
                    version: "0.1.0",
                    kernel: crate::VERSION,
                    deps: &[],
                    default_enabled: true,
                    requires: &[],
                    provides: &[],
                    features: &[],
                }
            }
            fn routes(&self) -> Router<AppState> {
                Router::new()
            }
            async fn provide_ports(
                &self,
                _p: &mut crate::platform::Platform,
            ) -> anyhow::Result<()> {
                self.0
                    .lock()
                    .map_err(|e| anyhow::anyhow!("{e}"))?
                    .push("provide_ports");
                Ok(())
            }
            fn wire(&self, _p: &AppState) {
                assert!(self.0.lock().map(|mut log| log.push("wire")).is_ok());
            }
            fn configure(&self, _p: &AppState, _s: &crate::domain::settings::Settings) {
                assert!(self.0.lock().map(|mut log| log.push("configure")).is_ok());
            }
        }

        let log = Arc::new(Mutex::new(Vec::new()));
        let mut reg = PluginRegistry::new(std::iter::empty());
        reg.register(Box::new(Spy(log.clone())));

        let mut platform = crate::platform::Platform::new();
        reg.provide_ports_all(&mut platform).await?;
        assert!(
            reg.check_requirements(&platform).is_empty(),
            "манифест проверяется между регистрацией портов и подключением швов"
        );
        let state: AppState = Arc::new(platform);
        reg.wire_all(&state);
        reg.configure_all(&state, &crate::domain::settings::Settings::default());

        assert_eq!(
            *log.lock().map_err(|e| anyhow::anyhow!("{e}"))?,
            ["provide_ports", "wire", "configure"],
            "фазы идут в объявленном порядке"
        );
        Ok(())
    }

    /// Манифест не должен обещать того, чего нет: `provides` сверяется с реестром.
    #[test]
    fn manifest_must_not_promise_unregistered_port() {
        let platform = crate::platform::Platform::new();
        let mut reg = PluginRegistry::new(std::iter::empty());
        reg.register(Box::new(Dummy(PluginManifest {
            id: "liar",
            name: "liar",
            version: "0.1.0",
            kernel: crate::VERSION,
            deps: &[],
            default_enabled: true,
            requires: &[],
            provides: &["Greeter"],
            features: &[],
        })));
        let problems = reg.check_requirements(&platform);
        assert_eq!(problems.len(), 1);
        assert!(
            problems[0].contains("не зарегистрировал"),
            "{}",
            problems[0]
        );
    }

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
            features: &[],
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
            kernel: crate::VERSION,
            deps: &[PluginDep {
                id: "b",
                version: ">=5.0, <6.0",
            }],
            default_enabled: true,
            requires: &[],
            provides: &[],
            features: &[],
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
    fn duplicate_plugin_id_is_rejected_even_if_disabled() {
        let mut reg = PluginRegistry::new(["duplicate".to_string()]);
        reg.register(plug("duplicate", &[], true));
        reg.register(plug("duplicate", &[], true));

        let problems = reg.check_requirements(&crate::platform::Platform::new());
        assert_eq!(problems, ["идентификатор плагина «duplicate» повторяется"]);
    }

    #[test]
    fn only_active_plugins_can_conflict_as_port_providers() {
        struct Store;
        crate::port!(Store, "ExampleStore");
        let mut platform = crate::platform::Platform::new();
        platform.provide(std::sync::Arc::new(Store));

        for disabled in [vec![], vec!["s3".to_string()]] {
            let expects_conflict = disabled.is_empty();
            let mut reg = PluginRegistry::new(disabled);
            for id in ["files", "s3"] {
                reg.register(Box::new(Dummy(PluginManifest {
                    provides: &["ExampleStore"],
                    ..plug(id, &[], true).manifest()
                })));
            }

            let problems = reg.check_requirements(&platform);
            if expects_conflict {
                assert_eq!(
                    problems,
                    ["порт «ExampleStore» объявлен плагинами «files» и «s3»"]
                );
            } else {
                assert!(problems.is_empty(), "{problems:?}");
            }
        }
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

    #[test]
    fn missing_response_description_defaults_to_status_text() {
        use utoipa::openapi::path::{HttpMethod, OperationBuilder, PathItem};
        use utoipa::openapi::{OpenApiBuilder, PathsBuilder, RefOr, ResponseBuilder};
        let op = OperationBuilder::new()
            .response("404", ResponseBuilder::new().build())
            .response(
                "200",
                ResponseBuilder::new()
                    .description("Список объектов")
                    .build(),
            )
            .build();
        let mut doc = OpenApiBuilder::new()
            .paths(PathsBuilder::new().path("/x", PathItem::new(HttpMethod::Get, op)))
            .build();
        super::fill_response_descriptions(&mut doc);
        let d = |c: &str| {
            let op = doc.paths.paths.get("/x")?.get.as_ref()?;
            match op.responses.responses.get(c)? {
                RefOr::T(r) => Some(r.description.as_str()),
                RefOr::Ref(_) => None,
            }
        };
        assert_eq!(d("404"), Some("Не найдено"));
        assert_eq!(
            d("200"),
            Some("Список объектов"),
            "заданное описание не трогаем"
        );
    }
}

crate::port!(PluginRegistry, "PluginRegistry");
