//! Универсальные порты ядра.
//!
//! Здесь остаются только те, что нужны ЛЮБОМУ проекту платформы. Порты доменов
//! (каталог, аутентификация, MDM, справочники, уведомления) переехали к своим
//! владельцам — ядро не должно знать их модель (фаза 6, шаг 3).
use std::collections::HashMap;

use async_trait::async_trait;

use crate::error::ApiResult;

/// Суб-порт: системные настройки (key/value).
#[async_trait]
pub trait SettingsRepo: Send + Sync {
    /// Все системные настройки (key/value). Отсутствующие ключи → дефолты в домене.
    async fn get_settings(&self) -> ApiResult<HashMap<String, String>>;
    /// Upsert набора настроек (по ключу).
    async fn put_settings(&self, kv: Vec<(String, String)>) -> ApiResult<()>;
}

crate::port!(dyn SettingsRepo, "SettingsRepo");
