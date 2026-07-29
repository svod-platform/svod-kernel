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

use crate::domain::access::{AuthUser, Role};

/// Имя cookie нашей сессии.
pub const COOKIE: &str = "session";

/// Механизм сессии приложения: подпись и разбор cookie-токена.
///
/// Ядро описывает контракт (кто такой пользователь и как достать его из
/// запроса), но не формат токена: JWT — одна из реализаций, её приносит плагин
/// входа. Раньше подпись лежала прямо здесь, и `jsonwebtoken` компилировался в
/// любом проекте платформы, даже там, где сессии устроены иначе.
pub trait Session: Send + Sync {
    /// Подписать сессионный токен для личности. `uid` — стабильный идентификатор
    /// актора (см. [`AuthUser::uid`]); `sub` — логин.
    fn encode(&self, uid: &str, sub: &str, name: &str, role: Role) -> String;

    /// Разобрать токен в личность. `model` — модель ролей приложения: она
    /// попадает в личность, чтобы проверки прав не спрашивали её у процесса.
    fn decode(
        &self,
        token: &str,
        model: Option<std::sync::Arc<crate::authz::RoleModel>>,
    ) -> Option<AuthUser>;

    /// Секрет подписи — для продуктовых токенов на том же ключе (например,
    /// промежуточный pre-2FA токен плагина входа).
    fn signing_secret(&self) -> &str;

    /// Совпадает ли секрет с переданным (проверка «секрет не дефолтный» для
    /// экрана первичной настройки — само значение наружу не отдаём).
    fn is_dev_secret(&self, dev: &str) -> bool {
        self.signing_secret() == dev
    }
}

crate::port!(dyn Session, "Session");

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
            .get::<dyn Session>()
            .and_then(|session| {
                jar.get(COOKIE)
                    .and_then(|c| session.decode(c.value(), model.clone()))
            })
            .unwrap_or_else(|| AuthUser::guest(model));
        Ok(CurrentUser(user))
    }
}
