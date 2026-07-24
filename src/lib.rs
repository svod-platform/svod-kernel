//! `airegistry-kernel` — ядро платформы.
//!
//! Содержит доменные модели и порт хранилища (`domain`), общие ошибки API
//! (`error`), шину событий (`events`), сессионную аутентификацию (`session`:
//! экстрактор текущего пользователя, кодирование/декодирование JWT-cookie),
//! проверку ссылок (`linkcheck`) и плагинную систему (`plugin`: трейт `Plugin`,
//! реестр). Не зависит от инфраструктуры и HTTP-обвязки конкретного продукта —
//! на него опираются и продукт `airegistry-api`, и плагины платформы.
use std::sync::Arc;

pub mod directory;
pub mod domain;
pub mod error;
pub mod events;
pub mod linkcheck;
pub mod plugin;
pub mod session;

/// Состояние приложения для axum — порт хранилища за trait-объектом.
/// Общий тип для продукта и плагинов (роутеры плагинов — `Router<AppState>`).
pub type AppState = Arc<dyn domain::repository::Repo>;
