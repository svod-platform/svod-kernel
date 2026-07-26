//! Сессионная аутентификация: JWT в httpOnly-cookie `session`.
//!
//! Ядро отвечает за секрет подписи, кодирование/декодирование токена и экстрактор
//! текущего пользователя (`CurrentUser`) — этим пользуются и продукт, и плагины.
//! Способы ВХОДА (локальный логин, OIDC, TOTP) и справочник аккаунтов остаются в
//! продукте (`api::auth`) — они кладут личность в cookie через `encode_session`.
use std::convert::Infallible;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum_extra::extract::cookie::CookieJar;
use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};

use crate::domain::access::{AuthUser, Role};

/// Имя cookie нашей сессии.
pub const COOKIE: &str = "session";

/// Имя службы сессий.
pub const SESSION: &str = "Session";

/// Механизм сессии: подпись и разбор cookie-токена.
///
/// Раньше секрет лежал в глобальном `OnceLock`, то есть был общим на процесс —
/// два приложения с разными секретами делили первый, и сессия одного проходила
/// в другом. Теперь это служба приложения; кто её кладёт, решает продукт (у нас
/// — плагин входа, он же читает `AUTH_SECRET`).
pub struct Session {
    secret: String,
}

impl Session {
    pub fn new(secret: impl Into<String>) -> Self {
        Session {
            secret: secret.into(),
        }
    }

    /// Секрет подписи — для продуктовых токенов на том же ключе (например,
    /// промежуточный pre-2FA токен). Основная сессия кодируется `encode`.
    pub fn signing_secret(&self) -> &str {
        &self.secret
    }

    /// Совпадает ли секрет с переданным (проверка «секрет не дефолтный» для
    /// экрана первичной настройки — само значение наружу не отдаём).
    pub fn is_dev_secret(&self, dev: &str) -> bool {
        self.secret == dev
    }

    /// Подписать сессионный токен для личности.
    pub fn encode(&self, sub: &str, name: &str, role: Role) -> String {
        let claims = Claims {
            sub: sub.to_string(),
            name: name.to_string(),
            role: role.key().to_string(),
            exp: jsonwebtoken::get_current_timestamp() + 12 * 3600,
        };
        encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(self.secret.as_bytes()),
        )
        .expect("jwt encode")
    }

    /// Разобрать cookie-токен в личность. `model` — модель ролей приложения:
    /// она попадает в личность, чтобы проверки прав не спрашивали её у процесса.
    pub fn decode(
        &self,
        token: &str,
        model: Option<std::sync::Arc<crate::authz::RoleModel>>,
    ) -> Option<AuthUser> {
        let data = decode::<Claims>(
            token,
            &DecodingKey::from_secret(self.secret.as_bytes()),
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
}

#[derive(Serialize, Deserialize)]
struct Claims {
    sub: String,
    name: String,
    role: String,
    exp: u64,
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
        let user = platform
            .get::<Session>()
            .and_then(|session| {
                jar.get(COOKIE)
                    .and_then(|c| session.decode(c.value(), model.clone()))
            })
            .unwrap_or_else(|| AuthUser::guest(model));
        Ok(CurrentUser(user))
    }
}
