//! Текущие эффективные настройки установки.
//!
//! Настройки живут в БД и перекрываются окружением; собирает их раздел
//! настроек. Но ЧИТАЮТ их многие: почта берёт SMTP, интерфейс — название
//! организации и контакты поддержки, интеграции — свои адреса.
//!
//! Раньше каждый читатель звал `svod_plugin_settings::effective_settings`
//! напрямую — то есть плагины зависели от крейта раздела настроек компиляцией,
//! мимо реестра служб. Тумблер «выключить плагин» при этом оставался фикцией:
//! код всё равно был связан.
//!
//! Здесь — снимок в реестре: владелец обновляет, остальные читают. Побочная
//! польза: чтение перестало ходить в базу на каждый запрос.
use std::sync::{PoisonError, RwLock};

use crate::domain::settings::Settings;

pub struct SettingsSnapshot(RwLock<Settings>);

impl SettingsSnapshot {
    pub fn new(s: Settings) -> Self {
        SettingsSnapshot(RwLock::new(s))
    }

    /// Текущие настройки.
    pub fn get(&self) -> Settings {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Обновить снимок (после сохранения в админке).
    pub fn set(&self, s: Settings) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = s;
    }
}

impl Default for SettingsSnapshot {
    fn default() -> Self {
        SettingsSnapshot::new(Settings::default())
    }
}

crate::port!(SettingsSnapshot, "SettingsSnapshot");

/// Настройки приложения (значения по умолчанию, если раздел настроек выключен).
pub fn current(p: &crate::AppState) -> Settings {
    p.get::<SettingsSnapshot>()
        .map(|s| s.get())
        .unwrap_or_default()
}
