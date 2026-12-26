//! Platform configuration from the environment (12-factor).
//!
//! Only settings needed by EVERY product on the platform: address, database, bus, session secret,
//! production mode, CORS, and plugin set. Otherwise, a second project would start by copying two
//! hundred lines of env parsing.
//!
//! Settings for individual plugins do NOT belong here: the initial administrator is the login
//! plugin's responsibility, the file storage root belongs to the files plugin, and SMTP and OIDC
//! belong in the settings section. Each plugin reads its own settings (`Plugin::provide_ports`), so
//! adding a plugin with settings does not require changing the shared struct.
use std::net::SocketAddr;

/// Parse an env flag as true: 1/true/yes/on (case-insensitive).
///
/// Shared because plugins need it too: every variable uses the same flag semantics.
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

/// A flag where it's important to distinguish “not set” from “disabled.”
pub fn flag_opt(name: &str) -> Option<bool> {
    std::env::var(name).ok().map(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

/// A non-empty string from the environment (an empty value means “not set”).
pub fn str_var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|s| !s.trim().is_empty())
}

/// A non-empty secret from the environment (spaces are significant — do not trim).
pub fn secret_var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|s| !s.is_empty())
}

#[derive(Debug, Clone)]
pub struct Config {
    /// The active platform product — defines the object schema, plugin set, and role model.
    pub product: String,
    pub bind_addr: SocketAddr,
    pub database_url: Option<String>,
    /// Maximum number of connections in the Postgres pool. None uses the deadpool default
    /// (`num_cpus * 4`). In production, set this in line with the database's `max_connections` and
    /// the number of pods.
    pub db_pool_max_size: Option<usize>,
    /// Redis for the cross-instance event bus (multi-instance/autoscaling).
    pub redis_url: Option<String>,
    /// Production mode (`PROD_MODE=true`). Enables production invariants: requires Postgres (the
    /// in-memory fallback is not shared across replicas), requires a non-empty session secret, and
    /// disables demo data by default.
    pub prod_mode: bool,
    /// Allowed CORS origins (CSV). None allows all origins (dev).
    pub cors_allowed_origins: Option<String>,
    /// Whether to seed demo data. Default: yes in dev, no in production. Each plugin decides what
    /// counts as demo data.
    pub seed_demo_data: bool,
    /// Explicitly disabled plugins (`PLUGINS_DISABLED=notifications,mdm`).
    pub plugins_disabled: Vec<String>,
}

pub fn disabled_plugins() -> Vec<String> {
    std::env::var("PLUGINS_DISABLED")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect()
}

impl Config {
    /// Read platform configuration. `default_product` specifies the product to use if `PRODUCT` is
    /// not set (for compatibility with older configs).
    pub fn from_env(default_product: &str) -> anyhow::Result<Self> {
        let bind = std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".into());
        let bind_addr: SocketAddr = bind
            .parse()
            .map_err(|e| anyhow::anyhow!("invalid BIND_ADDR “{bind}”: {e}"))?;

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

        // PROD_MODE is the primary production switch (formerly REQUIRE_DATABASE).
        let prod_mode = flag("PROD_MODE") || flag("REQUIRE_DATABASE");

        let cors_allowed_origins = str_var("CORS_ALLOWED_ORIGINS");
        if prod_mode && cors_allowed_origins.is_none() {
            tracing::warn!(
                "CORS_ALLOWED_ORIGINS not set in production — CORS is permissive (any origin)"
            );
        }

        // Demo data: explicit SEED_DEMO_DATA takes precedence; otherwise, it is disabled in
        // production.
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
            plugins_disabled: disabled_plugins(),
        })
    }
}
