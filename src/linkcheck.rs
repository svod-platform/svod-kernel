//! Порт проверки доступности артефактов-ссылок.
//!
//! Ядро описывает, ЧТО значит «ссылка доступна», но не ходит в сеть само:
//! реализация (плагин `linkcheck`) тянет HTTP-клиент со стеком TLS, а проекту,
//! где артефакты — файлы, а не ссылки, всё это не нужно. Раньше реализация
//! лежала здесь, и reqwest+rustls компилировались в любом проекте платформы.
use serde::Serialize;

/// Статус доступности ссылки.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkHealth {
    /// Ответ получен, код 2xx/3xx.
    Ok,
    /// Ответ получен, код ошибки.
    Broken,
    /// Хост не отвечает или не резолвится.
    Unreachable,
    /// Не уложились в таймаут.
    Timeout,
    /// Адрес запрещён политикой (приватная сеть, чужая схема) — см. SSRF.
    Blocked,
}

/// Результат проверки одной ссылки.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct LinkCheck {
    pub status: LinkHealth,
    /// HTTP-код, если ответ получен.
    pub http_code: Option<u16>,
}

#[async_trait::async_trait]
pub trait LinkChecker: Send + Sync {
    /// Включена ли проверка (`DISABLE_LINK_CHECK` у реализации).
    fn enabled(&self) -> bool;

    /// Проверить один URL. Реализация обязана защищаться от SSRF: пользователь
    /// задаёт URL, а ходит по нему сервер.
    async fn check_url(&self, url: &str) -> LinkCheck;
}

crate::port!(dyn LinkChecker, "LinkCheck");

/// Включена ли проверка ссылок в приложении (плагин может быть не подключён).
pub fn enabled(p: &crate::AppState) -> bool {
    p.get::<dyn LinkChecker>().is_some_and(|c| c.enabled())
}
