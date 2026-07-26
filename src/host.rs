//! Обвязка запуска приложения: то, что одинаково у любого продукта платформы.
//!
//! Проверки живости, гейт Swagger, слой CORS. Раньше это лежало в оболочке
//! продукта — и второй продукт copy-paste'ил бы его себе. Состав плагинов,
//! выбор хранилища и модель ролей остаются за продуктом: это и есть его
//! содержание, а не обвязка.
use axum::Json;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::http::{HeaderValue, Method, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum_extra::extract::cookie::CookieJar;
use tower_http::cors::CorsLayer;

use crate::authz::caps::ADMIN;
use crate::session::{COOKIE, decode_token};

pub async fn healthz() -> &'static str {
    "ok"
}

/// Middleware: пускает к Swagger только администратора (по cookie/JWT).
/// Нет сессии → 401, иная роль → 403. Cookie приходит same-origin (за reverse-proxy
/// фронт и API на одном домене; в dev — через vite-прокси).
pub async fn require_admin(
    axum::extract::State(state): axum::extract::State<crate::AppState>,
    req: Request,
    next: Next,
) -> Response {
    let jar = CookieJar::from_headers(req.headers());
    let user = jar
        .get(COOKIE)
        .map(|c| c.value().to_string())
        .as_deref()
        .and_then(|t| decode_token(t, state.get::<crate::authz::RoleModel>()));
    match user {
        Some(u) if u.can(ADMIN) => next.run(req).await,
        Some(_) => (
            StatusCode::FORBIDDEN,
            "Swagger доступен только администратору",
        )
            .into_response(),
        None => (StatusCode::UNAUTHORIZED, "Требуется вход администратора").into_response(),
    }
}

pub async fn readyz() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ready" }))
}

/// CORS-слой. Заданы origin'ы (CSV) → ограничиваем ими и разрешаем cookie-креды
/// (явные методы/заголовки, т.к. wildcard несовместим с credentials). Не заданы →
/// проницаемый CORS для dev.
pub fn build_cors(allowed_origins: Option<&str>) -> CorsLayer {
    match allowed_origins {
        Some(csv) => {
            let origins: Vec<HeaderValue> = csv
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .filter_map(|s| s.parse().ok())
                .collect();
            CorsLayer::new()
                .allow_origin(origins)
                .allow_methods([
                    Method::GET,
                    Method::POST,
                    Method::PUT,
                    Method::PATCH,
                    Method::DELETE,
                    Method::OPTIONS,
                ])
                .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION])
                .allow_credentials(true)
        }
        None => CorsLayer::permissive(),
    }
}
