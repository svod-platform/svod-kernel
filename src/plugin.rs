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
use std::sync::OnceLock;

use axum::Router;

use crate::AppState;

/// Паспорт плагина: идентификатор, зависимости и включён ли по умолчанию.
#[derive(Clone, Debug)]
pub struct PluginManifest {
    /// Стабильный идентификатор (латиницей, kebab/snake) — по нему тумблер и `/config`.
    pub id: &'static str,
    /// Человекочитаемое имя (для логов/админки).
    pub name: &'static str,
    /// Идентификаторы плагинов, без которых этот не работает.
    pub deps: &'static [&'static str],
    /// Включён ли по умолчанию (если не выключен явно).
    pub default_enabled: bool,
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
pub trait Plugin: Send + Sync {
    /// Паспорт плагина.
    fn manifest(&self) -> PluginManifest;
    /// Суб-роутер плагина (без применённого состояния — хост применит одно общее).
    fn routes(&self) -> Router<AppState>;
    /// Вклад в навигацию (по умолчанию — без пунктов).
    fn nav(&self) -> Vec<NavContribution> {
        Vec::new()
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
                if m.deps.iter().any(|d| off.contains(*d)) {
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

    /// Вклад включённых плагинов в навигацию.
    pub fn nav(&self) -> Vec<NavContribution> {
        self.enabled().into_iter().flat_map(|p| p.nav()).collect()
    }
}

/// Идентификаторы включённых плагинов, зафиксированные хостом при старте —
/// чтобы `/config` мог отдать их фронту без доступа к реестру.
static ENABLED_IDS: OnceLock<Vec<String>> = OnceLock::new();

/// Зафиксировать список включённых плагинов (вызывается один раз в `build_app`).
pub fn set_enabled_ids(ids: Vec<String>) {
    let _ = ENABLED_IDS.set(ids);
}

/// Список включённых плагинов для клиентского конфига.
pub fn enabled_ids() -> Vec<String> {
    ENABLED_IDS.get().cloned().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dummy(PluginManifest);
    impl Plugin for Dummy {
        fn manifest(&self) -> PluginManifest {
            self.0.clone()
        }
        fn routes(&self) -> Router<AppState> {
            Router::new()
        }
    }
    fn plug(
        id: &'static str,
        deps: &'static [&'static str],
        default_enabled: bool,
    ) -> Box<dyn Plugin> {
        Box::new(Dummy(PluginManifest {
            id,
            name: id,
            deps,
            default_enabled,
        }))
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
        reg.register(plug("c", &["b"], true));
        assert_eq!(reg.enabled_ids(), vec!["a".to_string()]);
    }
}
