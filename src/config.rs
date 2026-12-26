//! Конфигурация платформы из окружения (12-factor).
//!
//! Здесь только то, что нужно ЛЮБОМУ продукту на платформе: адрес, база,
//! шина, секрет сессий, прод-режим, CORS, состав плагинов. Иначе второй проект
//! начал бы с копирования двухсот строк разбора env.
//!
//! Ручки отдельных плагинов сюда НЕ попадают: стартовый администратор — дело
//! плагина входа, корень файлового хранилища — плагина файлов, SMTP и OIDC —
//! раздела настроек. Каждый читает своё сам (`Plugin::provide_ports`), поэтому
//! добавление плагина с настройками не требует правки общей структуры.
use std::net::SocketAddr;

/// Разбор «истинности» env-флага: 1/true/yes/on (без учёта регистра).
///
/// Общий, потому что нужен и плагинам: единый смысл флага во всех переменных.
pub fn flag(name: &str) -> bool {
    std::env::var(name)
        .map(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

/// Флаг, у которого важно различать «не задан» и «выключен».
pub fn flag_opt(name: &str) -> Option<bool> {
    std::env::var(name).ok().map(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

/// Непустая строка из окружения (пустое значение = «не задано»).
pub fn str_var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|s| !s.trim().is_empty())
}

/// Непустой секрет из окружения (пробелы значимы — не тримим).
pub fn secret_var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|s| !s.is_empty())
}

#[derive(Debug, Clone)]
pub struct Config {
    /// Активный продукт платформы — задаёт схему объекта, набор плагинов и
    /// модель ролей.
    pub product: String,
    pub bind_addr: SocketAddr,
    pub database_url: Option<String>,
    /// Максимум соединений в пуле Postgres. None — дефолт deadpool (`num_cpus * 4`).
    /// На проде задаётся под `max_connections` БД и число подов.
    pub db_pool_max_size: Option<usize>,
    /// Redis для кросс-инстансной шины событий (multi-instance/autoscaling).
    pub redis_url: Option<String>,
    /// Прод-режим (`PROD_MODE=true`). Включает прод-инварианты: требует Postgres
    /// (in-memory фоллбэк не шарится между репликами), требует непустой секрет
    /// сессий, по умолчанию выключает демо-данные.
    pub prod_mode: bool,
    /// Разрешённые CORS-origin'ы (CSV). None — проницаемый CORS (dev).
    pub cors_allowed_origins: Option<String>,
    /// Наполнять ли демо-данными. По умолчанию: dev — да, прод — нет.
    /// Что считать демо-данными, решает каждый плагин сам.
    pub seed_demo_data: bool,
    /// Явно выключенные плагины (`PLUGINS_DISABLED=notifications,mdm`).
    pub plugins_disabled: Vec<String>,
}

impl Config {
    /// Прочитать конфигурацию платформы. `default_product` — что считать
    /// продуктом, если `PRODUCT` не задан (совместимость со старыми конфигами).
    pub fn from_env(default_product: &str) -> anyhow::Result<Self> {
        let bind = std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".into());
        let bind_addr: SocketAddr = bind
            .parse()
            .map_err(|e| anyhow::anyhow!("некорректный BIND_ADDR «{bind}»: {e}"))?;

        let db_pool_max_size = match std::env::var("DB_POOL_MAX_SIZE") {
            Ok(v) => {
                let n: usize = v
                    .trim()
                    .parse()
                    .map_err(|e| anyhow::anyhow!("invalid DB_POOL_MAX_SIZE \"{v}\": {e}"))?;
                if n == 0 {
                    anyhow::bail!("DB_POOL_MAX_SIZE must be >= 1");
                }
                Some(n)
            }
            Err(_) => None,
        };

        // PROD_MODE — главный прод-переключатель (бывш. REQUIRE_DATABASE).
        let prod_mode = flag("PROD_MODE") || flag("REQUIRE_DATABASE");

        let cors_allowed_origins = str_var("CORS_ALLOWED_ORIGINS");
        if prod_mode && cors_allowed_origins.is_none() {
            tracing::warn!(
                "CORS_ALLOWED_ORIGINS not set in production — CORS is permissive (any origin)"
            );
        }

        // Демо-данные: явный SEED_DEMO_DATA побеждает; иначе в проде выключены.
        let seed_demo_data = match std::env::var("SEED_DEMO_DATA") {
            Ok(v) => matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            ),
            Err(_) => !prod_mode,
        };

        Ok(Config {
            product: str_var("PRODUCT")
                .map(|s| s.trim().to_lowercase())
                .unwrap_or_else(|| default_product.to_string()),
            bind_addr,
            database_url: std::env::var("DATABASE_URL").ok(),
            db_pool_max_size,
            redis_url: std::env::var("REDIS_URL").ok(),
            prod_mode,
            cors_allowed_origins,
            seed_demo_data,
            plugins_disabled: std::env::var("PLUGINS_DISABLED")
                .ok()
                .map(|s| {
                    s.split(',')
                        .map(|p| p.trim().to_string())
                        .filter(|p| !p.is_empty())
                        .collect()
                })
                .unwrap_or_default(),
        })
    }
}
