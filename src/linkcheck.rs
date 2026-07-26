//! Проверка доступности артефактов-ссылок (артефакты = URL, ADR-001).
//! По запросу пингуем URL и классифицируем доступность.
//!
//! ⚠️ SSRF: серверная загрузка пользовательских URL — вектор атаки (зондирование
//! внутренней сети, cloud-metadata 169.254.169.254). Защита:
//! - только http/https;
//! - резолвим host и **блокируем приватные/loopback/link-local** адреса (кроме
//!   явного allowlist хостов из `LINKCHECK_ALLOW_HOSTS`);
//! - редиректы НЕ следуем (иначе обход блокировки), короткий таймаут.
use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::OnceLock;
use std::time::Duration;

use serde::Serialize;

/// Статус доступности ссылки.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkHealth {
    /// Доступна (2xx/3xx).
    Ok,
    /// Отвечает ошибкой (4xx/5xx).
    Broken,
    /// Не достучались (DNS/коннект).
    Unreachable,
    /// Таймаут.
    Timeout,
    /// Заблокировано SSRF-защитой (внутренний/приватный адрес).
    Blocked,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkCheck {
    pub status: LinkHealth,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_code: Option<u16>,
}

/// Хосты, которым разрешён доступ в обход блокировки приватных адресов
/// (внутренние сервисы ВШЭ + локальный sink для демо/тестов). Из env при старте.
static ALLOW_HOSTS: OnceLock<HashSet<String>> = OnceLock::new();
static ENABLED: OnceLock<bool> = OnceLock::new();

/// Включена ли фича проверки доступности ссылок (env `DISABLE_LINK_CHECK`).
pub fn enabled() -> bool {
    ENABLED.get().copied().unwrap_or(true)
}

pub fn set_enabled(on: bool) {
    let _ = ENABLED.set(on);
}

/// Прочитать свои переменные окружения: allowlist хостов в обход блока
/// приватных адресов (`LINKCHECK_ALLOW_HOSTS`) и выключатель (`DISABLE_LINK_CHECK`).
pub fn init_from_env() {
    init_allow_hosts(crate::config::str_var("LINKCHECK_ALLOW_HOSTS").as_deref());
    set_enabled(!crate::config::flag("DISABLE_LINK_CHECK"));
}

pub fn init_allow_hosts(csv: Option<&str>) {
    let set: HashSet<String> = csv
        .unwrap_or("")
        .split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let _ = ALLOW_HOSTS.set(set);
}

fn host_allowlisted(host: &str) -> bool {
    ALLOW_HOSTS
        .get()
        .map(|s| s.contains(&host.to_ascii_lowercase()))
        .unwrap_or(false)
}

/// Приватный/служебный адрес — на такой ходить нельзя (SSRF).
fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            a.is_loopback()
                || a.is_private()
                || a.is_link_local() // 169.254/16, в т.ч. cloud-metadata
                || a.is_unspecified()
                || a.is_broadcast()
                || a.octets()[0] == 0
        }
        IpAddr::V6(a) => {
            a.is_loopback()
                || a.is_unspecified()
                || (a.segments()[0] & 0xffc0) == 0xfe80 // link-local fe80::/10
                || (a.segments()[0] & 0xfe00) == 0xfc00 // unique-local fc00::/7
                || a.to_ipv4_mapped().is_some_and(|v4| is_blocked_ip(IpAddr::V4(v4)))
        }
    }
}

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none()) // не следуем — иначе обход SSRF-блока
            .timeout(Duration::from_secs(5))
            .user_agent("airegistry-linkcheck/1")
            .build()
            .expect("reqwest client")
    })
}

/// Проверить один URL с учётом SSRF-защиты.
pub async fn check_url(url: &str) -> LinkCheck {
    let blocked = LinkCheck {
        status: LinkHealth::Blocked,
        http_code: None,
    };
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return blocked;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return blocked;
    }
    let Some(host) = parsed.host_str().map(|h| h.to_string()) else {
        return blocked;
    };
    // Резолвим и проверяем адреса (кроме явно разрешённых хостов).
    if !host_allowlisted(&host) {
        let port = parsed.port_or_known_default().unwrap_or(80);
        match tokio::net::lookup_host((host.as_str(), port)).await {
            Ok(addrs) => {
                let mut any = false;
                for sa in addrs {
                    any = true;
                    if is_blocked_ip(sa.ip()) {
                        return blocked;
                    }
                }
                if !any {
                    return LinkCheck {
                        status: LinkHealth::Unreachable,
                        http_code: None,
                    };
                }
            }
            Err(_) => {
                return LinkCheck {
                    status: LinkHealth::Unreachable,
                    http_code: None,
                };
            }
        }
    }

    // HEAD, при отказе метода — GET.
    let resp = match client().head(parsed.clone()).send().await {
        Ok(r) if r.status().as_u16() == 405 || r.status().as_u16() == 501 => {
            client().get(parsed).send().await
        }
        other => other,
    };
    match resp {
        Ok(r) => {
            let code = r.status().as_u16();
            let status = if r.status().is_success() || r.status().is_redirection() {
                LinkHealth::Ok
            } else {
                LinkHealth::Broken
            };
            LinkCheck {
                status,
                http_code: Some(code),
            }
        }
        Err(e) if e.is_timeout() => LinkCheck {
            status: LinkHealth::Timeout,
            http_code: None,
        },
        Err(_) => LinkCheck {
            status: LinkHealth::Unreachable,
            http_code: None,
        },
    }
}
