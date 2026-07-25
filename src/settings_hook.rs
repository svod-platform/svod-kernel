//! Оповещение «настройки изменились» (фаза 6).
//!
//! Раздел настроек не должен знать, кого переинициализировать: раньше он звал
//! `mdm::init`, `esb::init` и `oidc::reconfigure` напрямую, то есть знал состав
//! плагинов и их внутренности. Теперь он лишь сообщает платформе, что настройки
//! изменились, а хост раздаёт их плагинам (`PluginRegistry::configure_all`).
use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use crate::domain::settings::Settings;

type Applied = Pin<Box<dyn Future<Output = Option<String>> + Send>>;

/// Обработчик: получает новые настройки, возвращает предупреждение (если было).
pub type Handler = Box<dyn Fn(Settings) -> Applied + Send + Sync>;

static HANDLER: OnceLock<Handler> = OnceLock::new();

/// Зарегистрировать обработчик (один раз при старте, в хосте).
pub fn set_handler(f: Handler) {
    let _ = HANDLER.set(f);
}

/// Сообщить, что настройки изменились. Возвращает предупреждение обработчика,
/// если тот его дал (например, не удалось получить сведения о поставщике входа).
pub async fn changed(settings: &Settings) -> Option<String> {
    match HANDLER.get() {
        Some(f) => f(settings.clone()).await,
        None => None,
    }
}
