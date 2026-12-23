//! `svod-kernel` — ядро платформы.
//!
//! Содержит доменные модели и порт хранилища (`domain`), общие ошибки API
//! (`error`), шину событий (`events`), сессионную аутентификацию (`session`:
//! экстрактор текущего пользователя, кодирование/декодирование JWT-cookie),
//! проверку ссылок (`linkcheck`) и плагинную систему (`plugin`: трейт `Plugin`,
//! реестр). Приложение и плагины используют общее ядро без зависимости от HTTP-обвязки.
use std::sync::Arc;

pub mod authorship;
pub mod authz;
/// Версия ядра: её проверяют паспорта плагинов (`PluginManifest::kernel`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod blobs;
pub mod cache;
pub mod config;
pub mod datetime;
pub mod dictionaries;
pub mod directory;
pub mod domain;
pub mod error;
pub mod events;
pub mod extract;
pub mod jobs;
pub mod key_value;
pub mod linkcheck;
pub mod mailer;
pub mod migrations;
pub mod platform;
pub mod plugin;
pub mod product;
pub mod search;
pub mod session;
pub mod settings_snapshot;
pub mod storage;
pub mod suggestions;

/// Состояние приложения для axum — реестр служб платформы.
///
/// Модуль получает свои порты через `Platform::require` и собирает контекст для `FromRef`.
pub type AppState = Arc<platform::Platform>;
