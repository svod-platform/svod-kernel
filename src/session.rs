//! Сессионная аутентификация: JWT в httpOnly-cookie `session`.
//!
//! Ядро отвечает за секрет подписи, кодирование/декодирование токена и экстрактор
//! текущего пользователя (`CurrentUser`) — этим пользуются и продукт, и плагины.
//! Способы ВХОДА (локальный логин, OIDC, TOTP) и справочник аккаунтов остаются в
//! продукте (`api::auth`) — они кладут личность в cookie через `encode_session`.
use std::convert::Infallible;
use std::sync::OnceLock;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum_extra::extract::cookie::CookieJar;
use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};

use crate::domain::access::{AuthUser, Role};

/// Имя cookie нашей сессии.
pub const COOKIE: &str = "session";

static SECRET: OnceLock<String> = OnceLock::new();

/// Задать секрет подписи JWT (один раз при старте, из `app::build_app`).
pub fn init_secret(secret: String) {
    let _ = SECRET.set(secret);
}

/// Совпадает ли секрет с переданным значением (проверка «секрет не дефолтный»
/// для экрана первичной настройки — само значение наружу не отдаём).
pub fn is_dev_secret(dev: &str) -> bool {
    SECRET.get().map(|s| s == dev).unwrap_or(true)
}

fn secret() -> &'static str {
    SECRET
        .get()
        .map(String::as_str)
        .expect("session secret не инициализирован")
}

/// Секрет подписи — для продуктовых токенов на том же ключе (напр. промежуточный
/// pre-2FA токен в `api::auth`). Основная сессия кодируется через `encode_session`.
pub fn signing_secret() -> &'static str {
    secret()
}

#[derive(Serialize, Deserialize)]
struct Claims {
    sub: String,
    name: String,
    role: String,
    exp: u64,
}

/// Подписать сессионный токен для личности (логин/OIDC-колбэк кладут его в cookie).
pub fn encode_session(sub: &str, name: &str, role: Role) -> String {
    let claims = Claims {
        sub: sub.to_string(),
        name: name.to_string(),
        role: role.key().to_string(),
        exp: jsonwebtoken::get_current_timestamp() + 12 * 3600,
    };
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret().as_bytes()),
    )
    .expect("jwt encode")
}

/// Декодировать cookie-токен в личность.
///
/// `model` — модель ролей ПРИЛОЖЕНИЯ: она попадает в личность, чтобы проверки
/// прав не спрашивали её у глобальной статики процесса.
pub fn decode_token(
    token: &str,
    model: Option<std::sync::Arc<crate::authz::RoleModel>>,
) -> Option<AuthUser> {
    let data = decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret().as_bytes()),
        &Validation::default(),
    )
    .ok()?;
    Some(AuthUser {
        sub: data.claims.sub,
        name: data.claims.name,
        role: Role::new(data.claims.role),
        model,
    })
}

/// Текущий пользователь из cookie-сессии. Нет валидной сессии → гость
/// (неавторизованный читатель публичных сведений).
pub struct CurrentUser(pub AuthUser);

impl<S> FromRequestParts<S> for CurrentUser
where
    S: Send + Sync,
    crate::AppState: axum::extract::FromRef<S>,
{
    type Rejection = Infallible;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        use axum::extract::FromRef;

        // Модель ролей берём из реестра служб ЭТОГО приложения: раньше она
        // бралась из глобала, и права зависели от того, какой продукт стартовал
        // в процессе первым.
        let platform = crate::AppState::from_ref(state);
        let model = platform.get::<crate::authz::RoleModel>();
        let jar = CookieJar::from_headers(&parts.headers);
        let user = jar
            .get(COOKIE)
            .map(|c| c.value().to_string())
            .as_deref()
            .and_then(|t| decode_token(t, model.clone()))
            .unwrap_or_else(|| AuthUser::guest(model));
        Ok(CurrentUser(user))
    }
}
