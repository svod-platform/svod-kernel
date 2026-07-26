//! Безопасность на уровне запросов: детект известных инъекций + сквозное
//! логирование (кто/откуда). Diesel уже параметризует запросы (SQLi через ORM
//! не проходит), это defense-in-depth + аудит атак.
//!
//! - `inject_guard` — сканирует путь/строку запроса и тело (POST/PUT/PATCH) на
//!   сигнатуры атак; при детекте логирует источник (target `security`) и отвечает
//!   400. Тело MDM-подписки не сканируем (доверенный, токен-гейт, произвольный jsonb).
//! - `access_log` — на каждый запрос: метод/путь/статус/латентность + user/IP/UA/req_id.
use std::net::SocketAddr;
use std::time::Instant;

use axum::{
    body::{Body, to_bytes},
    extract::ConnectInfo,
    http::{HeaderMap, Method, Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use axum_extra::extract::cookie::CookieJar;

/// Лимит тела для сканирования. Больше — 413 (наши payload'ы малы).
const BODY_LIMIT: usize = 1024 * 1024;

/// Сигнатуры известных инъекций. Консервативно — высокосигнальные паттерны,
/// чтобы не ловить легитимный ввод. Возвращает категорию.
fn detect(s: &str) -> Option<&'static str> {
    let l = s.to_ascii_lowercase();
    let has = |p: &str| l.contains(p);
    if has("<script")
        || has("javascript:")
        || has("onerror=")
        || has("onload=")
        || has("<iframe")
        || has("document.cookie")
        || has("<svg/onload")
    {
        return Some("xss");
    }
    if has("union select")
        || has(" or 1=1")
        || has("' or '")
        || has("\" or \"")
        || has("'; drop")
        || has("; drop table")
        || has("xp_cmdshell")
        || has("information_schema")
        || has("sleep(")
        || has("pg_sleep(")
        || has("benchmark(")
    {
        return Some("sqli");
    }
    if has("../") || has("..\\") || has("%2e%2e%2f") || has("..%2f") || has("/etc/passwd") {
        return Some("path_traversal");
    }
    if has("${jndi:")
        || has("$(")
        || has("`;")
        || has("; rm ")
        || has("&& curl")
        || has("|| curl")
        || has("|sh")
        || has(";sh ")
    {
        return Some("cmd_injection");
    }
    None
}

/// IP клиента: за reverse-proxy — `X-Forwarded-For`/`X-Real-IP`, иначе сокет.
fn client_ip(headers: &HeaderMap, conn: Option<SocketAddr>) -> String {
    if let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok())
        && let Some(first) = xff.split(',').next()
        && !first.trim().is_empty()
    {
        return first.trim().to_string();
    }
    if let Some(xr) = headers.get("x-real-ip").and_then(|v| v.to_str().ok()) {
        return xr.trim().to_string();
    }
    conn.map(|s| s.ip().to_string())
        .unwrap_or_else(|| "-".into())
}

fn user_agent(headers: &HeaderMap) -> String {
    headers
        .get("user-agent")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("-")
        .chars()
        .take(200)
        .collect()
}

/// Личность из cookie-сессии (логин:роль) или гость — для security-лога.
///
/// Модель ролей здесь не нужна: в журнал идут логин и ключ роли.
fn current_user(state: &crate::AppState, headers: &HeaderMap) -> String {
    let jar = CookieJar::from_headers(headers);
    state
        .get::<crate::session::Session>()
        .and_then(|session| {
            jar.get(crate::session::COOKIE)
                .and_then(|c| session.decode(c.value(), None))
        })
        .map(|u| format!("{}:{:?}", u.sub, u.role))
        .unwrap_or_else(|| "guest".into())
}

/// Middleware: детект инъекций. При срабатывании — security-лог + 400.
pub async fn inject_guard(
    axum::extract::State(state): axum::extract::State<crate::AppState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let method = req.method().clone();
    let uri = req.uri().clone();
    let headers = req.headers().clone();
    let conn = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0);

    // Путь + строка запроса (с percent-декодом для маскировки ../ → %2e%2e).
    let raw = uri.to_string();
    let decoded = urlencoding::decode(&raw)
        .map(|c| c.into_owned())
        .unwrap_or(raw);
    let mut hit = detect(&decoded);

    // Тело — только для методов с телом и не для доверенного MDM-приёмника.
    let scan_body = hit.is_none()
        && matches!(method, Method::POST | Method::PUT | Method::PATCH)
        && !uri.path().starts_with("/api/v1/mdm/");

    let req = if scan_body {
        let (parts, body) = req.into_parts();
        match to_bytes(body, BODY_LIMIT).await {
            Ok(bytes) => {
                if let Ok(txt) = std::str::from_utf8(&bytes) {
                    hit = detect(txt);
                }
                Request::from_parts(parts, Body::from(bytes))
            }
            Err(_) => {
                tracing::warn!(target: "security", ip = %client_ip(&headers, conn), "request body exceeds scan limit");
                return StatusCode::PAYLOAD_TOO_LARGE.into_response();
            }
        }
    } else {
        req
    };

    if let Some(category) = hit {
        tracing::warn!(
            target: "security",
            category,
            user = %current_user(&state, &headers),
            ip = %client_ip(&headers, conn),
            ua = %user_agent(&headers),
            method = %method,
            path = %uri.path(),
            "injection attempt detected — request rejected"
        );
        return (StatusCode::BAD_REQUEST, "Недопустимый ввод").into_response();
    }

    next.run(req).await
}

/// Middleware: access-log на каждый запрос (полноценное логирование платформы).
pub async fn access_log(
    axum::extract::State(state): axum::extract::State<crate::AppState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let start = Instant::now();
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let headers = req.headers().clone();
    let conn = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0);
    let req_id = uuid::Uuid::new_v4().simple().to_string();

    let resp = next.run(req).await;

    tracing::info!(
        target: "access",
        req_id = %req_id,
        method = %method,
        path = %path,
        status = resp.status().as_u16(),
        ms = start.elapsed().as_millis() as u64,
        ip = %client_ip(&headers, conn),
        user = %current_user(&state, &headers),
        ua = %user_agent(&headers),
        "request"
    );
    resp
}
